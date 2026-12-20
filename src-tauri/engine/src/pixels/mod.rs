//! The pixel pass: each run of consecutive per-pixel tools (`Tool::PIXEL`),
//! on the GPU, in one dispatch.
//!
//! The structure is the app's (`gpu_processing.rs` @ c786c146: `run`, and
//! the input texture and guided filter kept in `GpuImageCache`; the `main`
//! of `shader.wgsl`): the picture goes up once, as half floats, and stays,
//! with its guided filter worked out beside it; each render after that
//! writes the tools' parameters, runs one shader in which the tools follow
//! one another on each pixel, and reads back only what is shown. Ours: the
//! shader's `main` is written from the registry - each tool brings its own
//! function and is called in registry order - where the app's lists its
//! adjustments by hand; and a view's frame is cut, zoomed and encoded in the
//! same dispatch.

mod gpu;

use std::collections::HashMap;
use std::collections::hash_map::Entry;
use std::ops::Range;
use std::sync::Arc;

use crate::contract::{RenderTicket, Stage};
use crate::frame::{Frame, Layout};
use crate::registry::Registry;
use crate::tool::Pixel;
use crate::{Error, Gpu, Result, Rgb};

const PASS: &str = include_str!("pass.wgsl");
const COMMON: &str = include_str!("common.wgsl");

/// A pass's parameters, tool by tool: `None` for a tool its settings leave
/// alone, which the pass hands zeros.
pub(crate) type Params = Vec<Option<Vec<[f32; 4]>>>;

/// What a pass is given, tool by tool: its parameters and its data.
pub(crate) struct Given {
    pub params: Params,
    pub data: Vec<Option<crate::Data>>,
}

impl Given {
    /// Whether every tool leaves its input alone.
    pub fn is_rest(&self) -> bool {
        self.params.iter().all(Option::is_none) && self.data.iter().all(Option::is_none)
    }
}

/// The pixel passes of one pipeline: one per run of the registry, each
/// built the first time it runs, keeping the picture it last ran on.
#[derive(Default)]
pub(crate) struct Pixels {
    runs: HashMap<(usize, usize), gpu::Run>,
    /// The guided filter's passes, shared by every run that needs them.
    guided: Option<gpu::Guided>,
}

impl Pixels {
    /// Let go of every picture kept on the GPU: the next pass sends its
    /// input again.
    pub fn release(&mut self) {
        for run in self.runs.values_mut() {
            run.release();
        }
    }

    /// How many times a run has sent its tools' data to the GPU.
    pub fn data_uploads(&self) -> usize {
        self.runs.values().map(gpu::Run::data_uploads).sum()
    }

    /// The tools `tools` of `registry` on `input`, linear light out, or
    /// `None` when every one of them leaves it alone.
    pub fn linear(
        &mut self,
        gpu: &Arc<Gpu>,
        registry: &Registry,
        tools: Range<usize>,
        given: &Given,
        input: &Rgb,
        input_key: u64,
    ) -> Result<Option<Rgb>> {
        if given.is_rest() {
            return Ok(None);
        }
        let (run, guided) = self.run(gpu, registry, tools)?;
        let packed = pack(&run.shader, &given.params);
        run.linear(guided, &packed, &given.data, input, input_key)
            .map(Some)
    }

    /// The same, straight to `layout`'s frame of a view: cut, zoomed and
    /// encoded for the screen.
    #[allow(clippy::too_many_arguments)]
    pub fn frame(
        &mut self,
        gpu: &Arc<Gpu>,
        registry: &Registry,
        tools: Range<usize>,
        given: &Given,
        input: &Rgb,
        input_key: u64,
        layout: &Layout,
        ticket: RenderTicket,
    ) -> Result<Frame> {
        let (run, guided) = self.run(gpu, registry, tools)?;
        let packed = pack(&run.shader, &given.params);
        run.frame(
            guided,
            &packed,
            &given.data,
            input,
            input_key,
            layout,
            ticket,
        )
    }

