# argentum-engine

Argentum's processing engine: a registry of tools, a pipeline that runs them
in order and keeps every tool's result, and the contract the editor's
interface talks to it through.

Tools come from darktable, RawTherapee, RapidRAW, RAWmakase or Argentum.
Each is **one file in `src/tools/` and one line in `src/registry.rs`**.

This crate builds and tests on its own, without building the app. It lives
under `src-tauri/` so Vite ignores it, and it is a workspace of its own. The
app uses it as a path dependency: `src-tauri/src/mods/engine_bridge.rs` makes
the calls below into arms of the app's one `ag` command (`engine_open`,
`engine_apply` and the rest), for the engine's test bench in `src/shell/`.

The crate also holds modules the app calls directly, outside the registry:
`flashraw` (the faster RAW decoder), `dng_gain_map` and `dng_opcodes`,
`rm_black_white`, `rm_color_grade`, `rm_lens_builtin` (the cameras' own lens
corrections), `rm_local_tone` (Shadows and Highlights for new edits: the CPU twin
of the local tone the engine draws, `tests/rm_local_tone.tsv`), `rm_haze`
(Dehaze for new edits: the CPU twin of the dehaze the engine draws, `tests/rm_dehaze.tsv`)
and `colour`
(CIELAB and CIEDE2000, defined once).

```bash
cd src-tauri/engine
cargo test                     # everything; real-photo and GPU tests skip when they can't run
cargo test --test rerun -- --nocapture   # one file, with its printed numbers
```

## A twin's shader stage and DirectX 12's software renderer

