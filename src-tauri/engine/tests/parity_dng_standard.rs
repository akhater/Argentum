//! `ag_dng_standard`'s offsets against the app's table (`mods/dng_standard.rs` and
//! `mods/profiles.rs`, compiled unchanged by the reference crate): each body's
//! exposure offset by make and model, identical, and a photo's own. The tool's
//! pixels are held to the app's shader in `ag_dng_standard_tool`.

mod common;

use argentum_engine::Source;
use argentum_engine::tools::ag_dng_standard;
use argentum_engine_reference::mods::dng_standard as app;

fn app_offset(make: &str, model: &str, levels: Option<[f32; 2]>) -> f32 {
    app::baseline(&app::Facts {
        make: make.into(),
        model: model.into(),
        levels,
        ..Default::default()
    })
    .ev
}

#[test]
fn each_bodys_offset_is_the_apps() {
    let table = include_str!("../../src/mods/dng_baseline.tsv");
    let mut asked = vec![
        ("Nobody".to_string(), "X1".to_string()),
        ("Canon".to_string(), "EOS 9999D".to_string()),
        ("NIKON CORPORATION".to_string(), "NIKON D750".to_string()),
        (String::new(), String::new()),
    ];
    for line in table
        .lines()
        .filter(|l| !l.trim().is_empty() && !l.starts_with('#') && !l.starts_with("before\t"))
    {
        let fields: Vec<&str> = line.split('\t').collect();
        for name in fields[1].split('|') {
            asked.push((fields[0].to_string(), name.to_string()));
            asked.push((fields[0].to_uppercase(), format!("{} {name}", fields[0])));
        }
    }
    // With no levels, and with a photo's levels other than any sample's.
    for levels in [None, Some([2048.0, 14351.0])] {
        for (make, model) in &asked {
            assert_eq!(
                ag_dng_standard::baseline(make, model, levels).to_bits(),
                app_offset(make, model, levels).to_bits(),
                "{make} / {model} / {levels:?}"
            );
        }
    }
    eprintln!("\n  {} make and model pairs, all the app's", asked.len());
}

#[test]
fn a_photos_offset_is_its_bodys() {
    eprintln!();
    for path in common::raws("a_photos_offset_is_its_bodys") {
        let bytes = std::fs::read(&path).unwrap();
        let source = Source::decode(&bytes).unwrap();
        let edit = argentum_engine::standard().defaults_for(&source).unwrap();
        let ours = edit.tools["ag_dng_standard"].settings["baseline_exposure_ev"]
            .as_f64()
            .unwrap() as f32;
        let facts = app::facts(&bytes).unwrap();
        let app_full = app::baseline(&facts).ev;
        let name = path.file_name().unwrap().to_string_lossy();
        eprintln!(
            "  {name:<52} {} {}, ISO {:?}: ours {ours:+.2} EV, the app's {app_full:+.2} EV, held back {:?}",
            facts.make, facts.model, facts.iso, facts.held_back
        );
        // By make, model and the photo's levels, the app's; ISO, a DNG's own
        // offset and what a highlight-protecting camera mode held back
        // (mods/highlight_protection.rs) are not read by the engine yet.
        assert_eq!(
            ours,
            app_offset(&facts.make, &facts.model, facts.levels),
            "{name}"
        );
    }
}
