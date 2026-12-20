use serde::{Deserialize, Serialize};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicI32, Ordering};
use tauri::Emitter;

use crate::mods::gpu_setup_mark::Fallback;

#[derive(Clone, Debug, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct ExternalEditSession {
    pub source: String,
    pub output: String,
    pub format: String,
    pub jpeg_quality: u8,
}

#[derive(Clone, Debug)]
pub struct HeadlessExportSession {
    pub source: String,
    /// A text file listing the photos to export, one path per line, instead of `source`.
    pub files: Option<String>,
    pub output: String,
    pub format: String,
    pub quality: u8,
    pub tiff_bit_depth: u8,
    pub long_edge: Option<u32>,
    /// `--fit`: a Resize to Fit size beyond a long edge; wins over `--long-edge`.
    pub fit: Option<crate::export_processing::ResizeOptions>,
    pub edited_only: bool,
    pub keep_metadata: bool,
    pub adjustments_override: Option<String>,
    /// `--sharpen-for` and `--sharpen-amount`: off unless named.
    pub output_sharpening: crate::mods::rm_output_sharpening::OutputSharpening,
}

#[derive(Clone, Debug)]
pub enum LaunchRequest {
    None,
    OpenFile(String),
    EditSession(ExternalEditSession),
    HeadlessExport(HeadlessExportSession),
    InvalidHeadless(String),
}

static PROCESS_EXIT_CODE: AtomicI32 = AtomicI32::new(0);

pub fn set_process_exit_code(code: i32) {
    PROCESS_EXIT_CODE.store(code, Ordering::SeqCst);
}

pub fn process_exit_code() -> i32 {
    PROCESS_EXIT_CODE.load(Ordering::SeqCst)
}

pub fn resolve_exit_code(requested: Option<i32>, recorded: i32) -> i32 {
    match requested {
        Some(code) if code != 0 => code,
        _ => recorded,
    }
}

#[derive(Serialize, Default)]
#[serde(rename_all = "camelCase")]
pub struct LaunchPayload {
    pub open_with_file: Option<String>,
    pub edit_session: Option<ExternalEditSession>,
    pub gpu_fallback: Option<Fallback>,
}