CI's required "Shaders on DirectX 12 (WARP)" job renders the app's main shader, compiled
by FXC (the compiler the app ships with), on WARP, Microsoft's software renderer and what
a PC with no usable GPU falls back to. Some code in the main shader makes WARP render it
wrong with no error anywhere: the picture comes out black, a mask's adjustment does
nothing, or the render times out. FXC compiles that code cleanly and GPUs run the same
compiled shader right. It is not the shader's size: the same shader padded past the
failing versions' instruction and buffer-read counts rendered right. Seen so far
(Dehaze and Clarity ports, PR #571):

- an early `return` in a function the stage calls (write one exit, guard in the caller);
- the same buffer-reading helper called in both branches of an `if`/`else` (read once,
  before the branch);
- RAWmakase's Clarity, even written without branches (not ported).
- two buffer-reading stages, each behind an `if` of its own, one after the other in the
  same function (Whites and Blacks in the local tone stage): read one whatever the
  setting and keep it with `select`.

Check a stage on WARP before pushing, on any Windows machine (about 30 s once built):

```bash
cd src-tauri
WGPU_DX12_COMPILER=fxc cargo test --lib mods::sharpen_gpu::tests::every_backend_we_offer -- --ignored --exact --nocapture
```

A stage that still fails goes in a compute pass of its own before the main shader,
writing a texture the main pass reads once (as the guided filter's `gf_coeffs_texture`
does), not in the main shader.

## The interface's contract (`src/contract.rs`, `src/engine.rs`)

Every type the interface sees is in `contract.rs` and nowhere else. The
TypeScript types in `src/shell/contract.generated.ts` are generated from it,
with an example of each in `src/shell/contract.fixtures.json` for both sides
to test against, including the patches the engine takes ("patched") and
refuses ("refused"), made by the engine itself. `tests/contract.rs` fails
when either file is stale; to write them:

```bash
AG_WRITE_CONTRACT=1 cargo test --test contract
```

The TypeScript derive (ts-rs) is behind the crate's `ts` feature, which only
the tests turn on: whatever links the engine does not build it.

- **`ToolDescriptor`** - a tool's id, origin, label (an i18n key), section,
  order, stage, settings version and `SettingSpec`s: key, label, kind
  (`float`, `int`, `bool`, `choice`), default, and where the tool gives them
  min, max, step, unit, choices, `advanced`, a `scale` for a float (`linear`
  or `log`) and `enabledWhen: { key, equals }` for a setting that only means
  something while another has one value. Read off the tool's own settings
  struct, so a tool is still one file and one line.
- **`SectionDescriptor`** - the panels, in order, each with an id and a
  label key, defined once in `contract.rs`; each tool names its own.
- **`EditDocument`** - `{ version: 1, tools: { id: { v, settings } } }`.
- **`EditPatch`** - `{ id: { key: value } }`, merged into the edit by
  `Registry::merge`; `null` puts a setting back to its default. All or
  nothing: an unknown tool or setting, or a value of the wrong type, changes
  nothing. Only the tools it names, and the tools after them, run again.
- **`EngineError`** - what a refused call returns: an `ErrorKind`
  (`unknownPhoto`, `badView`, `unknownTool`, `unknownSetting`, `badValue`,
  `badEdit`, `decode`, `noGpu`, `render`, `internal`) and a message. The
  `error` event carries the same kind.
- **`View`** - zoom, centre, and a size in device pixels (CSS pixels times
  the device pixel ratio).
- **`Placement`** - where a frame sits in its view, in device pixels
  (`xPx`, `yPx`, `widthPx`, `heightPx`). Where the photo is smaller than the
  view on an axis, the frame is all of it, centred; where it is larger, the
  frame fills the view. The fixtures' `placements` pin it.
- **The transport** - the event name (`ENGINE_EVENT`), the frame block's
  header (`FRAME_HEADER_BYTES`: ticket, width and height as little-endian
  u32s, then the RGBA rows; the fixtures' `frameBlock` is one) and the markers
  of a frame handed over in shared memory (`FRAME_SHARED`,
  `FRAME_SHARED_KEY`). Defined once, here, and generated to TypeScript.

The calls, which the app makes into Tauri commands (`src/engine.rs`):

| Call                                                            | Returns                                                                                                     |
| --------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------- |
| `sections()`                                                    | every `SectionDescriptor`, in the order the panels are shown                                                |
| `tools()`                                                       | every `ToolDescriptor`, in pipeline order                                                                   |
| `open(path)`                                                    | `Opened { photoId, width, height, edit }`, without rendering                                                |
| `apply(photoId, EditPatch)`                                     | `Applied { ticket, edit }` at once: the render's ticket, and the edit as the engine took it                 |
| `view(photoId, View { zoom, centerX, centerY, width, height })` | a `RenderTicket`, at once                                                                                   |
| `frame(ticket)`                                                 | the frame's sRGB RGBA pixels, while it is the latest; `block()` is the frame as it crosses to the interface |

And six the interface does not call: the app uses them to keep only a few
photos' decoded data in memory, and to size the cache.

| Call                            | Returns                                                                                                            |
| ------------------------------- | ------------------------------------------------------------------------------------------------------------------ |
| `edit(photoId)`                 | the photo's edit, every accepted patch in it                                                                       |
| `close(photoId)`                | its edit; a render already asked for still reports, then the photo's decoded data and its cached results are freed |
| `decoded_bytes(photoId)`        | the bytes its decoded sensor data holds                                                                            |
| `open_with(path, EditDocument)` | as `open`, with that edit read as a saved one is                                                                   |
| `set_cache_budget_bytes(bytes)` | nothing: the memory cached results may take, which the app sizes from the machine's                                |
| `cache_bytes()`                 | the memory cached results take now                                                                                 |

Renders happen on a thread of their own and are latest-wins: a newer ticket
replaces a render still waiting, and stops one already running at its next
step. Each finished render sends a `frame` event (`ticket`, `photoId`, and
`placement`: where the frame sits in the view, in device pixels), then a
`histogram` event (`ticket`, `photoId`, `HISTOGRAM_BINS` luminance bins of
the frame); a failed one an `error` event (`ticket`, `kind`, `message`). An
overtaken render sends nothing.

Below 100% the pipeline renders the whole photo at the zoom and the view is a
cut of it, so panning re-renders nothing; at 100% and past it the view is cut
from the full-size render. The frame's encode is a plain sRGB curve until
display tools take over.

## A tool (`src/tool.rs`)

```rust
pub trait Tool: Default + Send + Sync + 'static {
    const ID: &'static str;      // "rt_capture_sharpen": origin prefix + name
    const STAGE: Stage;          // Raw | SceneLinear
    const SECTION: Section;      // the panel it is shown in
    const GPU: bool = false;     // true for a tool that runs on the GPU
    const PIXEL: Option<Pixel> = None;  // set for a per-pixel tool: its WGSL
    type Settings: Settings;
    fn defaults_for(&self, source: &Source) -> Self::Settings { Default::default() }
    fn process(&self, settings: &Self::Settings, input: &Image, cx: &Context)
        -> Result<Option<Image>>;                        // whole-picture tools
    fn pixel_params(&self, settings: &Self::Settings, cx: &Context)
        -> Option<Vec<[f32; 4]>>;                        // per-pixel tools
}

pub trait Settings: Serialize + DeserializeOwned + Default + Clone + PartialEq + ... {
    const VERSION: u32;
    const FIELDS: &'static [Field] = &[];
    fn migrate(from: u32, value: Value) -> Result<Value, String> { /* none */ }
}
```

- **Id.** Stable for ever once an edit has saved it. The first three
  characters say whose code it is: `dt_` darktable, `rt_` RawTherapee, `rr_`
  RapidRAW, `rm_` RAWmakase, `ag_` Argentum. Lowercase letters, digits and
  `_`. A tool whose id has no known prefix does not compile.
- **Stage.** `Raw` tools get the sensor data before demosaic (`Image::Raw`, a
  rawler `RawImage`: a mosaic, or three colours per pixel for sRAW). The
  pipeline then develops it (demosaic and the camera matrix, as the app does)
  and `SceneLinear` tools get linear RGB (`Image::Rgb`). The registry must
  list every `Raw` tool before every `SceneLinear` one.
- **GPU.** Only a tool with `GPU = true` may ask
  `cx.gpu()` for the engine's device - a wgpu device of its own, opened the
  first time it is asked for.
- **Settings.** A serde struct with `#[serde(default)]`, each field a number,
  a boolean, or a string that is one of its choices. Its JSON is what an edit
  saves and what the cache key is made of. `VERSION` is saved with it; an
  edit saved by an older version goes through `migrate`, a newer one is
  refused. `FIELDS` gives a panel what the struct cannot say - range, step,
  unit, choices, a log scale, `enabled_when`, `advanced` - in the order the
  panel shows them, and numbers outside a range are clamped whenever
  settings are read or set.
- **defaults_for.** The settings a photo opens with, when they are the
  photo's own rather than the struct's `Default`: white balance starts at the
  camera's as-shot light, DNG Standard at the body's exposure offset. The
  engine makes an edit of them when a photo opens, and `null` in a patch puts
  a setting back to them (`Registry::defaults_for`, `Registry::merge`). The
  descriptor's `default` stays the struct's. darktable's `reload_defaults`.
- **Per-pixel tools.** A tool that changes each pixel on its own, from its
  settings and the pixel, sets `PIXEL`: a WGSL function named after its id,
  `fn <id>(c: vec3<f32>, px: Px) -> vec3<f32>`, how many `vec4<f32>`
  parameters it reads, and whether it reads the guided filter of its input.
  It has no `process`; `pixel_params` packs its settings for the GPU, or
  says `None` when they change nothing. Each run of consecutive per-pixel
  tools is one GPU dispatch, the pixel pass (`src/pixels/`): its `main` is
  written from the registry, calling each tool's function in order, so a new
  per-pixel tool is still one file and one line. `Px` gives the pixel's place
  (`coord`), its colour as the pass received it (`input`) and where the
  tool's parameters start (`p`, into `ag_params`); `common.wgsl` has the
  colour helpers. Given parameters of all zeros a tool leaves the colour
  alone. Helpers a tool needs carry its id as a prefix, or the name of the
  app's function they were copied from.
  A tool with a table too big for parameters (a map measured from the photo)
  declares `Pixel::data`, the most values it reads, and gives them from
  `pixel_data` as the `Arc` it keeps (`Context::measured`); the pass reads
  them with `ag_data(AG_DATA_AT_<ID> + i)` and sends them to the GPU again only
  when the `Arc` is not the one it had, so a slider moves none of it.
- **process.** Takes the input by reference and returns a new image, or
  `Ok(None)` for "nothing to do": the pipeline then keeps the input as the
  output rather than a copy.
- **Context.** `cx.source` is the photo as decoded, before any tool, for
  measurements that need the sensor's own data (capture sharpening reads its
  radius there). `cx.input_key` names the input exactly, for a tool that
  keeps a measurement between runs. `cx.measured(depends, make)` is that
  place: it measures the pass input once (`make` gets the picture and the
  `Anchor`, and returns the value with the bytes it holds), keeps it in a
  bounded cache (`MEASURED_BUDGET_BYTES`, least recently used out, dropped
  with the photo), and measures again only when the input key, the anchor's
  `matrix` or `depends` changes. The anchor's `exposure`, `sensor_white` and
  `offset` reach `make` and `cx.anchor()` but are not hashed: a measurement that
  reads one names it in `depends`; a result only laid out from the kept
  measurement is laid out per tick outside `measured`. The app asks through `app_params_measured`.

## The pipeline (`src/pipeline.rs`)

```rust
let mut p = Pipeline::standard()?;
let photo = Source::open("photo.cr3")?;
let preview = p.render(&photo, Size::Fit(1600, 1600))?;
p.set_edit(&p.registry().defaults_for(&photo))?;         // the photo's own starting point
p.apply(&serde_json::from_value(json!({ "rr_presence": { "vibrance": 30 } }))?)?;
let again = p.render(&photo, Size::Fit(1600, 1600))?;   // runs the pixel pass only
```

The steps are the tools in registry order, with the develop between the last
`Raw` tool and the first `SceneLinear` one, and for a preview a resize right
after the develop. Each step's result is kept under a key made of its input's
key and its own settings. Changing a tool's settings changes its key and every
key after it, so a render finds the last step it still has and runs only what
follows. Setting something back finds the earlier results again. A preview's
tools run on the small picture, and a radius in sensor pixels is scaled by the
picture's `scale()`.

Each run of per-pixel tools is one step, `pixels`, run on the GPU. Its
input goes up once, as half floats - the app's input format - and stays,
with its guided filter worked out beside it, for as long as that input is
the same; a render after that writes the tools' parameters, dispatches, and
reads back. The engine's view of a photo comes straight out of the last
run: the pass cuts, zooms and encodes the frame itself (`render_frame`),
reading for each frame pixel the render pixel `frame.rs` picks, so a slider
tick sends parameters and reads back what is shown. The structure is the
app's: `gpu_processing.rs` keeps its input texture and guided filter the
same way, and `shader.wgsl`'s `main` calls its adjustments one after
another on each pixel. Ours: the calls are written from the registry, not
by hand. `run_pixel_tools` runs every per-pixel tool on a picture of one's
own, for tests.

A preview that half the photo still covers - a fitted view, below 50% -
develops at half size (`develop_half`): each 2 x 2 block of a Bayer mosaic is
one pixel, as in LibRaw's `half_size` (RAWmakase's draft decode) and
darktable's preview pipe, here with rawler's own `Superpixel3Channel`; white
balance, the camera matrix and the default crop are rawler's, as at full
size. So a screen-sized result takes no sensor-sized picture. The `Raw` tools
still run on the whole mosaic first, so highlight recovery is the same at
every size. Other sensors (X-Trans, sRAW, linear DNG) and larger previews
resize the full develop. `tests/preview.rs` holds a half-size preview to the
full develop made small by the gates RAWmakase holds its own half-size develop
to: colour as CIEDE2000 between blocks, detail as the luminance Laplacian's
energy, and time against the full develop; and the crop in the same place.