    /// The run of `tools`, built the first time it is asked for, and the
    /// guided filter's passes if it reads them.
    fn run(
        &mut self,
        gpu: &Arc<Gpu>,
        registry: &Registry,
        tools: Range<usize>,
    ) -> Result<(&mut gpu::Run, Option<&gpu::Guided>)> {
        let run = match self.runs.entry((tools.start, tools.end)) {
            Entry::Occupied(built) => built.into_mut(),
            Entry::Vacant(slot) => {
                let pixels = registry.infos()[tools]
                    .iter()
                    .map(|t| {
                        t.pixel.map(|p| (t.id, p)).ok_or_else(|| {
                            Error::Registry(format!("{} is not a per-pixel tool", t.id))
                        })
                    })
                    .collect::<Result<Vec<_>>>()?;
                slot.insert(gpu::Run::new(gpu, source(&pixels))?)
            }
        };
        let guided = if run.shader.detail {
            Some(&*self.guided.get_or_insert_with(|| gpu::Guided::new(gpu)))
        } else {
            None
        };
        Ok((run, guided))
    }
}

/// The pass's WGSL for some tools, and what it reads.
pub(crate) struct Shader {
    pub wgsl: String,
    /// Where each tool's parameters start.
    pub offsets: Vec<usize>,
    /// How many parameters it reads in all.
    pub params: usize,
    /// Where each tool's data starts, in values, and how many values in all.
    pub data_offsets: Vec<usize>,
    pub data: usize,
    /// Whether a tool reads the guided filter.
    pub detail: bool,
}

