//! The program the engine path compiles, held by a recorded hash. Ours, test-only.
//!
//! Classic, the hand-written shader, used to be the reference the engine path was
//! compared with. What the engine path compiles is a program, so the program itself
//! is what is held now: for each variant the app builds (the two precisions, and the
//! sites compiled in per group, `engine_params::SITE_GROUPS`), the generated shader
//! is parsed and validated by naga, stripped of everything no entry point reaches,
//! and hashed as naga's own debug text of what is left (no comments, spacing or source positions). Equal
//! hashes mean the same program runs on every backend: a change that leaves them
//! equal cannot move a pixel, and one that moves them is a change to the picture
//! or to the program's size, and says so.
//!
//! The hashes are in `tests/engine/programs.tsv`, recorded by
//! `AG_ENGINE_RECORD=1 cargo test --lib mods::engine_program::`.
//!
//! A naga version bump changes how a program is described, so it moves every hash at once.
//! Record them again only when `Cargo.lock`'s naga is what moved and nothing else did (the
//! pull request says so); any other move is a change to the program and is reviewed as one.
//!
//! The functions a change left unused are listed (naga's `compact`, which needs no feature
//! beyond the front end the app already builds, drops what no entry point reaches; the
//! names before and after are compared) by
//! `cargo test --lib mods::engine_program::dead_functions -- --ignored --nocapture`:
//! what a pull request deleting hand code may delete.

use std::collections::BTreeSet;
use std::path::PathBuf;

use sha2::{Digest, Sha256};
use wgpu::naga;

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

/// The program: what an entry point reaches, as naga's debug text.
fn program(source: &str) -> String {
    let mut module = parsed(source);
    // A named constant is kept by definition, used or not; without its name an unused one goes,
    // so a constant nothing reads (which compiles to nothing) does not move the hash.
    for (_, constant) in module.constants.iter_mut() {
        constant.name = None;
    }
    naga::compact::compact(&mut module, naga::compact::KeepUnused::No);
    validate(&module);
    // The constants are read where they are used, by value: the order the arenas hold them in
    // follows the order the source is lowered in, which deleting a function moves.
    let global_variables: Vec<String> = module
        .global_variables
        .iter()
        .map(|(_, v)| {
            let init = v.init.map(|h| value_of(&module, h));
            format!(
                "{:?} {:?} {:?} {:?} {init:?}",
                v.name, v.space, v.binding, v.ty
            )
        })
        .collect();
    let text = format!(
        "{:?}",
        (
            &module.types,
            &module.overrides,
            &global_variables,
            &module.functions,
            &module.entry_points
        )
    );
    without_spans(&inline_constants(&module, &text))
}

/// The value of a module-level expression, written out.
fn value_of(module: &naga::Module, at: naga::Handle<naga::Expression>) -> String {
    use naga::Expression as E;
    match &module.global_expressions[at] {
        E::Literal(l) => format!("{l:?}"),
        E::Constant(c) => value_of(module, module.constants[*c].init),
        E::ZeroValue(ty) => format!("zero({ty:?})"),
        E::Splat { size, value } => format!("splat({size:?},{})", value_of(module, *value)),
        E::Compose { ty, components } => {
            let parts: Vec<String> = components.iter().map(|c| value_of(module, *c)).collect();
            format!("compose({ty:?},[{}])", parts.join(","))
        }
        other => format!("{other:?}"),
    }
}

/// `Constant([n])` in the text, as the constant's value.
fn inline_constants(module: &naga::Module, text: &str) -> String {
    const OPEN: &str = "Constant([";
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find(OPEN) {
        let digits = &rest[at + OPEN.len()..];
        let len = digits
            .find(|c: char| !c.is_ascii_digit())
            .unwrap_or(digits.len());
        let value = digits[..len]
            .parse::<usize>()
            .ok()
            .filter(|_| digits[len..].starts_with("])"))
            .and_then(|i| {
                module
                    .constants
                    .iter()
                    .find(|(h, _)| h.index() == i)
                    .map(|(_, c)| value_of(module, c.init))
            });
        match value {
            Some(v) => {
                out.push_str(&rest[..at]);
                out.push_str(&format!("Constant<{v}>"));
                rest = &digits[len + 2..];
            }
            None => {
                out.push_str(&rest[..at + OPEN.len()]);
                rest = digits;
            }
        }
    }
    out.push_str(rest);
    out
}