pub fn parse_launch_args(args: &[String]) -> LaunchRequest {
    if args.first().map(|s| s.as_str()) == Some("export") {
        let mut iter = args.iter().skip(1).peekable();

        let mut source = String::new();
        let mut files = None;
        let mut output = String::new();
        let mut format = String::from("jpeg");
        let mut quality = 90;
        let mut tiff_bit_depth = 16;
        let mut long_edge = None;
        let mut fit = None;
        let mut edited_only = false;
        let mut keep_metadata = false;
        let mut adjustments_override = None;
        let mut sharpen_for = None;
        let mut sharpen_amount = None;

        if let Some(src) = iter.next_if(|arg| !arg.starts_with('-')) {
            source = src.clone();
        }

        while let Some(arg) = iter.next() {
            match arg.as_str() {
                "--output" => {
                    if let Some(out) = iter.next() {
                        output = out.clone();
                    }
                }
                "--format" => {
                    if let Some(fmt) = iter.next() {
                        format = fmt.clone();
                    }
                }
                "--quality" => {
                    if let Some(q) = iter.next() {
                        quality = q.parse().unwrap_or(90);
                    }
                }
                "--tiff-bit-depth" => {
                    let Some(value) = iter.next() else {
                        return LaunchRequest::InvalidHeadless(
                            "Missing value for --tiff-bit-depth; expected 8 or 16.".to_string(),
                        );
                    };
                    let Ok(value) = value.parse::<u8>() else {
                        return LaunchRequest::InvalidHeadless(format!(
                            "Invalid TIFF bit depth '{}'; expected 8 or 16.",
                            value
                        ));
                    };
                    tiff_bit_depth = match value {
                        8 | 16 => value,
                        _ => {
                            return LaunchRequest::InvalidHeadless(format!(
                                "Invalid TIFF bit depth '{}'; expected 8 or 16.",
                                value
                            ));
                        }
                    };
                }
                "--long-edge" => {
                    let Some(value) = iter.next() else {
                        return LaunchRequest::InvalidHeadless(
                            "Missing value for --long-edge; expected a size in pixels above 0."
                                .to_string(),
                        );
                    };
                    long_edge = match value.parse::<u32>() {
                        Ok(px) if px > 0 => Some(px),
                        _ => {
                            return LaunchRequest::InvalidHeadless(format!(
                                "Invalid long edge '{}'; expected a size in pixels above 0.",
                                value
                            ));
                        }
                    };
                }
                "--edited-only" => edited_only = true,
                "--files" => {
                    let Some(list) = iter.next() else {
                        return LaunchRequest::InvalidHeadless(
                            "Missing value for --files; expected a text file with one path per line."
                                .to_string(),
                        );
                    };
                    files = Some(list.clone());
                }
                "--keep-metadata" => keep_metadata = true,
                "--fit" => {
                    fit = match iter.next().map(|spec| crate::export_processing::ResizeOptions::from_fit_flag(spec)) {
                        Some(Ok(options)) => Some(options),
                        Some(Err(message)) => return LaunchRequest::InvalidHeadless(message),
                        None => {
                            return LaunchRequest::InvalidHeadless("Missing value for --fit.".into());
                        }
                    };
                }
                "--sharpen-for" => sharpen_for = iter.next().cloned(),
                "--sharpen-amount" => sharpen_amount = iter.next().cloned(),
                "--adjustments" => {
                    if let Some(adj) = iter.next() {
                        adjustments_override = Some(adj.clone());
                    }
                }
                _ => {}
            }
        }

        if files.is_some() && !source.is_empty() {
            return LaunchRequest::InvalidHeadless(
                "Give a source path or --files, not both.".to_string(),
            );
        }

        let output_sharpening = match crate::mods::rm_output_sharpening::OutputSharpening::from_flags(
            sharpen_for.as_deref(),
            sharpen_amount.as_deref(),
        ) {
            Ok(choice) => choice,
            Err(message) => return LaunchRequest::InvalidHeadless(message),
        };

        return LaunchRequest::HeadlessExport(HeadlessExportSession {
            source,
            files,
            output,
            format,
            quality,
            tiff_bit_depth,
            long_edge,
            fit,
            edited_only,
            keep_metadata,
            adjustments_override,
            output_sharpening,
        });
    }

    let mut edit: Option<String> = None;
    let mut output: Option<String> = None;
    let mut format: Option<String> = None;
    let mut quality: Option<u8> = None;
    let mut plain: Option<String> = None;

    let mut iter = args.iter();
    while let Some(arg) = iter.next() {
        match arg.as_str() {
            "--edit" => edit = iter.next().cloned(),
            "--output" => output = iter.next().cloned(),
            "--format" => format = iter.next().cloned(),
            "--quality" => quality = iter.next().and_then(|q| q.parse().ok()),
            s if !s.starts_with('-') && plain.is_none() => plain = Some(s.to_string()),
            _ => {}
        }
    }

    match (edit, output) {
        (Some(source), Some(output)) => {
            let format = format.unwrap_or_else(|| {
                std::path::Path::new(&output)
                    .extension()
                    .and_then(|e| e.to_str())
                    .map(|e| e.to_lowercase())
                    .unwrap_or_else(|| "jpg".to_string())
            });
            let format = match format.as_str() {
                "tif" => "tiff".to_string(),
                _ => format,
            };
            LaunchRequest::EditSession(ExternalEditSession {
                source,
                output,
                format,
                jpeg_quality: quality.unwrap_or(90),
            })
        }
        (Some(source), None) => LaunchRequest::OpenFile(source),
        _ => match plain {
            Some(path) => LaunchRequest::OpenFile(path),
            None => LaunchRequest::None,
        },
    }
}

// RapidRAW e6289a0c: src-tauri/src/launch_request.rs, adapted. A photo given by a relative path opens
// from the folder the command was typed in: for a first launch the process's own, for a second launch
// the one the single-instance plugin forwards. Ours also resolves an external edit's output, which a
// running instance would otherwise write next to its own working folder. Headless export runs in the
// caller's process, so its relative paths already resolve.
pub fn resolve_gui_launch_paths(request: LaunchRequest, cwd: &Path) -> LaunchRequest {
    let resolve = |path: String| {
        if path.is_empty() || Path::new(&path).is_absolute() || !cwd.is_absolute() {
            return path;
        }
        let joined = cwd.join(&path);
        std::path::absolute(&joined)
            .unwrap_or(joined)
            .to_string_lossy()
            .into_owned()
    };
    match request {
        LaunchRequest::OpenFile(path) => LaunchRequest::OpenFile(resolve(path)),
        LaunchRequest::EditSession(mut session) => {
            session.source = resolve(session.source);
            session.output = resolve(session.output);
            LaunchRequest::EditSession(session)
        }
        other => other,
    }
}

