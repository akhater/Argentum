// The pixel pass: every per-pixel tool of one run of the registry, on one
// pixel after another, in one dispatch.
//
// Written by src/pixels/mod.rs from this template: the shared helpers, each
// tool's WGSL, and one call per tool, in registry order, go at the three
// marked lines below. The structure is the `main` of the app's shader.wgsl
// @ c786c146, where the adjustments follow one another on one pixel; there
// the calls are written by hand, here the registry writes them.

@group(0) @binding(0) var ag_input: texture_2d<f32>;
@group(0) @binding(1) var<storage, read> ag_params: array<vec4<f32>>;
@group(0) @binding(2) var ag_gf_tonal: texture_2d<f32>;
@group(0) @binding(3) var ag_gf_coarse: texture_2d<f32>;
@group(0) @binding(4) var ag_frame: texture_storage_2d<rgba8unorm, write>;
@group(0) @binding(5) var ag_linear: texture_storage_2d<rgba32float, write>;
@group(0) @binding(6) var<storage, read> ag_columns: array<u32>;
@group(0) @binding(7) var<storage, read> ag_rows: array<u32>;
@group(0) @binding(8) var<storage, read> ag_data_values: array<f32>;

/// What a tool's function is given besides the colour so far.
struct Px {
    /// The pixel's place in the pass's input picture.
    coord: vec2<u32>,
    /// Its colour as the pass received it, before any tool here.
    input: vec3<f32>,
    /// Where the tool's parameters start, for `ag_param`.
    p: u32,
}

/// Every tool reads its parameters through this, so a host can define it
/// otherwise (the app's, in the app's shader).
fn ag_param(i: u32) -> vec4<f32> {
    return ag_params[i];
}

/// The size of the picture the pass reads, in pixels: what `px.coord` counts in.
/// A host defines it (the app's, over its own input texture), as `ag_param`'s.
fn ag_size() -> vec2<f32> {
    return vec2<f32>(textureDimensions(ag_input));
}

/// The data a tool reads besides its parameters, one value at a time, from
/// `AG_DATA_AT_<ID> + i`; the host defines the function, as `ag_param`'s.
fn ag_data(i: u32) -> f32 {
    return ag_data_values[i];
}

/// The log2 gain the local tone tool applied to the pixel in hand, for the tools
/// after it (Dehaze's airlight follows it); 0 when no tool wrote it. Set to 0
/// at the start of each pixel. A host declares it as well.
var<private> ag_log_gain: f32 = 0.0;

//@common

//@tools

/// The guided filter's coefficients at `abs_coord`, from a texture of any size
/// over the input picture.
fn ag_sample_gf(tex: texture_2d<f32>, abs_coord: vec2<u32>) -> vec4<f32> {
    let full = vec2<f32>(textureDimensions(ag_input));
    let low_i = vec2<i32>(textureDimensions(tex));
    let p = (vec2<f32>(abs_coord) + 0.5) / full * vec2<f32>(low_i) - 0.5;
    let fl = floor(p);
    let w = p - fl;
    let max_idx = low_i - vec2<i32>(1);
    let c0 = clamp(vec2<i32>(fl), vec2<i32>(0), max_idx);
    let c1 = clamp(vec2<i32>(fl) + vec2<i32>(1), vec2<i32>(0), max_idx);
    let v00 = textureLoad(tex, c0, 0);
    let v10 = textureLoad(tex, vec2<i32>(c1.x, c0.y), 0);
    let v01 = textureLoad(tex, vec2<i32>(c0.x, c1.y), 0);
    let v11 = textureLoad(tex, c1, 0);
    return mix(mix(v00, v10, w.x), mix(v01, v11, w.x), w.y);
}

/// The detail the tone tool reads (a tool with `detail`), as the app's `main`
/// measures it: the log luminance of the pixel as the pass received it, less the
/// line the guided filter fitted there (x), and that line less the coarse scale's
/// (y). A host defines it otherwise: the app's are the two values its `main`
/// holds when it calls the tool.
fn ag_tonal_detail(px: Px) -> vec2<f32> {
    let gf_i = log2(max(get_luma(max(px.input, vec3<f32>(0.0))), 1.0e-4));
    let tonal = ag_sample_gf(ag_gf_tonal, px.coord).xy;
    let fitted = tonal.x * gf_i + tonal.y;
    let broad = ag_sample_gf(ag_gf_coarse, px.coord).xy;
    return vec2<f32>(gf_i - fitted, fitted - (broad.x * gf_i + broad.y));
}

fn ag_chain(coord: vec2<u32>) -> vec3<f32> {
    let input = textureLoad(ag_input, coord, 0).rgb;
    ag_log_gain = 0.0;
    var c = input;
//@calls
    return c;
}

// The view's frame: each frame pixel reads the input pixel the CPU picked
// for its column and row (frame.rs), so cut and zoom are the CPU's exactly,
// and is encoded as the app's final `linear_to_srgb`.
@compute @workgroup_size(8, 8, 1)
fn ag_frame_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(ag_frame);
    if (id.x >= size.x || id.y >= size.y) {
        return;
    }
    let c = ag_chain(vec2<u32>(ag_columns[id.x], ag_rows[id.y]));
    textureStore(ag_frame, id.xy, vec4<f32>(linear_to_srgb(c), 1.0));
}

// The whole picture, linear light, for a render that is not a view.
@compute @workgroup_size(8, 8, 1)
fn ag_linear_main(@builtin(global_invocation_id) id: vec3<u32>) {
    let size = textureDimensions(ag_linear);
    if (id.x >= size.x || id.y >= size.y) {
        return;
    }
    textureStore(ag_linear, id.xy, vec4<f32>(ag_chain(id.xy), 1.0));
}