/// The text without the positions in the source (`span_info: [Span { start: 0, end: 0 }, ...]`),
/// which a comment or a blank line moves.
fn without_spans(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find("span_info: [") {
        out.push_str(&rest[..at]);
        out.push_str("span_info: []");
        let tail = &rest[at..];
        let end = tail.find("] ").map_or(tail.len(), |e| e + 1);
        rest = &tail[end..];
    }
    out.push_str(rest);
    out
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

#[test]
fn comments_spacing_and_unused_functions_do_not_move_the_hash() {
    let plain = "@compute @workgroup_size(1) fn main() { var a = 1.0; a = a + 2.0; }";
    let dressed = "// a comment\nfn unused() -> f32 { return 3.0; }\n\n/* more */ @compute @workgroup_size(1) fn main() {\n    var a = 1.0;   a = a + 2.0;\n}\n";
    assert_eq!(hash_of(plain), hash_of(dressed));
    // A changed constant, and one changed token in a reachable function, each move it.
    let changed = plain.replace("2.0", "2.5");
    assert_ne!(hash_of(plain), hash_of(&changed));
    let flipped = plain.replace("a + 2.0", "a - 2.0");
    assert_ne!(hash_of(plain), hash_of(&flipped));
    let reached = "fn f() -> f32 { return 3.0; } @compute @workgroup_size(1) fn main() { var a = f(); a = a + 2.0; }";
    let reached_changed = reached.replace("return 3.0", "return 3.5");
    assert_ne!(hash_of(reached), hash_of(&reached_changed));
}

#[test]
#[ignore = "writes the programs for a look; run by hand"]
fn dump_programs() {
    let Some(dir) = std::env::var_os("AG_PROGRAM_OUT") else {
        println!("set AG_PROGRAM_OUT to a folder");
        return;
    };
    let dir = PathBuf::from(dir);
    std::fs::create_dir_all(&dir).unwrap();
    for (name, precision, live) in variants() {
        let text = program(&source_of(precision, live)).replace(", ", ",\n");
        std::fs::write(
            dir.join(format!("{}.txt", name.replace([' ', '+'], "_"))),
            text,
        )
        .unwrap();
    }
}

#[test]
fn a_constant_nothing_reads_does_not_move_the_hash_but_a_read_one_does() {
    let entry = "@compute @workgroup_size(1) fn main() { var x = A; x = x + B; }";
    let plain = format!("const A: f32 = 1.0; const B: f32 = 2.0; {entry}");
    // An unreferenced named constant compiles to nothing.
    let unread =
        format!("const UNUSED: f32 = 9.0; const A: f32 = 1.0; const B: f32 = 2.0; {entry}");
    assert_eq!(hash_of(&plain), hash_of(&unread));
    // Names are not the program: the same constants under other names.
    let renamed = "const P: f32 = 1.0; const Q: f32 = 2.0; @compute @workgroup_size(1) fn main() { var x = P; x = x + Q; }";
    assert_eq!(hash_of(&plain), hash_of(renamed));
    // A constant that is read moves it with its value, and two read constants with their
    // values swapped are another program.
    let valued = plain.replace("A: f32 = 1.0", "A: f32 = 1.5");
    assert_ne!(hash_of(&plain), hash_of(&valued));
    let swapped = format!("const A: f32 = 2.0; const B: f32 = 1.0; {entry}");
    assert_ne!(hash_of(&plain), hash_of(&swapped));
}

#[test]
fn the_order_constants_are_lowered_in_does_not_move_the_hash() {
    let entry = "@compute @workgroup_size(1) fn main() { var x = A; x = x + B; }";
    let plain = format!("const A: f32 = 1.0; const B: f32 = 2.0; {entry}");
    // Declared the other way round.
    let reordered = format!("const B: f32 = 2.0; const A: f32 = 1.0; {entry}");
    assert_eq!(hash_of(&plain), hash_of(&reordered));
    // A function nothing calls, which reads B before the entry point does, is dropped by
    // compaction; the constants are then in another order in the arena than without it.
    let early = format!(
        "const A: f32 = 1.0; const B: f32 = 2.0; fn unused() -> f32 {{ return B; }} {entry}"
    );
    assert_eq!(hash_of(&plain), hash_of(&early));
}

/// What no variant reaches: the names dead in every one of the variants.
#[test]
#[ignore = "lists what a change left unused in every variant; run by hand"]
fn dead_in_every_variant() {
    let mut all: Option<BTreeSet<String>> = None;
    for (_, precision, live) in variants() {
        let dead = dead_in(&source_of(precision, live));
        all = Some(match all {
            None => dead,
            Some(so_far) => so_far.intersection(&dead).cloned().collect(),
        });
    }
    let all = all.unwrap();
    println!(
        "dead in every variant: {} {}",
        all.len(),
        all.into_iter().collect::<Vec<_>>().join(" ")
    );
}