Results are kept up to a memory budget (`set_cache_budget_bytes`, 1.5 GB by
default, for a 16 GB laptop), least recently used first out. The budget is
counted by what is held: a picture two steps share (one passed its input
through) is counted once, for as long as either holds it, and the photo's own
decoded mosaic is shared with the photo, not copied. Room is made for a result,
and for what the develop holds while it runs, before it is made - never by
letting go of the step's input, which would free nothing while it is read. The
input of the tool changed last - where the next tick of the same slider
starts - and the result just made go last. What a tool needs while it runs
comes on top, and so does the pixel pass's input and guided filter, kept on
the GPU. `tests/memory.rs` counts what the engine holds - every byte its Rust
code allocates and the GPU memory wgpu holds for it - and holds the peak to
the budget plus what the design keeps outside the cache: the photo's mosaic
(2 bytes a pixel), the picture the pixel pass reads on the GPU (8) and 256 MB
of bands. Counted, the figure is the same on any machine; the whole process's
peak, the driver's share with it, is printed beside it.

`last_render()` says which steps ran and how long each took; `runs(name)`
counts them; `render_unless` gives up between steps when asked; `forget`
lets go of a photo's results.

## Adding a tool

1. A file, `src/tools/xx_name.rs`, with the settings struct, the tool type and
   its `process`:

   ```rust
   use serde::{Deserialize, Serialize};
   use crate::{Context, Error, Field, Image, Result, Section, Stage, Tool};

   #[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
   #[serde(default)]
   pub struct Settings { pub amount: f32 }
   impl Default for Settings { fn default() -> Self { Self { amount: 0.0 } } }
   impl crate::Settings for Settings {
       const VERSION: u32 = 1;
       const FIELDS: &'static [Field] = &[Field::new("amount").range(0.0, 1.0).step(0.01)];
   }

   #[derive(Default)]
   pub struct XxName;
   impl Tool for XxName {
       const ID: &'static str = "xx_name";
       const STAGE: Stage = Stage::SceneLinear;
       const SECTION: Section = Section::Effects;
       type Settings = Settings;
       fn process(&self, s: &Settings, input: &Image, _cx: &Context) -> Result<Option<Image>> {
           if s.amount == 0.0 { return Ok(None); }
           let rgb = input.as_rgb().ok_or_else(|| Error::Tool {
               tool: Self::ID, message: format!("was handed {}", input.describe()) })?;
           let pixels = rgb.pixels.iter().map(|p| p.map(|v| v * (1.0 + s.amount))).collect();
           Ok(Some(Image::Rgb(rgb.with_pixels(pixels))))
       }
   }
   ```

