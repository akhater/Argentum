//! Where an AI model runs: on the graphics card through DirectML where
//! Windows has one, and on the CPU otherwise or as soon as the graphics card
//! fails a run.
//!
//! `gpu_runtime` decides which ONNX Runtime build loads and makes the
//! sessions (`prepare`, `session_with`); a [`Model`] holds one with what it
//! needs to make it again on the CPU. The CPU stays the fallback for every
//! failure: no DirectML runtime, a GPU that will not take the model, or a run
//! that fails on it (out of video memory, a driver reset). After a failed
//! run the model stays on the CPU until it is unloaded, rather than failing
//! on the GPU again for every tile.

use std::path::PathBuf;
use std::sync::Mutex;

use anyhow::{Result, anyhow};
use ort::session::Session;

use super::gpu_runtime::{self, Commit, Device};

/// A model's session, on the device it runs on.
pub struct Model {
    held: Mutex<(Session, Device)>,
    path: PathBuf,
    commit: Commit,
}

impl Model {
    /// The model at `path`, made with `commit`, on the graphics card when the
    /// DirectML runtime is ready (downloading it the first time, as Enlarge
    /// does) and it takes the model, otherwise on the CPU.
    pub async fn load(app: &tauri::AppHandle, path: PathBuf, commit: Commit) -> Result<Self> {
        // Before anything else touches ONNX Runtime: this may choose which build loads.
        let device = gpu_runtime::prepare(app).await;
        Self::open(path, device, commit)
    }

    /// [`load`](Self::load) on `device`, without preparing the runtime.
    pub fn open(path: PathBuf, device: Device, commit: Commit) -> Result<Self> {
        let (session, device) = gpu_runtime::session_with(&path, device, commit)?;
        Ok(Self {
            held: Mutex::new((session, device)),
            path,
            commit,
        })
    }

    /// Where the model runs now.
    pub fn device(&self) -> Device {
        self.held.lock().map_or(Device::Cpu, |held| held.1)
    }

    /// `work` on the session. When it fails on the graphics card, the model
    /// moves to the CPU and `work` runs once more there.
    pub fn run<T>(&self, mut work: impl FnMut(&mut Session) -> Result<T>) -> Result<T> {
        let mut held = self
            .held
            .lock()
            .map_err(|_| anyhow!("an earlier run of this model panicked"))?;
        match work(&mut held.0) {
            Err(error) if held.1 == Device::Gpu => {
                log::warn!("GPU run failed, using the CPU for this model from now on: {error:#}");
                *held = gpu_runtime::session_with(&self.path, Device::Cpu, self.commit)?;
                work(&mut held.0)
            }
            result => result,
        }
    }
}

/// Run by hand: `AG_NIND` is the denoise model, `AG_ORT_DYLIB` the DirectML
/// build of `onnxruntime.dll`.
#[cfg(all(test, windows))]
mod tests {
    use super::*;

    #[test]
    #[ignore = "needs the NIND model and the DirectML runtime on disk"]
    fn a_run_the_gpu_fails_is_run_again_on_the_cpu_and_the_model_stays_there() {
        let var = |name: &str| std::env::var(name).unwrap_or_else(|_| panic!("set {name}"));
        let _ = ort::init_from(var("AG_ORT_DYLIB"));
        let model = Model::open(
            var("AG_NIND").into(),
            Device::Gpu,
            crate::mods::nind_slice::commit,
        )
        .unwrap();
        assert_eq!(model.device(), Device::Gpu);
        let mut calls = 0;
        let answer = model.run(|_| {
            calls += 1;
            if calls == 1 {
                Err(anyhow!("a failure on the GPU"))
            } else {
                Ok(calls)
            }
        });
        assert_eq!(answer.unwrap(), 2, "run once more");
        assert_eq!(model.device(), Device::Cpu);
        let failed = model.run(|_| Err::<(), _>(anyhow!("a failure on the CPU")));
        assert!(failed.is_err(), "a CPU failure is not retried");
    }
}