/// The template with the shared helpers, each tool's WGSL, and one call per
/// tool in the order given, each handed where its parameters start.
pub(crate) fn source(tools: &[(&'static str, Pixel)]) -> Shader {
    let chained = chain(tools, 0, 0, "coord, input", &[]);
    let wgsl = PASS
        .replace("//@common", COMMON)
        .replace("//@tools", &chained.bodies)
        .replace("//@calls", &chained.calls);
    Shader {
        wgsl,
        offsets: chained.offsets,
        params: chained.params,
        data_offsets: chained.data_offsets,
        data: chained.data,
        detail: tools.iter().any(|(_, p)| p.detail),
    }
}

/// The app's shader half: for each anchor (`Stage::ANCHORS`), its tools' WGSL
/// and `fn ag_engine_<anchor>(c, px)`, which calls them in registry order on
/// the colour so far. The tools read `ag_params` from where they sit among
/// all the registry's per-pixel tools, so one buffer serves every anchor.
/// The app supplies the template: `Px`, the helpers, `ag_params` and
/// `ag_size()`, the input picture's size, /// `ag_param(i)`, which the tools read their parameters through, and `ag_data(i)`,
/// which the tools with data read it through (`AG_DATA_AT_<ID>` is where each
/// tool's starts, counted as `AppSlots::data` is), and `ag_tonal_detail(px)`,
/// the detail a tool with `detail` reads (the tone tool's own call), as
/// `pass.wgsl` does for the engine's own pass. An anchor with no tool is a
/// function that returns `c`.
pub fn app_source(registry: &Registry) -> String {
    app_source_sited(registry, &[])
}

/// [`app_source`] with the tools named in `own` called by the host, each at
/// its own place in the host's shader: such a tool still has its WGSL, its
/// slot (`AG_AT_<ID>`, as `AG_DATA_AT_<ID>` is for its data) and its
/// parameters where `app_slots` says, but no anchor calls it. The host writes
/// the call with [`site_call`]. It is the host that knows where it calls a
/// tool, so the choice is its, not the tool's.
pub fn app_source_sited(registry: &Registry, own: &[&str]) -> String {
    let pixels: Vec<_> = registry
        .infos()
        .iter()
        .filter_map(|t| t.pixel.map(|p| (t.stage, t.id, p)))
        .collect();
    let mut out = String::new();
    let (mut at, mut data_at) = (0, 0);
    for anchor in Stage::ANCHORS {
        let name = anchor.anchor().expect("an anchor has a name");
        let tools: Vec<_> = pixels
            .iter()
            .filter(|(stage, ..)| *stage == anchor)
            .map(|(_, id, p)| (*id, *p))
            .collect();
        let chained = chain(&tools, at, data_at, "px.coord, px.input", own);
        let (bodies, calls) = (chained.bodies, chained.calls);
        at += chained.params;
        data_at += chained.data;
        out.push_str(&format!(
            "// anchor: {name}\n{bodies}fn ag_engine_{name}(c_in: vec3<f32>, px: Px) -> vec3<f32> {{\n    var c = c_in;\n{calls}    return c;\n}}\n\n"
        ));
    }
    out
}

/// Where each per-pixel tool's parameters sit in `ag_params` in the app's
/// shader, and whether masks may add them: the registry's per-pixel tools
/// anchor by anchor, as `app_source` lays them out.
///
/// The app defines `ag_param(i)` itself and adds each mask's share to the
/// slots of the tools whose `masks` says so (`Masks::added_slots`); this is
/// where it reads which slots those are.
pub fn app_slots(registry: &Registry) -> Vec<AppSlots> {
    let mut out = Vec::new();
    let (mut at, mut data_at) = (0, 0);
    for anchor in Stage::ANCHORS {
        for info in registry.infos().iter().filter(|t| t.stage == anchor) {
            if let Some(pixel) = info.pixel {
                out.push(AppSlots {
                    data: data_at..data_at + pixel.data,
                    tool: info.id,
                    stage: anchor,
                    slots: at..at + pixel.params,
                    additive: pixel
                        .masks
                        .added_slots(pixel.params)
                        .into_iter()
                        .map(|s| at + s)
                        .collect(),
                });
                at += pixel.params;
                data_at += pixel.data;
            }
        }
    }
    out
}

/// The parameters of `doc` for the app's `ag_params`, laid out by
/// `app_slots`: each per-pixel tool's `Tool::pixel_params`, zeros for a tool
/// at rest. The app calls it for the global edit and for each mask's, so a
/// tool is packed once, in the engine. A tool whose parameters read the
/// photo cannot be asked this way (`Source::blank`): it is asked through
/// [`app_params_measured`].
pub fn app_params(
    registry: &Registry,
    doc: &crate::contract::EditDocument,
) -> Result<Vec<[f32; 4]>> {
    packed_for_app(registry, doc, &[], None)
}

/// [`app_params`] for a photo whose tools measure it (`Context::measured`):
/// `input` is the picture they measure and the anchor they measure it
/// through, `measured` where the measurements are kept. A tick that changes
/// neither finds each measurement kept and measures nothing. A mask's own
/// call stays [`app_params`]: its slider is what it adds, in the slots the tool
/// names (`Masks::AdditiveSlots`). `masks` are the masks' documents: where the
/// edit leaves a tool at rest and one of them does not, the tool's table is
/// laid out for that mask, its added slots left 0.
pub fn app_params_measured(
    registry: &Registry,
    doc: &crate::contract::EditDocument,
    masks: &[crate::contract::EditDocument],
    measured: &crate::Measurements,
    input: &crate::MeasuredInput<'_>,
) -> Result<Vec<[f32; 4]>> {
    packed_for_app(registry, doc, masks, Some((measured, input)))
}

/// The data of the tools that read some (`Pixel::data`) from the edit alone, by tool
/// id, as [`app_data_measured`] lays it out: a tool whose data is made from the photo
/// (`Context::measured`) gives none here.
pub fn app_data(
    registry: &Registry,
    doc: &crate::contract::EditDocument,
) -> Result<Vec<(&'static str, crate::Data)>> {
    let settings = registry.read_edit(doc)?;
    let (source, gpu) = (crate::Source::blank(), crate::GpuSlot::new());
    let mut out = Vec::new();
    for (i, info) in registry.infos().iter().enumerate() {
        if info.pixel.is_none_or(|p| p.data == 0) {
            continue;
        }
        let cx = crate::Context::for_tool(info.id, info.gpu, &source, 0, &gpu);
        let given = registry.tools[i].pixel_data(settings[i].as_ref(), &cx)?;
        out.extend(given.map(|data| (info.id, data)));
    }
    Ok(out)
}

/// The data of the tools that read some (`Pixel::data`) for a photo whose tools
/// measure it, by tool id: each goes where `AppSlots::data` says, the values the
/// tool gave, at most the size it declared. A tool the edit leaves at rest but a
/// mask does not is asked with that mask's settings, as in [`app_params_measured`].
pub fn app_data_measured(
    registry: &Registry,
    doc: &crate::contract::EditDocument,
    masks: &[crate::contract::EditDocument],
    measured: &crate::Measurements,
    input: &crate::MeasuredInput<'_>,
) -> Result<Vec<(&'static str, crate::Data)>> {
    let settings = registry.read_edit(doc)?;
    let (source, gpu) = (crate::Source::blank(), crate::GpuSlot::new());
    let mut out = Vec::new();
    for (i, info) in registry.infos().iter().enumerate() {
        if info.pixel.is_none_or(|p| p.data == 0) {
            continue;
        }
        let mut cx = crate::Context::for_tool(info.id, info.gpu, &source, 0, &gpu);
        cx.input_key = input.key;
        cx = cx.measuring(
            measured,
            input.rgb,
            input.anchor,
            input.key,
            input.laplacian,
        );
        let mut given = registry.tools[i].pixel_data(settings[i].as_ref(), &cx)?;
        for mask in masks {
            if given.is_some() {
                break;
            }
            let theirs = registry.read_edit(mask)?;
            given = registry.tools[i].pixel_data(theirs[i].as_ref(), &cx)?;
        }
        out.extend(given.map(|data| (info.id, data)));
    }
    Ok(out)
}

fn packed_for_app(
    registry: &Registry,
    doc: &crate::contract::EditDocument,
    masks: &[crate::contract::EditDocument],
    measuring: Option<(&crate::Measurements, &crate::MeasuredInput<'_>)>,
) -> Result<Vec<[f32; 4]>> {
    let settings = registry.read_edit(doc)?;
    let (source, gpu) = (crate::Source::blank(), crate::GpuSlot::new());
    let mut out = Vec::new();
    for anchor in Stage::ANCHORS {
        for (i, info) in registry
            .infos()
            .iter()
            .enumerate()
            .filter(|(_, t)| t.stage == anchor)
        {
            let Some(pixel) = info.pixel else { continue };
            let mut cx = crate::Context::for_tool(info.id, info.gpu, &source, 0, &gpu);
            if let Some((measured, input)) = measuring {
                cx.input_key = input.key;
                cx = cx.measuring(
                    measured,
                    input.rgb,
                    input.anchor,
                    input.key,
                    input.laplacian,
                );
            }
            let mut given = registry.tools[i].pixel_params(settings[i].as_ref(), &cx)?;
            // The edit leaves the tool at rest, or holds only the slider it adds to
            // (a sign the masks may turn), and a mask lays out more: the table the
            // mask's slider needs is laid out from the first mask that has one, and
            // the slots a mask adds to keep the global edit's share (0 at rest).
            let added = pixel.masks.added_slots(pixel.params);
            let bare = |p: &Vec<[f32; 4]>| {
                p.iter()
                    .enumerate()
                    .all(|(s, v)| added.contains(&s) || *v == [0.0; 4])
            };
            if given.as_ref().is_none_or(bare) && !added.is_empty() {
                let own_share: Vec<[f32; 4]> = added
                    .iter()
                    .map(|s| given.as_ref().map_or([0.0; 4], |g| g[*s]))
                    .collect();
                for mask in masks {
                    let theirs = registry.read_edit(mask)?;
                    if let Some(mut table) =
                        registry.tools[i].pixel_params(theirs[i].as_ref(), &cx)?
                        && !bare(&table)
                    {
                        for (slot, share) in added.iter().zip(&own_share) {
                            table[*slot] = *share;
                        }
                        given = Some(table);
                        break;
                    }
                }
            }
            out.extend(given.unwrap_or_else(|| vec![[0.0; 4]; pixel.params]));
        }
    }
    Ok(out)
}

/// One per-pixel tool's place in the app's `ag_params`: see `app_slots`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct AppSlots {
    pub tool: &'static str,
    /// The anchor it runs at.
    pub stage: Stage,
    pub slots: Range<usize>,
    /// The slots (counted as `slots` is) a mask adds to: none, some or all.
    pub additive: Vec<usize>,
    /// The values of data it reads (`AG_DATA_AT_<ID> + i` in `ag_data`), counted
    /// over all the registry's tools: the app lays its own data out there.
    pub data: Range<usize>,
}

impl AppSlots {
    /// Where mask `mask`'s own parameters lie, for a tool the host calls once
    /// per mask (`site_call_at`): the host packs the mask's document through
    /// `app_params` (the same layout as the photo's, so this tool's share is
    /// `slots.len()` values) and puts each mask's share one after another from
    /// `base`, a slot of its own past all the registry's, in mask order. The
    /// slot WGSL passes is `base + mask * AG_LEN_<ID>`.
    pub fn mask_slots(&self, base: usize, mask: usize) -> Range<usize> {
        let at = base + mask * self.slots.len();
        at..at + self.slots.len()
    }
}

/// Each tool's WGSL, and one call per tool in the order given, each handed
/// where its parameters start (counting from `first`, with `place` as its
/// first two arguments to `Px`), then where each starts and how many there
/// are in all.
fn chain(
    tools: &[(&'static str, Pixel)],
    first: usize,
    data_first: usize,
    place: &str,
    own: &[&str],
) -> Chained {
    let mut chained = Chained::default();
    let (mut at, mut data_at) = (first, data_first);
    for (id, pixel) in tools {
        chained.offsets.push(at);
        chained.data_offsets.push(data_at);
        // Where its data starts: the tool reads `ag_data(AG_DATA_AT_<ID> + i)`.
        if pixel.data > 0 {
            chained.bodies.push_str(&format!(
                "const AG_DATA_AT_{}: u32 = {data_at}u;\n",
                id.to_uppercase()
            ));
        }
        let called_by_host = own.contains(id);
        if called_by_host {
            chained.bodies.push_str(&format!(
                "const AG_AT_{0}: u32 = {at}u;\nconst AG_LEN_{0}: u32 = {1}u;\n",
                id.to_uppercase(),
                pixel.params
            ));
        }
        chained
            .bodies
            .push_str(&format!("// {id}\n{}\n", pixel.wgsl));
        if !called_by_host {
            chained
                .calls
                .push_str(&format!("    {}\n", call(id, place, &format!("{at}u"))));
        }
        at += pixel.params;
        data_at += pixel.data;
    }
    chained.params = at - first;
    chained.data = data_at - data_first;
    chained
}

/// The one way a tool's call is written: `c = <id>(c, Px(<place>, <at>));`,
/// where `place` is `Px`'s first two fields and `at` where the tool's
/// parameters start.
fn call(id: &str, place: &str, at: &str) -> String {
    format!("c = {id}(c, Px({place}, {at}));")
}

/// The call of a tool the host calls at its own site (`app_source_sited`),
/// on the colour `c` in scope there, at `coord` with `input` for `Px`'s
/// first two fields.
pub fn site_call(id: &str, coord: &str, input: &str) -> String {
    site_call_at(id, coord, input, &format!("AG_AT_{}", id.to_uppercase()))
}

/// [`site_call`] with the slot where the tool's parameters start given as a
/// WGSL `u32` expression, for a tool the host calls on more than one source of
/// parameters: the photo's, then each mask's own (`AppSlots::mask_slots`
/// says where a mask's lie, `AG_LEN_<ID>` is their count in WGSL).
pub fn site_call_at(id: &str, coord: &str, input: &str, slot: &str) -> String {
    call(id, &format!("{coord}, {input}"), slot)
}

/// What `chain` writes: the tools' WGSL and calls, and where each reads its
/// parameters and its data, and how many of each in all.
#[derive(Default)]
struct Chained {
    bodies: String,
    calls: String,
    offsets: Vec<usize>,
    params: usize,
    data_offsets: Vec<usize>,
    data: usize,
}

/// Every tool's parameters at its offset, zeros for a tool with none. Never
/// empty: a storage buffer cannot be.
fn pack(shader: &Shader, params: &[Option<Vec<[f32; 4]>>]) -> Vec<[f32; 4]> {
    let mut out = vec![[0.0; 4]; shader.params.max(1)];
    for (at, p) in shader.offsets.iter().zip(params) {
        if let Some(p) = p {
            out[*at..*at + p.len()].copy_from_slice(p);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    const A: Pixel = Pixel {
        wgsl: "fn ag_a(c: vec3<f32>, px: Px) -> vec3<f32> { return c; }",
        params: 2,
        detail: false,
        masks: crate::Masks::None,
        data: 0,
    };
    const B: Pixel = Pixel {
        wgsl: "fn ag_b(c: vec3<f32>, px: Px) -> vec3<f32> { return c; }",
        params: 3,
        detail: true,
        masks: crate::Masks::None,
        data: 0,
    };

    #[test]
    fn the_registry_writes_the_calls() {
        let shader = source(&[("ag_a", A), ("ag_b", B)]);
        assert_eq!(shader.offsets, [0, 2]);
        assert_eq!((shader.params, shader.detail), (5, true));
        let a = shader
            .wgsl
            .find("c = ag_a(c, Px(coord, input, 0u));")
            .unwrap();
        let b = shader
            .wgsl
            .find("c = ag_b(c, Px(coord, input, 2u));")
            .unwrap();
        assert!(a < b, "in registry order");
        assert!(shader.wgsl.contains(A.wgsl) && shader.wgsl.contains(B.wgsl));
        assert!(shader.wgsl.contains("fn get_luma"), "the helpers");
        assert!(!shader.wgsl.contains("//@"), "every marker filled");
    }

    #[derive(Debug, Clone, PartialEq, Default, serde::Serialize, serde::Deserialize)]
    struct Nothing {}

    impl crate::Settings for Nothing {
        const VERSION: u32 = 1;
        const FIELDS: &'static [crate::Field] = &[];
    }

    /// A per-pixel tool at an anchor that reads `$params` vectors and
    /// returns the colour as it is.
    macro_rules! tool_at {
        ($name:ident, $id:literal, $stage:expr, $params:expr) => {
            #[derive(Default)]
            struct $name;
            impl crate::Tool for $name {
                const ID: &'static str = $id;
                const STAGE: Stage = $stage;
                const SECTION: crate::Section = crate::Section::Effects;
                const PIXEL: Option<Pixel> = Some(Pixel {
                    wgsl: concat!(
                        "fn ",
                        $id,
                        "(c: vec3<f32>, px: Px) -> vec3<f32> { return c; }"
                    ),
                    params: $params,
                    detail: false,
                    masks: crate::Masks::None,
                    data: 0,
                });
                type Settings = Nothing;
            }
        };
    }

    tool_at!(AgOne, "ag_one", Stage::SceneLinear, 2);
    tool_at!(AgTwo, "ag_two", Stage::Tone, 3);
    tool_at!(AgThree, "ag_three", Stage::SceneLinear, 1);
    tool_at!(AgFour, "ag_four", Stage::Display, 1);

    /// A registry with a tool or two at every anchor but one. (`check` is
    /// not asked: the engine's own pipeline runs pixel tools at
    /// `SceneLinear` only.)
    fn anchored() -> Registry {
        Registry::new()
            .with::<AgOne>()
            .with::<AgThree>()
            .with::<AgTwo>()
            .with::<AgFour>()
    }

    /// The slots the app is told match where `app_source` makes each tool
    /// read: the call's own offset.
    #[test]
    fn the_app_slots_are_where_the_generated_tools_read() {
        let registry = anchored();
        let source = app_source(&registry);
        let slots = app_slots(&registry);
        assert_eq!(slots.len(), 4);
        for slot in &slots {
            let call = format!(
                "{}(c, Px(px.coord, px.input, {}u))",
                slot.tool, slot.slots.start
            );
            assert!(source.contains(&call), "{call}");
        }
        assert!(slots.windows(2).all(|w| w[0].slots.end == w[1].slots.start));
        assert!(
            slots.iter().all(|s| s.additive.is_empty()),
            "the test tools add nothing"
        );
    }

    /// The standard registry's additive tools, by slot: what the app sums
    /// the masks' share into.
    #[test]
    fn the_standard_additive_slots_are_the_tools_a_mask_adds_to() {
        let additive: Vec<_> = app_slots(&crate::standard())
            .into_iter()
            .filter(|s| !s.additive.is_empty())
            .map(|s| s.tool)
            .collect();
        assert_eq!(
            additive,
            [
                "ag_exposure",
                "rr_white_balance",
                "rm_local_tone",
                "rm_dehaze",
                "rm_whites",
                "rm_blacks",
                "rr_basic_tone",
                "rr_hsl",
                "rr_hue",
                "rr_presence"
            ]
        );
    }

    #[test]
    fn the_app_source_has_one_function_per_anchor() {
        let source = app_source(&anchored());
        for anchor in Stage::ANCHORS {
            let name = anchor.anchor().unwrap();
            assert_eq!(
                source.matches(&format!("fn ag_engine_{name}(")).count(),
                1,
                "{name}"
            );
        }
        assert_eq!(
            source.matches("fn ag_engine_").count(),
            Stage::ANCHORS.len()
        );
        assert!(Stage::Raw.anchor().is_none());
    }

    #[test]
    fn each_tool_is_in_the_app_source_once_under_its_anchor() {
        let source = app_source(&anchored());
        // The function of each anchor, up to the next one.
        let part = |name: &str| {
            let start = source.find(&format!("fn ag_engine_{name}(")).unwrap();
            let end = source[start + 1..]
                .find("// anchor:")
                .map_or(source.len(), |e| start + 1 + e);
            &source[start..end]
        };
        for (id, anchor) in [
            ("ag_one", "scene_linear"),
            ("ag_three", "scene_linear"),
            ("ag_two", "tone"),
            ("ag_four", "display"),
        ] {
            assert_eq!(source.matches(&format!("fn {id}(")).count(), 1, "{id}");
            assert_eq!(source.matches(&format!("c = {id}(")).count(), 1, "{id}");
            assert_eq!(part(anchor).matches(&format!("c = {id}(")).count(), 1);
        }
        // Registry order, and where each reads `ag_params`.
        let scene = part("scene_linear");
        assert!(
            scene
                .find("c = ag_one(c, Px(px.coord, px.input, 0u));")
                .unwrap()
                < scene
                    .find("c = ag_three(c, Px(px.coord, px.input, 2u));")
                    .unwrap()
        );
        assert!(part("tone").contains("Px(px.coord, px.input, 3u)"));
        assert!(part("display").contains("Px(px.coord, px.input, 6u)"));
        assert!(!part("color").contains("c = ag_"), "an empty anchor");
    }

    #[test]
    fn the_app_source_is_stable() {
        assert_eq!(app_source(&anchored()), app_source(&anchored()));
        let standard = crate::standard();
        assert_eq!(app_source(&standard), app_source(&standard));
    }

    /// The generated half, behind the template's types, is a valid shader.
    #[test]
    fn the_app_source_is_valid_wgsl() {
        let wgsl = format!(
            "struct Px {{ coord: vec2<u32>, input: vec3<f32>, p: u32, }}\n\
             @group(0) @binding(1) var<storage, read> ag_params: array<vec4<f32>>;\n\
             {COMMON}\n{}",
            app_source(&anchored())
        );
        let module = naga::front::wgsl::parse_str(&wgsl)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&wgsl)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
    }

    #[test]
    fn the_template_marks_each_place_once() {
        for marker in ["//@common", "//@tools", "//@calls"] {
            assert_eq!(PASS.matches(marker).count(), 1, "{marker}");
        }
    }

    /// The standard tools' pass, checked as the GPU's compiler will, with no
    /// GPU: parsed and validated by naga.
    #[test]
    fn the_standard_tools_make_a_valid_shader() {
        let registry = crate::standard();
        let tools: Vec<_> = registry
            .infos()
            .iter()
            .filter_map(|t| t.pixel.map(|p| (t.id, p)))
            .collect();
        assert!(tools.len() >= 5, "{tools:?}");
        let shader = source(&tools);
        let module = naga::front::wgsl::parse_str(&shader.wgsl)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&shader.wgsl)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap();
    }

    #[test]
    fn a_tool_with_nothing_to_do_gets_zeros() {
        let shader = source(&[("ag_a", A), ("ag_b", B)]);
        let packed = pack(&shader, &[Some(vec![[1.0; 4]; 2]), None]);
        assert_eq!(packed[..2], [[1.0; 4]; 2]);
        assert_eq!(packed[2..], [[0.0; 4]; 3], "the whole of what it reads");
        let packed = pack(&shader, &[None, Some(vec![[2.0; 4]; 3])]);
        assert_eq!(packed[..2], [[0.0; 4]; 2]);
        assert_eq!(packed[2..], [[2.0; 4]; 3]);
        assert_eq!(pack(&source(&[]), &[]), vec![[0.0; 4]]);
    }
}

#[cfg(test)]
mod site_tests {
    use super::*;
    use crate::{Registry, Stage};

    macro_rules! site_tool {
        ($name:ident, $id:literal, $stage:expr, $n:expr) => {
            #[derive(Default)]
            struct $name;
            impl crate::Tool for $name {
                const ID: &'static str = $id;
                const STAGE: Stage = $stage;
                const SECTION: crate::Section = crate::Section::Basic;
                const PIXEL: Option<Pixel> = Some(Pixel {
                    wgsl: concat!(
                        "fn ",
                        $id,
                        "(c: vec3<f32>, px: Px) -> vec3<f32> { return c; }"
                    ),
                    params: $n,
                    detail: false,
                    masks: crate::Masks::None,
                    data: 0,
                });
                type Settings = crate::tools::ag_exposure::Settings;
            }
        };
    }
    site_tool!(AgA, "ag_a", Stage::SceneLinear, 2);
    site_tool!(AgB, "ag_b", Stage::SceneLinear, 3);
    site_tool!(AgC, "ag_c", Stage::Color, 1);

    fn registry() -> Registry {
        Registry::new().with::<AgA>().with::<AgB>().with::<AgC>()
    }

    /// A tool the host calls is defined and has its slot, and no anchor calls it;
    /// the tools after it keep their slots.
    #[test]
    fn a_tool_the_host_calls_is_not_chained_and_keeps_its_slot() {
        let all = app_source(&registry());
        let sited = app_source_sited(&registry(), &["ag_b"]);
        assert!(all.contains("c = ag_b(c, Px(px.coord, px.input, 2u));"));
        assert!(!sited.contains("c = ag_b(c, Px(px.coord, px.input"));
        assert!(!all.contains("AG_AT_AG_B"));
        assert!(sited.contains("const AG_AT_AG_B: u32 = 2u;"));
        assert_eq!(sited.matches("fn ag_b(").count(), 1);
        // The others are called as before, ag_c where it was (slot 5).
        assert!(sited.contains("c = ag_a(c, Px(px.coord, px.input, 0u));"));
        assert!(sited.contains("c = ag_c(c, Px(px.coord, px.input, 5u));"));
        assert_eq!(app_source_sited(&registry(), &[]), all);
        // The slots the app is told are the same either way.
        assert_eq!(
            app_slots(&registry())
                .iter()
                .map(|s| s.slots.start)
                .collect::<Vec<_>>(),
            [0, 2, 5]
        );
    }

    /// The site's call is written by the function the chain uses.
    #[test]
    fn the_site_call_is_the_chained_call_with_the_constant() {
        assert_eq!(
            site_call("ag_b", "coord", "c"),
            "c = ag_b(c, Px(coord, c, AG_AT_AG_B));"
        );
        let sited = app_source_sited(&registry(), &["ag_b"]);
        let wgsl = format!(
            "struct Px {{ coord: vec2<u32>, input: vec3<f32>, p: u32, }}\n\
             @group(0) @binding(1) var<storage, read> ag_params: array<vec4<f32>>;\n\
             {COMMON}\n{sited}\n\
             fn host(coord: vec2<u32>, c_in: vec3<f32>) -> vec3<f32> {{ var c = c_in; {} return c; }}",
            site_call("ag_b", "coord", "c")
        );
        let module = naga::front::wgsl::parse_str(&wgsl)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&wgsl)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&wgsl)));
    }

    /// A tool the host calls on each mask's own parameters: the call takes the
    /// slot as an expression, the tool's length is a constant, and the engine
    /// says where a mask's share lies.
    #[test]
    fn a_site_can_call_a_tool_at_a_masks_own_slot() {
        let slot = "AG_AT_AG_B + 2u * AG_LEN_AG_B";
        assert_eq!(
            site_call_at("ag_b", "coord", "c", slot),
            "c = ag_b(c, Px(coord, c, AG_AT_AG_B + 2u * AG_LEN_AG_B));"
        );
        // The photo's call is the same call at the tool's own slot.
        assert_eq!(
            site_call_at("ag_b", "coord", "c", "AG_AT_AG_B"),
            site_call("ag_b", "coord", "c")
        );
        let sited = app_source_sited(&registry(), &["ag_b"]);
        assert!(sited.contains("const AG_LEN_AG_B: u32 = 3u;"));
        assert!(!sited.contains("AG_LEN_AG_A"));
        let wgsl = format!(
            "struct Px {{ coord: vec2<u32>, input: vec3<f32>, p: u32, }}\n\
             @group(0) @binding(1) var<storage, read> ag_params: array<vec4<f32>>;\n\
             {COMMON}\n{sited}\n\
             fn host(coord: vec2<u32>, c_in: vec3<f32>, mask: u32) -> vec3<f32> {{ var c = c_in; {} {} return c; }}",
            site_call("ag_b", "coord", "c"),
            site_call_at("ag_b", "coord", "c", "AG_AT_AG_B + 8u + mask * AG_LEN_AG_B")
        );
        let module = naga::front::wgsl::parse_str(&wgsl)
            .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&wgsl)));
        naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::all(),
        )
        .validate(&module)
        .unwrap_or_else(|e| panic!("{}", e.emit_to_string(&wgsl)));
        let slots = app_slots(&registry());
        let b = &slots[1];
        assert_eq!(b.mask_slots(10, 0), 10..13);
        assert_eq!(b.mask_slots(10, 2), 16..19);
    }
}