2. One line in the `registry!` list in `src/registry.rs`, where it should run:

   ```rust
   "tools/xx_name.rs" => xx_name::XxName,
   ```

A tool too big for one file is a folder with a `mod.rs` - `rt_capture_sharpen/` keeps its radius, contrast and GPU passes apart - and its line names `tools/<id>/mod.rs`.

That line declares the module and registers the tool. Nothing else changes:
the pipeline's order, the interface's panel, the settings in an edit and the
cache all come from the registry. `tests/fourth_tool.rs` proves it with a
tool in a file of its own.

A tool copied from somewhere says so above each copied function - source file
and commit - and gets a `CHANGELOG.md` entry naming the upstream file and
commit.

## The tools

| Id                    | Stage       | Section | GPU        | What                                                                                                                                                                                                         | From                                                                                                                                                                                                                              |
| --------------------- | ----------- | ------- | ---------- | ------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------ | --------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| `dt_highlights`       | Raw         | tone    | no         | Rebuild clipped channels from the ones that survived, and make what nothing survived white rather than magenta                                                                                               | `mods/highlights.rs` - Argentum's code, after darktable's opposed reconstruction                                                                                                                                                  |
| `rt_capture_sharpen`  | SceneLinear | detail  | yes        | Richardson-Lucy deconvolution of the luminance, through a contrast mask, with the radius read from the RAW                                                                                                   | RawTherapee `capturesharpening.cc` and `rt_algo.cc`, via `mods/sharpen.rs`, `mods/sharpen_gpu.rs`, `shaders/sharpen.wgsl`                                                                                                         |
| `ag_exposure`         | SceneLinear | basic   | pixel pass | Exposure, in stops                                                                                                                                                                                           | RapidRAW's `apply_linear_exposure` in `shader.wgsl`                                                                                                                                                                               |
| `rr_white_balance`    | SceneLinear | basic   | pixel pass | Temperature in kelvin and tint, starting at the camera's as-shot light: Bradford cone gains from that light to the one set                                                                                   | RapidRAW 1.6.5's Kelvin engine: `white_balance.rs`, `read_as_shot_white_balance` in `raw_processing.rs`, `apply_white_balance` in `shader.wgsl`                                                                                   |
| `rr_basic_tone`       | SceneLinear | basic   | pixel pass | Contrast, highlights, shadows, whites, blacks; the last four move the light a pixel sits in and keep its detail, measured by a guided filter on log luminance                                                | RapidRAW `apply_tonal_adjustments`, `apply_highlights_adjustment`, `sample_gf_tex` and `main`'s detail in `shader.wgsl`; the filter is the app's `guided.wgsl`, used in place, run as `build_guided_coeffs` runs it               |
| `rr_presence`         | SceneLinear | basic   | pixel pass | Vibrance and saturation                                                                                                                                                                                      | RapidRAW `apply_creative_color` in `shader.wgsl`                                                                                                                                                                                  |
| `dt_saturation_curve` | Color       | color   | pixel pass | Saturation and brilliance as a function of how saturated a colour already is, measured against the edge of Rec. 2020 in darktable UCS: hold back the vivid colours or lift the dull ones, and leave the rest | darktable 5.8.0 `src/iop/satcurvergb.c` (the dt UCS formula, without its guided filter), the conversions of `colorspaces_inline_conversions.h`, the gamut table of `darktable_ucs_22_helpers.h` and the spline of `curve_tools.c` |
| `ag_dng_standard`     | SceneLinear | tone    | pixel pass | Argentum's default RAW look: the body's exposure offset and Adobe's ACR3 curve, applied hue-preserving (RGBTone) in linear ProPhoto                                                                          | `mods/dng_standard.rs`, `mods/dng_baseline.tsv` (read in place), `rt_rgb_tone` and `ag_dng_standard` in `modules.wgsl`; RawTherapee, RAWmakase, the DNG SDK                                                                       |

