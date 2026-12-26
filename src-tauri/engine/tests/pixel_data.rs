//! Data a per-pixel tool reads besides its parameters (`Tool::pixel_data`,
//! `Pixel::data`, `ag_data` in the pass): the tool is `support/ag_mapped.rs`,
//! four factors made once through `Context::measured`.
//!
//! The pass reads them on the GPU; they are sent once while the tool hands
//! over the same `Arc`, whatever the slider does; the real bytes of the table
//! are what the cache counts; the app's source names where each tool's data
//! starts, and a tool that gives more than it declared is refused.

#[path = "support/ag_mapped.rs"]
mod ag_mapped;
mod common;

use std::sync::Arc;

use ag_mapped::AgMapped;
use argentum_engine::{Error, GpuSlot, Pipeline, Registry, Rgb, app_slots, app_source};

const FACTORS: [f32; 4] = [2.0, 3.0, 4.0, 5.0];

fn picture() -> Rgb {
    let pixels = (0..64)
        .map(|i| {
            let level = 0.05 + 0.01 * (i % 8) as f32;
            [level, level * 0.5, level * 0.25]
        })
        .collect();
    Rgb::new(8, 8, pixels)
}

fn pipeline(gpu: Arc<argentum_engine::Gpu>, patch: serde_json::Value) -> Pipeline {
    let mut p = Pipeline::with_gpu(
        Arc::new(Registry::new().with::<AgMapped>()),
        GpuSlot::with(gpu),
    )
    .unwrap();
    p.apply(&serde_json::from_value(serde_json::json!({ "ag_mapped": patch })).unwrap())
        .unwrap();
    p
}

#[test]
fn a_pixel_reads_its_tables_value_in_the_pass() {
    let Some(gpu) = common::gpu("a_pixel_reads_its_tables_value_in_the_pass") else {
        return;
    };
    let (rgb, source) = (picture(), common::source(64, 48));
    let mut p = pipeline(gpu, serde_json::json!({ "gain": 1.0 }));
    let out = p.run_pixel_tools(&source, &rgb).unwrap();
    for (i, (before, after)) in rgb.pixels.iter().zip(&out.pixels).enumerate() {
        let (x, y) = (i % 8, i / 8);
        let f = FACTORS[usize::from(x >= 4) + 2 * usize::from(y >= 4)];
        for c in 0..3 {
            assert!(
                (after[c] - before[c] * f).abs() < 1e-3 * f,
                "pixel {i}: {after:?} from {before:?} times {f}"
            );
        }
    }
}

#[test]
fn the_table_is_made_and_sent_once_across_twenty_ticks() {
    let Some(gpu) = common::gpu("the_table_is_made_and_sent_once_across_twenty_ticks") else {
        return;
    };
    let (rgb, source) = (picture(), common::source(64, 48));
    let mut p = pipeline(gpu, serde_json::json!({ "gain": 0.5 }));
    for i in 1..=20 {
        p.apply(
            &serde_json::from_value(
                serde_json::json!({ "ag_mapped": { "gain": i as f32 / 40.0 } }),
            )
            .unwrap(),
        )
        .unwrap();
        p.run_pixel_tools(&source, &rgb).unwrap();
    }
    assert_eq!(p.data_uploads(), 1, "the same table, the same upload");
    assert_eq!(p.measured_bytes(), 16, "its real bytes: four values");
    // A setting the table reads makes another, and sends it.
    p.apply(&serde_json::from_value(serde_json::json!({ "ag_mapped": { "version": 1 } })).unwrap())
        .unwrap();
    p.run_pixel_tools(&source, &rgb).unwrap();
    assert_eq!(p.data_uploads(), 2);
    assert_eq!(p.measured_bytes(), 32);
}

#[test]
fn the_apps_source_says_where_each_tools_data_starts() {
    let registry = Registry::new().with::<AgMapped>();
    let source = app_source(&registry);
    assert!(
        source.contains("const AG_DATA_AT_AG_MAPPED: u32 = 0u;"),
        "{source}"
    );
    let slots = app_slots(&registry);
    assert_eq!(slots.len(), 1);
    assert_eq!(slots[0].data, 0..4);
    // Of the standard tools, Local tone and Dehaze read any.
    let with_data: Vec<_> = app_slots(&argentum_engine::standard())
        .into_iter()
        .filter(|s| !s.data.is_empty())
        .map(|s| s.tool)
        .collect();
    assert_eq!(
        with_data,
        [
            "rm_local_tone",
            "rm_dehaze",
            "rm_camera_look",
            "dt_saturation_curve",
            "rm_black_white"
        ]
    );
}

#[test]
fn a_tool_that_gives_more_than_it_declared_is_refused() {
    let Some(gpu) = common::gpu("a_tool_that_gives_more_than_it_declared_is_refused") else {
        return;
    };
    let (rgb, source) = (picture(), common::source(64, 48));
    let mut p = pipeline(gpu, serde_json::json!({ "gain": 1.0, "extra": 1 }));
    let err = p.run_pixel_tools(&source, &rgb).unwrap_err();
    assert!(
        matches!(
            err,
            Error::Tool {
                tool: "ag_mapped",
                ..
            }
        ),
        "{err}"
    );
}
