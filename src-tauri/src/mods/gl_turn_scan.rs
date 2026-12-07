//! Every user of the shared GPU state takes the turn first. Ours; tests only.
//!
//! The rule is `mods/gl_turn.rs`'s: on OpenGL a thread that touches the GPU
//! without the turn can wait inside wgpu past its limit and panic, "Could not
//! lock adapter context". Emptying the image cache counts: dropping a texture
//! frees it at once, and freeing it takes the GL context. Five places once set
//! `gpu_image_cache` to `None` without the turn, which is how this test came to
//! be; they now go through `gl_turn::clear_image_cache`.
//!
//! The scan reads each function of the app: where its body first names the
//! processor or its image cache, the turn must already have been taken above. Only that first
//! place is checked: a function that gives the turn back and then touches the state again
//! passes, so keep the turn for as long as the state is in hand.

use super::ui_thread::{flat, functions, sources};

/// The shared GPU state a render holds: the processor and its image cache.
const GPU_STATE: [&str; 3] = [".gpu_image_cache", ".gpu_processor", "lock_processor("];

/// How a function takes the turn. `take_on` and `clear_under_turn` are `gl_turn.rs`'s own.
const TAKES_THE_TURN: [&str; 3] = ["gl_turn::take", "take_on(", "clear_under_turn("];

/// Functions that touch the GPU state without the turn, each with its reason.
const EXEMPT: [(&str, &str); 2] = [
    // The lock itself: every caller takes the turn first, and is scanned.
    ("gpu_processing.rs", "lock_processor"),
    // After a lost device, under the context lock. The viewer's fit holds the
    // turn while it waits for that lock (viewer_surface.rs), so waiting for the
    // turn here could close a circle. Pre-existing, RapidRAW cc480a4e.
    ("gpu_processing.rs", "get_or_init_gpu_context"),
];

fn exempt(path: &std::path::Path, name: &str) -> bool {
    EXEMPT
        .iter()
        .any(|(file, function)| path.ends_with(file) && name == *function)
}

#[test]
fn the_gpu_state_is_touched_only_with_the_turn() {
    let mut caught = Vec::new();
    for (path, source) in sources() {
        // Only the files that name the state are read as functions: some others hold a lone
        // brace in a string, which would end a body in the wrong place.
        let names_it = GPU_STATE.iter().any(|w| flat(&source).contains(w));
        if !names_it || path.ends_with("ui_thread.rs") || path.ends_with("gl_turn_scan.rs") {
            continue;
        }
        for (name, body) in functions(&source) {
            if exempt(&path, name) {
                continue;
            }
            let body = flat(body);
            let Some(first) = GPU_STATE.iter().filter_map(|w| body.find(w)).min() else {
                continue;
            };
            let before = &body[..first];
            if !TAKES_THE_TURN.iter().any(|w| before.contains(w)) {
                caught.push(format!("{} in {}", name, path.display()));
            }
        }
    }
    assert!(caught.is_empty(), "touched without the turn: {caught:#?}");
}

/// The exemptions name functions that exist, so a rename cannot hide one.
#[test]
fn every_exemption_names_a_function_that_exists() {
    let sources = sources();
    for (file, function) in EXEMPT {
        let found = sources.iter().any(|(path, source)| {
            path.ends_with(file) && functions(source).iter().any(|(n, _)| *n == function)
        });
        assert!(found, "{function} in {file}");
    }
}