The order is the app's: capture sharpening first, since it undoes the lens
and the sensor, then exposure, white balance, the tone sliders, presence,
and DNG Standard, which takes the place of the app's tone mapper. The app's
sliders run from -100 to 100 and so do these; exposure is in stops, where
the app's slider moves 1.25 stops a step.

The per-pixel tools' WGSL is the app's functions as written, but for where
their inputs come from, which each file says. The colour helpers they share
are `src/pixels/common.wgsl`, and their CPU counterparts, for the histogram
and the tests, `src/colour.rs`.

## The tests

| Test                                                                                                                                                                                                                                                                                                                         | File                            | Needs                                                                              |
| ---------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | ------------------------------- | ---------------------------------------------------------------------------------- |
| A fourth tool is one file and one registry line                                                                                                                                                                                                                                                                              | `tests/fourth_tool.rs`          | nothing                                                                            |
| Changing a tool re-runs it and what follows, counted; the cache stays within its budget                                                                                                                                                                                                                                      | `tests/rerun.rs`                | nothing; capture sharpening runs for real with a GPU                               |
| The same, counted and timed on a real photo                                                                                                                                                                                                                                                                                  | `tests/rerun.rs`                | `AG_RAW`                                                                           |
| `dt_highlights` bit-identical to `mods/highlights.rs`                                                                                                                                                                                                                                                                        | `tests/parity_highlights.rs`    | nothing; real photos with `AG_RAW`/`AG_RAWS`                                       |
| `rt_capture_sharpen`: automatic radius and contrast bit-identical, passes within one half-float step of `mods/sharpen_gpu.rs`                                                                                                                                                                                                | `tests/parity_sharpen.rs`       | a GPU for the passes; real photos with `AG_RAW`/`AG_RAWS`                          |
| `ag_exposure` within 4 f32 steps of the app's `apply_linear_exposure`; through the pipeline, a half-float step of exact                                                                                                                                                                                                      | `tests/parity_exposure.rs`      | a GPU                                                                              |
| `rr_white_balance`: as-shot light and cone gains identical to `white_balance.rs`; pixels within 2 x 10^-6 of `apply_white_balance`                                                                                                                                                                                           | `tests/parity_white_balance.rs` | a GPU for the pixels; real photos with `AG_RAW`/`AG_RAWS`                          |
| `rr_basic_tone` end to end on a picture - the app's guided filter, its detail, its sliders - within 2 x 10^-5                                                                                                                                                                                                                | `tests/parity_basic_tone.rs`    | a GPU                                                                              |
| `rr_presence` within 2 x 10^-5 of `apply_creative_color`                                                                                                                                                                                                                                                                     | `tests/parity_presence.rs`      | a GPU                                                                              |
| `ag_dng_standard`: offsets identical; the curve within a tenth of a level at the app's 16 points; the whole within the app's spline                                                                                                                                                                                          | `tests/parity_dng_standard.rs`  | a GPU for the pixels; real photos with `AG_RAW`/`AG_RAWS`                          |
| A per-pixel tool is one file and one line, and the pass takes it from the registry                                                                                                                                                                                                                                           | `tests/pixel_tool.rs`           | a GPU, but for the descriptor and the source check                                 |
| The generated TypeScript and fixtures are current                                                                                                                                                                                                                                                                            | `tests/contract.rs`             | nothing                                                                            |
| Open, apply, view, events, latest-wins, errors; the size `open` reports is the developed size                                                                                                                                                                                                                                | `tests/engine_api.rs`           | nothing; real photos with `AG_RAW`/`AG_RAWS`                                       |
| A slider tick at preview size, every tool on, stays within its budget (25 ms)                                                                                                                                                                                                                                                | `tests/budgets.rs`              | `AG_RAW`, a GPU                                                                    |
| A half-size preview is the full develop made small - size, crop, colour (CIEDE2000), detail - and faster, by RAWmakase's gates for its own                                                                                                                                                                                   | `tests/preview.rs`              | nothing; real photos with `AG_RAW`/`AG_RAWS`                                       |
| What the engine holds (its heap and its GPU memory, counted), fitted and at 100% with a slider dragged, stays within the cache's budget plus the mosaic, the GPU's input and the bands, and within one full-size picture plus the mosaic and the bands while the photo is only fitted; a closed photo's memory is given back | `tests/memory.rs`               | a GPU, a software one included (a synthetic 61 MP photo); a real one with `AG_RAW` |
| A closed photo is gone, its edit handed back; reopened with it, it renders the same                                                                                                                                                                                                                                          | `tests/open_close.rs`           | a GPU for the renders                                                              |

