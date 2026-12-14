//! The picture size the effects are authored for, and the guided filter's
//! sizes and strengths at it. Defined once here: the app's GPU pass and the
//! engine's both import them. WGSL cannot import Rust, so `shaders/shared.wgsl`
//! keeps its own `REFERENCE_DIMENSION`; the test below fails if the two differ.

/// A picture whose short side is this many pixels is the reference: effects
/// sized in pixels are authored for it and scale with the short side.
pub const REFERENCE_DIMENSION_PX: u32 = 1080;

/// The guided filter works on a copy whose short side is at most the reference.
pub const GF_COARSE_DIV: u32 = 4;
pub const GF_CLARITY_RADIUS_PX: f32 = 8.0;
pub const GF_CLARITY_EPS: f32 = 0.25;
pub const GF_STRUCTURE_RADIUS_PX: f32 = 40.0;
pub const GF_STRUCTURE_EPS: f32 = 0.5;
pub const GF_TONAL_RADIUS_PX: f32 = 10.0;
pub const GF_TONAL_EPS: f32 = 0.25;

#[cfg(test)]
mod tests {
    use super::*;

    /// The number after `const <name>: f32 =` in a WGSL source.
    fn wgsl_f32(source: &str, name: &str) -> f32 {
        let after = source
            .split(&format!("const {name}: f32 ="))
            .nth(1)
            .unwrap_or_else(|| panic!("{name} is not defined in the shader"));
        after
            .split(';')
            .next()
            .unwrap()
            .trim()
            .parse()
            .unwrap_or_else(|e| panic!("{name} is not a plain number: {e}"))
    }

    #[test]
    fn the_shader_reference_is_the_rust_one() {
        let shared = include_str!("../../src/shaders/shared.wgsl");
        assert_eq!(
            wgsl_f32(shared, "REFERENCE_DIMENSION"),
            REFERENCE_DIMENSION_PX as f32
        );
    }
}