fn handle_file_open(app_handle: &tauri::AppHandle, path: PathBuf) {
    if let Some(path_str) = path.to_str()
        && let Err(e) = app_handle.emit("open-with-file", path_str)
    {
        log::error!("Failed to emit open-with-file event: {}", e);
    }
}

pub fn emit_launch_request(app_handle: &tauri::AppHandle, request: LaunchRequest) {
    match request {
        LaunchRequest::EditSession(session) => {
            if let Err(e) = app_handle.emit("external-edit-session", &session) {
                log::error!("Failed to emit external-edit-session event: {}", e);
            }
        }
        LaunchRequest::OpenFile(path) => {
            handle_file_open(app_handle, PathBuf::from(path));
        }
        LaunchRequest::HeadlessExport(_) => {
            cli_eprintln!(
                "Error: Headless export cannot be attached to an already running GUI instance."
            );
        }
        LaunchRequest::InvalidHeadless(error) => {
            log::error!("Invalid headless export request: {}", error);
        }
        LaunchRequest::None => {}
    }
}

#[cfg(test)]
mod tests {
    use super::{LaunchRequest, parse_launch_args, resolve_gui_launch_paths};
    use std::path::{Path, PathBuf};
    fn parse(args: &[&str]) -> LaunchRequest {
        parse_launch_args(
            &args
                .iter()
                .map(|arg| (*arg).to_string())
                .collect::<Vec<_>>(),
        )
    }

    #[test]
    fn headless_output_sharpening_is_off_unless_named() {
        let LaunchRequest::HeadlessExport(plain) = parse(&["export", "photo.cr3"]) else {
            panic!("expected a headless export request");
        };
        assert!(!plain.output_sharpening.enabled);
        let LaunchRequest::HeadlessExport(named) = parse(&[
            "export",
            "photo.cr3",
            "--sharpen-for",
            "screen",
            "--sharpen-amount",
            "high",
        ]) else {
            panic!("expected a headless export request");
        };
        assert!(named.output_sharpening.enabled);
        assert!(matches!(
            parse(&["export", "photo.cr3", "--sharpen-for", "paper"]),
            LaunchRequest::InvalidHeadless(_)
        ));
    }

    #[test]
    fn headless_fit_is_off_unless_named_and_refuses_a_bad_one() {
        let LaunchRequest::HeadlessExport(plain) = parse(&["export", "photo.cr3"]) else {
            panic!("expected a headless export request");
        };
        assert!(plain.fit.is_none());
        let LaunchRequest::HeadlessExport(named) =
            parse(&["export", "photo.cr3", "--fit", "print:15x10"])
        else {
            panic!("expected a headless export request");
        };
        assert!(named.fit.is_some());
        for bad in [&["export", "p.cr3", "--fit"][..], &["export", "p.cr3", "--fit", "x"][..]] {
            assert!(matches!(parse(bad), LaunchRequest::InvalidHeadless(_)));
        }
    }

    #[test]
    fn headless_tiff_depth_defaults_to_sixteen_bits() {
        let LaunchRequest::HeadlessExport(session) = parse(&["export", "photo.cr3"]) else {
            panic!("expected a headless export request");
        };
        assert_eq!(session.tiff_bit_depth, 16);
    }

    #[test]
    fn headless_tiff_depth_accepts_only_eight_or_sixteen_bits() {
        for value in ["8", "16"] {
            let LaunchRequest::HeadlessExport(session) =
                parse(&["export", "photo.cr3", "--tiff-bit-depth", value])
            else {
                panic!("expected a headless export request");
            };
            assert_eq!(session.tiff_bit_depth, value.parse::<u8>().unwrap());
        }
    }

    #[test]
    fn headless_tiff_depth_rejects_invalid_or_missing_values() {
        for args in [
            &["export", "photo.cr3", "--tiff-bit-depth"][..],
            &["export", "photo.cr3", "--tiff-bit-depth", "twelve"][..],
            &["export", "photo.cr3", "--tiff-bit-depth", "12"][..],
        ] {
            assert!(matches!(parse(args), LaunchRequest::InvalidHeadless(_)));
        }
    }