`AG_RAW` names one RAW file and `AG_RAWS` several, separated by `;`, as the
app's own tests take them. Unset, the real-photo tests say they skipped and
pass; without a GPU adapter, so do the GPU ones.

A budget is set from its first measurement and never raised. The slider tick
is timed end to end - patch in, frame event out - in a test binary of its own,
since tests in one process share a thread pool.

The app's side of each parity test is the app's own file, compiled unchanged
by `reference/` - a test-only crate that points at `src-tauri/src/` and
stands in for the few things those files reach for in the rest of the app.
When one of them changes what it imports, that crate stops compiling, which
is the moment to check whether the engine's copy has fallen behind.

Every parity test of a per-pixel tool runs the engine's pixel pass and the
app's own function on the same GPU, on values a half float holds exactly,
since the pass reads its input in half floats as the app does. For the
app's shader functions the same holds on the GPU:
`tests/common/app_shader.rs` compiles `modules.wgsl` and `shader.wgsl` from
disk as the app does, adds an entry point that calls one of their functions
per element, and reads the answers back. Struct offsets in their uniform are
read off the WGSL by naga, never restated.

Golden renders are kept outside the repository, in `AG_GOLDEN` or the
target directory's `tmp/golden`: they are of local photos. The first run
records them; `sheet.html` beside them shows every case side by side. They
are not refreshed by themselves: after a change that moves the pictures on purpose
(a new default, a tool taken over), delete the folder and run the test again, or it
reports every case as changed. A worktree made from a copy of another build starts with
that build's goldens.

The sharpening tolerance: the app reads and writes half floats, the engine
keeps f32 and gets back from the GPU only the factor each pixel's luminance
moved by. Given the same input, both run the same passes, and every channel
has to agree within one step of the app's half-float output. Measured, it is
tighter than that: on every value of every case tested, the app's output is
the engine's stored as a half float, rounded one way or the other.

## Not here yet

- **The app's decode fix-ups** in `mods/decode.rs`: Canon sRAW levels, old
  Canon white balance, the multi-exposure exception, camera profiles. The
  engine decodes with plain rawler, so sRAW levels in particular are not yet
  the app's.
- **Orientation.** The develop leaves the picture as the sensor saw it.
- **A file's metadata.** `Source` carries the decoded image only, so DNG
  Standard takes every file's offset from its body's row: a DNG's own
  BaselineExposure and the app's stop off below a body's lowest native ISO
  wait for it.
- Masks and the editor's other tools - later steps.
