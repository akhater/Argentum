//! The program the engine path compiles, held by a recorded hash. Ours, test-only.
//!
//! Classic, the hand-written shader, used to be the reference the engine path was
//! compared with. What the engine path compiles is a program, so the program itself
//! is what is held now: for each variant the app builds (the two precisions, and the
//! sites compiled in per group, `engine_params::SITE_GROUPS`), the generated shader
//! is parsed and validated by naga, stripped of everything no entry point reaches,
//! written back as WGSL (which drops comments, spacing and spans) and hashed. Equal
//! hashes mean the same program runs on every backend: a change that leaves them
//! equal cannot move a pixel, and one that moves them is a change to the picture
//! or to the program's size, and says so.
//!
//! The hashes are in `tests/engine/programs.tsv`, recorded by
//! `AG_ENGINE_RECORD=1 cargo test --lib mods::engine_program::`. A new naga version
//! may write the same program differently: the hashes move with it, and that is
//! the reason to give when they are recorded again.
//!
//! The functions a change left unused are listed by
//! `cargo test --lib mods::engine_program::dead_functions -- --ignored --nocapture`:
//! what a pull request deleting hand code may delete.

use std::collections::BTreeSet;
use std::path::PathBuf;

use sha2::{Digest, Sha256};

use crate::mods::engine_params::{Live, SITE_GROUPS};
use crate::mods::export_precision::Precision;

/// The file of recorded hashes.
fn recorded_path() -> PathBuf {
    PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/engine/programs.tsv")
}

/// The variants the app builds: each precision, with the first group always and every
/// combination of the others.
fn variants() -> Vec<(String, Precision, Live)> {
    let mut out = Vec::new();
    for (precision, name) in [(Precision::Preview, "preview"), (Precision::High, "high")] {
        for extra in 0..(1u32 << (SITE_GROUPS.len() - 1)) {
            let mut live = Live::NONE;
            let mut groups = vec!["g0".to_string()];
            for site in SITE_GROUPS[0] {
                live = live.with(site);
            }
            for (n, group) in SITE_GROUPS.iter().enumerate().skip(1) {
                if extra & (1 << (n - 1)) != 0 {
                    groups.push(format!("g{n}"));
                    for site in *group {
                        live = live.with(site);
                    }
                }
            }
            out.push((format!("{name} {}", groups.join("+")), precision, live));
        }
    }
    out
}

/// The module as naga builds it from `source`, validated.
fn parsed(source: &str) -> naga::Module {
    let module = naga::front::wgsl::parse_str(source).unwrap_or_else(|e| panic!("{e}"));
    validate(&module);
    module
}

fn validate(module: &naga::Module) -> naga::valid::ModuleInfo {
    naga::valid::Validator::new(
        naga::valid::ValidationFlags::all(),
        naga::valid::Capabilities::all(),
    )
    .validate(module)
    .unwrap_or_else(|e| panic!("{}", e.emit_to_string(""))) // the module is the app's own
}

/// The program: what an entry point reaches, written back as WGSL.
fn program(source: &str) -> String {
    let mut module = parsed(source);
    naga::compact::compact(&mut module, naga::compact::KeepUnused::No);
    let info = validate(&module);
    naga::back::wgsl::write_string(&module, &info, naga::back::wgsl::WriterFlags::empty())
        .expect("the program writes back as WGSL")
}

fn hash_of(source: &str) -> String {
    let digest = Sha256::digest(program(source).as_bytes());
    digest.iter().map(|b| format!("{b:02x}")).collect()
}

/// The names of the functions `source` defines that no entry point reaches.
fn dead_in(source: &str) -> BTreeSet<String> {
    let before = parsed(source);
    let mut after = before.clone();
    naga::compact::compact(&mut after, naga::compact::KeepUnused::No);
    let kept: BTreeSet<_> = after
        .functions
        .iter()
        .filter_map(|(_, f)| f.name.clone())
        .collect();
    before
        .functions
        .iter()
        .filter_map(|(_, f)| f.name.clone())
        .filter(|name| !kept.contains(name))
        .collect()
}

fn source_of(precision: Precision, live: Live) -> String {
    precision
        .argentum_source_for(live)
        .unwrap_or_else(|e| panic!("{e}"))
}

#[test]
fn the_programs_the_engine_path_compiles_are_the_recorded_ones() {
    let now: Vec<(String, String)> = variants()
        .into_iter()
        .map(|(name, precision, live)| (name, hash_of(&source_of(precision, live))))
        .collect();
    let text: String = now.iter().map(|(n, h)| format!("{n}\t{h}\n")).collect();
    if std::env::var("AG_ENGINE_RECORD").is_ok() {
        std::fs::write(recorded_path(), &text).unwrap();
        return;
    }
    let recorded = std::fs::read_to_string(recorded_path()).unwrap_or_default();
    let recorded: Vec<(&str, &str)> = recorded
        .lines()
        .filter_map(|l| l.split_once('\t'))
        .collect();
    let moved: Vec<&str> = now
        .iter()
        .filter(|(n, h)| !recorded.contains(&(n.as_str(), h.as_str())))
        .map(|(n, _)| n.as_str())
        .collect();
    assert!(
        moved.is_empty(),
        "the engine path now compiles another program for: {}.\n\
         If the change meant it (a picture or a program change, or a naga update that writes the\n\
         same program differently), record again and say why in the pull request:\n\
         AG_ENGINE_RECORD=1 cargo test --lib mods::engine_program::\n\
         (the file is src-tauri/tests/engine/programs.tsv)",
        moved.join(", ")
    );
}

#[test]
fn every_variant_is_listed_once_and_the_full_kernel_is_one_of_them() {
    let all = variants();
    let names: BTreeSet<_> = all.iter().map(|(n, ..)| n.clone()).collect();
    assert_eq!(names.len(), all.len());
    assert!(
        all.iter()
            .any(|(_, p, l)| *p == Precision::High && *l == Live::ALL)
    );
}

#[test]
#[ignore = "lists what a change left unused; run by hand"]
fn dead_functions() {
    for (name, precision, live) in variants() {
        let dead = dead_in(&source_of(precision, live));
        println!(
            "{name}: {} unused: {}",
            dead.len(),
            dead.into_iter().collect::<Vec<_>>().join(" ")
        );
    }
}
