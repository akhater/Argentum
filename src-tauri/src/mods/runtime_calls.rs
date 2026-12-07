//! A source check, no runtime code. Ours.
//!
//! `tokio::task::spawn_blocking` and `tokio::spawn` panic ("there is no reactor
//! running") when called from a thread with no Tokio context, such as the
//! main thread during start-up or a window-event handler. Tauri's own
//! `tauri::async_runtime::spawn` / `spawn_blocking` work from anywhere. A
//! direct Tokio call is safe inside an `async fn` (it runs on the runtime);
//! 26.48.1 crashed at every start because one sat in the synchronous setup
//! code. No test launches the app, so this test reads the source instead:
//! every direct Tokio spawn must be inside an `async fn`.

#[cfg(test)]
mod tests {
    use crate::mods::ui_thread::sources;
    use std::path::Path;

    const IMPORTED_BLOCKING: &str = "use tokio::task::spawn_blocking;";

    const CALLS: [&str; 3] = [
        "tokio::task::spawn_blocking(",
        "tokio::spawn(",
        "tokio::task::spawn(",
    ];

    /// The signature of the function a line sits in: the nearest line above it
    /// that declares one.
    fn enclosing_fn(lines: &[&str], at: usize) -> Option<String> {
        lines[..at]
            .iter()
            .rev()
            .find(|l| {
                let t = l.trim_start();
                (t.starts_with("fn ")
                    || t.contains(" fn ")
                    || t.starts_with("pub fn ")
                    || t.starts_with("async fn "))
                    && !t.starts_with("//")
            })
            .map(|l| l.trim().to_string())
    }

    /// `text` without the bodies of its `#[cfg(test)] mod` blocks, which run on a
    /// runtime. Other items behind a `#[cfg(test)]` (the test allocator, say) are
    /// production code and stay. Each removed body keeps its newlines, so line
    /// numbers in a failure still match the file.
    fn production_part(text: &str) -> String {
        const MARK: &str = "#[cfg(test)]";
        let mut kept = String::new();
        let mut rest = text;
        while let Some(at) = rest.find(MARK) {
            let head_at = at + MARK.len();
            let mut item = rest[head_at..].trim_start();
            while let Some(attr) = item.strip_prefix("#[") {
                item = attr.split_once(']').map_or("", |(_, r)| r).trim_start();
            }
            let item_at = rest.len() - item.len();
            kept.push_str(&rest[..head_at]);
            let is_test_mod = (item.starts_with("mod ") || item.starts_with("pub mod "))
                && item
                    .find('{')
                    .is_some_and(|open| !item[..open].contains(';'));
            if is_test_mod {
                // rustfmt closes a module with a `}` at the module's own indent. Brace
                // counting would not do: string literals here hold lone braces.
                let line_start = rest[..item_at].rfind('\n').map_or(0, |n| n + 1);
                let close = format!("\n{}}}", &rest[line_start..item_at]);
                let end = item_at
                    + rest[item_at..]
                        .find(&close)
                        .expect("a test module's closing brace")
                    + close.len();
                kept.push_str(&"\n".repeat(rest[head_at..end].matches('\n').count()));
                rest = &rest[end..];
            } else {
                rest = &rest[head_at..];
            }
        }
        kept.push_str(rest);
        kept
    }

    /// `line` calls `call` with no path in front of it: `spawn_blocking(`, not
    /// `tauri::async_runtime::spawn_blocking(`.
    fn bare_call(line: &str, call: &str) -> bool {
        line.match_indices(call).any(|(at, _)| {
            line[..at]
                .chars()
                .last()
                .is_none_or(|c| !(c.is_alphanumeric() || c == '_' || c == ':'))
        })
    }

    /// The direct Tokio spawns in `text` that do not sit in an `async fn`, as
    /// `file:line: in signature`. A file that imports Tokio's `spawn_blocking`
    /// also counts its bare calls.
    fn outside_async(name: &str, text: &str) -> Vec<String> {
        let production = production_part(text);
        let lines: Vec<&str> = production.lines().collect();
        let imports_blocking = production.contains(IMPORTED_BLOCKING);
        let mut found = Vec::new();
        // The command bodies in dispatch.rs's `commands!` invocation expand into
        // the `async fn json` that macro generates. The line scan cannot see that,
        // and the nearest `fn` above them is the macro's own `visit_commands`.
        let in_macro_bodies =
            |i: usize| name.ends_with("dispatch.rs") && lines[..i].contains(&"commands! {");
        for (i, line) in lines.iter().enumerate() {
            if line.trim_start().starts_with("//") || in_macro_bodies(i) {
                continue;
            }
            let spawns = CALLS.iter().any(|c| line.contains(c))
                || (imports_blocking && bare_call(line, "spawn_blocking("));
            if !spawns {
                continue;
            }
            let sig = enclosing_fn(&lines, i).unwrap_or_default();
            if !sig.contains("async fn") {
                found.push(format!("{}:{}: in `{}`", name, i + 1, sig));
            }
        }
        found
    }

    #[test]
    fn every_direct_tokio_spawn_is_inside_an_async_fn() {
        let mut found = Vec::new();
        for (path, text) in sources() {
            found.extend(outside_async(&path.display().to_string(), &text));
        }
        assert!(
            found.is_empty(),
            "a direct Tokio spawn outside an async fn panics when no runtime is current; \
             use tauri::async_runtime instead:\n{}",
            found.join("\n")
        );
    }

    /// The exemption above holds only while the macro's generated `json` is async.
    #[test]
    fn the_command_bodies_run_in_an_async_fn() {
        let text = std::fs::read_to_string(
            Path::new(env!("CARGO_MANIFEST_DIR")).join("src/mods/dispatch.rs"),
        )
        .expect("dispatch.rs");
        assert!(text.contains("async fn json("));
    }

    #[test]
    fn the_check_reads_past_a_cfg_test_item_that_is_not_a_mod() {
        let text = "#[cfg(test)]\nstatic GLOBAL: u8 = 0;\n\nfn setup() {\n    tokio::task::spawn_blocking(move || {});\n}\n";
        assert_eq!(outside_async("x.rs", text).len(), 1);
    }

    #[test]
    fn a_spawn_inside_a_test_module_is_not_caught() {
        let text = "fn ok() {}\n#[cfg(test)]\nmod tests {\n    fn t() {\n        tokio::spawn(async {});\n    }\n}\n";
        assert!(outside_async("x.rs", text).is_empty());
    }

    #[test]
    fn an_imported_bare_spawn_blocking_is_caught() {
        let text = "use tokio::task::spawn_blocking;\n\nfn setup() {\n    spawn_blocking(move || {});\n}\n";
        assert_eq!(outside_async("x.rs", text).len(), 1);
        let text = "use tokio::task::spawn_blocking;\n\nfn setup() {\n    tauri::async_runtime::spawn_blocking(move || {});\n}\n";
        assert!(outside_async("x.rs", text).is_empty());
    }

    #[test]
    fn the_check_catches_a_spawn_in_a_plain_fn() {
        let text =
            "fn setup() {\n    let x = 1;\n    tokio::task::spawn_blocking(move || {});\n}\n";
        let lines: Vec<&str> = text.lines().collect();
        assert_eq!(enclosing_fn(&lines, 2).as_deref(), Some("fn setup() {"));
        let text = "pub async fn cmd() {\n    tokio::task::spawn_blocking(move || {});\n}\n";
        let lines: Vec<&str> = text.lines().collect();
        assert!(enclosing_fn(&lines, 1).unwrap().contains("async fn"));
    }
}
