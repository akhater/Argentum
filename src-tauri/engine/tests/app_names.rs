//! The engine's WGSL as the app composes it must not define a name the app's
//! own shader already defines: `app_source` is laid beside `shader.wgsl`,
//! and a function or constant defined twice does not compile. A tool that
//! copies one of the app's functions gives it a name of its own
//! (`apply_creative_color` is `rr_creative_color`).

use std::collections::BTreeSet;

/// Names of tools the app has not taken over yet (its registry in
/// `mods/engine_params.rs` lists the ones it has): they are copies of the
/// app's own, and are renamed when the app takes the tool over. This list
/// only shrinks.
const NOT_TAKEN_OVER: [&str; 16] = [
    "AG_PROPHOTO_TO_SRGB",
    "AG_SRGB_TO_PROPHOTO",
    "GF_LUMA_FLOOR",
    "GF_REINJECT_SIGMA",
    "ag_dng_standard",
    "ag_dng_tone",
    "apply_highlights_adjustment",
    "apply_tonal_adjustments",
    "apply_white_balance",
    "rm_blacks",
    "rm_dehaze",
    "rm_local_tone",
    "rm_whites",
    "rt_rgb_tone",
    "sample_gf_tex",
    "shape_detail",
];

/// Every top-level `fn`, `const`, `struct`, `var` and `alias` name in `source`.
fn names(source: &str) -> BTreeSet<String> {
    let mut out = BTreeSet::new();
    for line in source.lines() {
        for word in [
            "fn ",
            "const ",
            "struct ",
            "alias ",
            "var<private> ",
            "var ",
        ] {
            if let Some(rest) = line.strip_prefix(word) {
                let name: String = rest
                    .chars()
                    .take_while(|c| c.is_alphanumeric() || *c == '_')
                    .collect();
                if !name.is_empty() {
                    out.insert(name);
                }
            }
        }
    }
    out
}

#[test]
fn no_tool_defines_a_name_the_apps_shader_defines() {
    let dir = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../src/shaders");
    let app: String = [
        "modules.wgsl",
        "shared.wgsl",
        "noise_reduction.wgsl",
        "shader.wgsl",
    ]
    .iter()
    .map(|f| {
        std::fs::read_to_string(dir.join(f))
            .unwrap()
            .replace("\r\n", "\n")
    })
    .collect::<Vec<_>>()
    .join("\n");
    let app = names(&app);
    assert!(
        app.contains("apply_creative_color"),
        "the app's names were read"
    );
    let ours = names(&argentum_engine::app_source(&argentum_engine::standard()));
    let both: Vec<_> = ours
        .intersection(&app)
        .filter(|n| !NOT_TAKEN_OVER.contains(&n.as_str()))
        .collect();
    assert!(both.is_empty(), "defined in both: {both:?}");
}