    #[test]
    fn headless_defaults_to_full_size_and_every_image() {
        let LaunchRequest::HeadlessExport(session) = parse(&["export", "photos"]) else {
            panic!("expected a headless export request");
        };
        assert_eq!(session.long_edge, None);
        assert!(!session.edited_only);
    }

    #[test]
    fn headless_reads_long_edge_and_edited_only() {
        let LaunchRequest::HeadlessExport(session) =
            parse(&["export", "photos", "--long-edge", "2048", "--edited-only"])
        else {
            panic!("expected a headless export request");
        };
        assert_eq!(session.long_edge, Some(2048));
        assert!(session.edited_only);
    }

    #[test]
    fn headless_long_edge_rejects_invalid_or_missing_values() {
        for args in [
            &["export", "photos", "--long-edge"][..],
            &["export", "photos", "--long-edge", "0"][..],
            &["export", "photos", "--long-edge", "big"][..],
            &["export", "photos", "--long-edge", "-5"][..],
        ] {
            assert!(matches!(parse(args), LaunchRequest::InvalidHeadless(_)));
        }
    }

    #[test]
    fn headless_reads_a_file_list_in_place_of_a_source() {
        let LaunchRequest::HeadlessExport(session) =
            parse(&["export", "--files", "list.txt", "--output", "out"])
        else {
            panic!("expected a headless export request");
        };
        assert_eq!(session.files.as_deref(), Some("list.txt"));
        assert_eq!(session.source, "");
        assert_eq!(session.output, "out");
    }

    #[test]
    fn headless_file_list_rejects_a_missing_value_or_a_source_as_well() {
        for args in [
            &["export", "--files"][..],
            &["export", "photos", "--files", "list.txt"][..],
        ] {
            assert!(matches!(parse(args), LaunchRequest::InvalidHeadless(_)));
        }
    }

    fn resolved(args: &[&str], cwd: &Path) -> LaunchRequest {
        resolve_gui_launch_paths(parse(args), cwd)
    }

    #[test]
    fn a_relative_photo_opens_from_the_callers_folder() {
        let cwd = std::env::temp_dir().join("argentum-launch");
        let LaunchRequest::OpenFile(path) = resolved(&["photos/IMG_2.CR3"], &cwd) else {
            panic!("expected an open request");
        };
        assert_eq!(PathBuf::from(path), cwd.join("photos").join("IMG_2.CR3"));
    }

    #[test]
    fn dot_segments_are_dropped_and_an_absolute_photo_is_kept() {
        let cwd = std::env::temp_dir().join("argentum-launch");
        let LaunchRequest::OpenFile(path) = resolved(&["./IMG_2.CR3"], &cwd) else {
            panic!("expected an open request");
        };
        assert_eq!(PathBuf::from(path), cwd.join("IMG_2.CR3"));

        let absolute = std::env::temp_dir().join("elsewhere").join("IMG_10.CR3");
        let absolute = absolute.to_string_lossy().into_owned();
        let LaunchRequest::OpenFile(path) = resolved(&[&absolute], &cwd) else {
            panic!("expected an open request");
        };
        assert_eq!(path, absolute);
    }

    #[test]
    fn an_external_edit_resolves_its_source_and_output() {
        let cwd = std::env::temp_dir().join("argentum-launch");
        let LaunchRequest::EditSession(session) =
            resolved(&["--edit", "in.cr3", "--output", "out/in.jpg"], &cwd)
        else {
            panic!("expected an edit session");
        };
        assert_eq!(PathBuf::from(session.source), cwd.join("in.cr3"));
        assert_eq!(
            PathBuf::from(session.output),
            cwd.join("out").join("in.jpg")
        );
        assert_eq!(session.format, "jpg");
    }

    #[test]
    fn without_a_known_folder_or_for_a_headless_export_nothing_changes() {
        let LaunchRequest::OpenFile(path) = resolved(&["IMG_2.CR3"], Path::new("")) else {
            panic!("expected an open request");
        };
        assert_eq!(path, "IMG_2.CR3");

        let cwd = std::env::temp_dir();
        let LaunchRequest::HeadlessExport(session) =
            resolved(&["export", "photo.cr3", "--output", "out"], &cwd)
        else {
            panic!("expected a headless export");
        };
        assert_eq!(
            (session.source.as_str(), session.output.as_str()),
            ("photo.cr3", "out")
        );
    }
}
