//! How every wgpu instance in Argentum is described, the app's and the
//! engine's.
//!
//! wgpu's default DirectX 12 shader compiler, `Dx12Compiler::Auto`, loads
//! `dxcompiler.dll` by bare name, so Windows searches `PATH` for it and can load
//! another application's copy. One shipped with Obsidian crashed RAWmakase with
//! 0xC000001D while compiling its shader. Here `dxcompiler.dll` is loaded only by
//! absolute path, from beside our executable, and FXC, the compiler built into
//! Windows, is used otherwise. Argentum ships no `dxcompiler.dll`, so that is
//! FXC: the compiler CI's DirectX 12 shader job pins with
//! `WGPU_DX12_COMPILER: fxc`. That variable still overrides the choice.

// RAWmakase 49778402: crates/rawmakase-engine/src/develop/gpu/mod.rs (MIT) -
// `backend_options` and `dx12_compiler`, without its bundled DLL and its retry
// of DirectX 12 under FXC: with no DLL shipped, there is no DXC to retry from.

use std::path::Path;

/// wgpu's settings from the environment (`WGPU_BACKEND` and the rest) with
/// [`backend_options`]. Every wgpu instance the app or the engine opens is
/// made from this; a test holds every call site to it.
pub fn instance_descriptor() -> wgpu::InstanceDescriptor {
    wgpu::InstanceDescriptor {
        backend_options: backend_options(),
        ..wgpu::InstanceDescriptor::new_without_display_handle_from_env()
    }
}

/// wgpu's backend options from the environment, with the DirectX 12 shader
/// compiler chosen by [`dx12_compiler`] unless `WGPU_DX12_COMPILER` names one.
pub fn backend_options() -> wgpu::BackendOptions {
    let mut options = wgpu::BackendOptions::from_env_or_default();
    if wgpu::Dx12Compiler::from_env().is_none() {
        let exe = std::env::current_exe().ok();
        options.dx12.shader_compiler = dx12_compiler(exe.as_deref(), Path::is_file);
    }
    options
}

/// `dxcompiler.dll` beside `exe`, by absolute path, when it exists; FXC
/// otherwise. Never a bare name, which Windows would look up on `PATH`.
fn dx12_compiler(exe: Option<&Path>, exists: impl FnOnce(&Path) -> bool) -> wgpu::Dx12Compiler {
    let beside = exe
        .and_then(Path::parent)
        .map(|dir| dir.join("dxcompiler.dll"));
    match beside {
        Some(dxc) if dxc.is_absolute() && exists(&dxc) => match dxc.to_str() {
            Some(path) => wgpu::Dx12Compiler::DynamicDxc {
                dxc_path: path.to_owned(),
            },
            None => wgpu::Dx12Compiler::Fxc,
        },
        _ => wgpu::Dx12Compiler::Fxc,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::path::PathBuf;

    fn exe() -> PathBuf {
        std::env::temp_dir().join("Argentum").join("argentum.exe")
    }

    #[test]
    fn dxc_beside_the_executable_is_loaded_by_absolute_path() {
        let compiler = dx12_compiler(Some(&exe()), |_| true);
        let wgpu::Dx12Compiler::DynamicDxc { dxc_path } = compiler else {
            panic!("expected DXC beside the executable, got {compiler:?}");
        };
        assert!(Path::new(&dxc_path).is_absolute(), "{dxc_path}");
        assert!(dxc_path.ends_with("dxcompiler.dll"), "{dxc_path}");
    }

    #[test]
    fn fxc_without_a_dll_beside_the_executable() {
        assert!(matches!(
            dx12_compiler(Some(&exe()), |_| false),
            wgpu::Dx12Compiler::Fxc
        ));
        assert!(matches!(
            dx12_compiler(None, |_| true),
            wgpu::Dx12Compiler::Fxc
        ));
    }

    #[test]
    fn a_relative_executable_path_never_searches_path() {
        assert!(matches!(
            dx12_compiler(Some(Path::new("argentum.exe")), |_| true),
            wgpu::Dx12Compiler::Fxc
        ));
    }

    #[test]
    fn never_auto() {
        // `Auto` is the PATH search this module exists to avoid.
        if wgpu::Dx12Compiler::from_env().is_none() {
            assert!(!matches!(
                backend_options().dx12.shader_compiler,
                wgpu::Dx12Compiler::Auto
            ));
        }
    }

    /// Every wgpu instance in the app and the engine is described by
    /// [`instance_descriptor`]: a descriptor built any other way, or
    /// `Instance::default()`, gets wgpu's `PATH` search back.
    #[test]
    fn every_instance_goes_through_instance_descriptor() {
        let engine = Path::new(env!("CARGO_MANIFEST_DIR"));
        let roots = [
            engine.join("src"),
            engine.join("tests"),
            engine.join("../src"),
        ];
        let forbidden = [
            "Instance::default()",
            "InstanceDescriptor::new",
            "InstanceDescriptor {",
            "BackendOptions {",
            "BackendOptions::",
            "Dx12Compiler::Auto",
        ];
        let this_file = Path::new(file!()).file_name().unwrap();
        let mut seen = 0;
        let mut offenders = Vec::new();
        let mut stack: Vec<PathBuf> = roots.into_iter().filter(|r| r.is_dir()).collect();
        while let Some(dir) = stack.pop() {
            for entry in std::fs::read_dir(&dir).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    stack.push(path);
                } else if path.extension().is_some_and(|e| e == "rs")
                    && path.file_name() != Some(this_file)
                {
                    seen += 1;
                    let text = std::fs::read_to_string(&path).unwrap();
                    for (n, line) in text.lines().enumerate() {
                        if forbidden.iter().any(|f| line.contains(f)) {
                            offenders.push(format!(
                                "{}:{}: {}",
                                path.display(),
                                n + 1,
                                line.trim()
                            ));
                        }
                    }
                }
            }
        }
        // The app's sources are there to scan: an empty walk proves nothing.
        assert!(seen > 100, "only {seen} Rust files found");
        assert!(
            offenders.is_empty(),
            "use argentum_engine::gpu_instance::instance_descriptor():\n{}",
            offenders.join("\n")
        );
    }
}
