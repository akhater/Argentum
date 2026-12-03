//! AI Denoise's model with its last crop made a `Slice`, so DirectML runs it.
//!
//! The NIND model (`nind_denoise_utnet_684.onnx`, opset 18, fixed
//! 1x3x504x504) ends in a constant `Pad` (`node_pad_1`) with pads
//! `[0, 0, -2, -2, 0, 0, -2, -2]`: a 2 px crop of each side written as a
//! negative pad. DirectML reads those amounts as unsigned, and on an Intel Arc
//! 140V the whole output came back zero (ONNX Runtime 1.22 and 1.24.4). The
//! same crop as `Slice(conv2d_9, starts [2, 2], ends [-2, -2], axes [2, 3])`
//! runs on every provider. The file on disk is not changed: ONNX Runtime's
//! model editor adds the slice while the session is built, and makes its
//! output the session's only one, so the pad feeds nothing and is dropped.

use std::path::Path;

use ort::editor::{Graph, Model, Node, ONNX_DOMAIN, Opset, Outlet};
use ort::memory::Allocator;
use ort::session::builder::SessionBuilder;
use ort::session::{Output, Session};
use ort::tensor::{Shape, SymbolicDimensions, TensorElementType};
use ort::value::{Tensor, ValueType};

// RapidRAW cc480a4e2: src-tauri/src/ai_processing.rs (`i64_initializer`,
// `denoise_crop_as_slice`, and the `edit_from_file` arm of `create_session`).
fn i64_initializer(values: &[i64]) -> ort::Result<Tensor<i64>> {
    let mut tensor = Tensor::<i64>::new(&Allocator::default(), [values.len()])?;
    tensor.extract_tensor_mut().1.copy_from_slice(values);
    Ok(tensor)
}

fn crop_as_slice() -> ort::Result<(Model, Vec<Output>)> {
    let output_type = ValueType::Tensor {
        ty: TensorElementType::Float32,
        shape: Shape::new([1, 3, -1, -1]),
        dimension_symbols: SymbolicDimensions::empty(4),
    };

    let mut graph = Graph::new()?;
    graph.add_initializer("crop_starts", i64_initializer(&[2, 2])?, false)?;
    graph.add_initializer("crop_ends", i64_initializer(&[-2, -2])?, false)?;
    graph.add_initializer("crop_axes", i64_initializer(&[2, 3])?, false)?;
    graph.add_node(Node::new(
        "Slice",
        ONNX_DOMAIN,
        "crop_slice",
        ["conv2d_9", "crop_starts", "crop_ends", "crop_axes"],
        ["denoised"],
        [],
    )?)?;
    graph.set_outputs([Outlet::new("denoised", &output_type)?])?;

    let mut model = Model::new([Opset::new(ONNX_DOMAIN, 18)?])?;
    model.add_graph(graph)?;
    Ok((
        model,
        vec![Output {
            name: "denoised".to_string(),
            output_type,
        }],
    ))
}

/// `builder`'s session for the NIND model file `model`, ending in the slice
/// (a `gpu_runtime::Commit`).
pub fn commit(builder: SessionBuilder, model: &Path) -> ort::Result<Session> {
    let (edit, outputs) = crop_as_slice()?;
    let mut session = builder.edit_from_file(model)?;
    session.apply_model(&edit)?;
    let mut session = session.into_session()?;
    session.outputs = outputs;
    Ok(session)
}

/// Run by hand: they need the NIND model and the DirectML runtime on disk.
/// `AG_NIND` is the model file, `AG_ORT_DYLIB` the DirectML build of
/// `onnxruntime.dll` (it also runs the CPU).
#[cfg(all(test, windows))]
mod measure {
    use std::time::Instant;

    use image::Rgb32FImage;
    use ndarray::Array4;

    use super::*;
    use crate::mods::ai_provider::Model as AiModel;
    use crate::mods::gpu_runtime::{self, Device};

    fn var(name: &str) -> String {
        std::env::var(name).unwrap_or_else(|_| panic!("set {name}"))
    }

    fn sessions() -> std::path::PathBuf {
        let _ = ort::init_from(var("AG_ORT_DYLIB"));
        std::path::PathBuf::from(var("AG_NIND"))
    }

    fn open(model: &Path, device: Device, commit: gpu_runtime::Commit) -> Session {
        let (session, got) = gpu_runtime::session_with(model, device, commit).expect("session");
        assert_eq!(got, device, "the session runs where it was asked to");
        session
    }

    /// A 504 px tile with gradients, an edge and noise, the same every run.
    fn tile() -> Array4<f32> {
        let mut state = 0x2545_f491_u32;
        let mut noise = move || {
            state ^= state << 13;
            state ^= state >> 17;
            state ^= state << 5;
            (state as f32 / u32::MAX as f32 - 0.5) * 0.1
        };
        Array4::from_shape_fn((1, 3, 504, 504), |(_, c, y, x)| {
            let base = 0.3
                + 0.2 * (x as f32 / 30.0).sin() * (y as f32 / 45.0).cos()
                + if x > 250 { 0.15 } else { 0.0 }
                + 0.05 * c as f32;
            (base + noise()).clamp(0.0, 1.0)
        })
    }

    fn run(session: &mut Session, input: &Array4<f32>) -> (Vec<usize>, Vec<f32>, f64) {
        let tensor = Tensor::from_array(input.clone()).unwrap();
        let started = Instant::now();
        let outputs = session.run(ort::inputs![tensor]).unwrap();
        let seconds = started.elapsed().as_secs_f64();
        let (shape, data) = outputs[0].try_extract_tensor::<f32>().unwrap();
        let shape = shape.iter().map(|&d| d as usize).collect();
        (shape, data.to_vec(), seconds)
    }

    fn describe(label: &str, shape: &[usize], out: &[f32], cpu: &[f32], seconds: f64) {
        let bad = out.iter().filter(|v| !v.is_finite()).count();
        let mean = out.iter().map(|&v| v as f64).sum::<f64>() / out.len() as f64;
        let (mut max, mut sum) = (0f32, 0f64);
        for (a, b) in out.iter().zip(cpu) {
            let d = (a - b).abs();
            max = max.max(d);
            sum += d as f64;
        }
        let identical = out.iter().zip(cpu).all(|(a, b)| a.to_bits() == b.to_bits());
        println!(
            "MEASURED: {label:<16} shape {shape:?}  mean {mean:.4}  NaN/Inf {bad}  vs CPU max {max:.2e} mean {:.2e}  bit-identical {identical}  {:.3} s",
            sum / out.len() as f64,
            seconds
        );
    }

    /// One tile through the model as stored and with the slice, on the CPU
    /// and on DirectML: DirectML is non-zero and matches the CPU only with
    /// the slice, and the slice changes nothing on the CPU.
    #[test]
    #[ignore = "needs the NIND model and the DirectML runtime on disk"]
    fn one_tile_on_directml_and_the_cpu() {
        let model = sessions();
        let input = tile();
        let mean_in = input.iter().map(|&v| v as f64).sum::<f64>() / input.len() as f64;
        println!("MEASURED: input mean {mean_in:.4}");
        let mut cpu = open(&model, Device::Cpu, gpu_runtime::as_stored);
        let (shape, reference, _) = run(&mut cpu, &input);
        let (_, _, seconds) = run(&mut cpu, &input);
        describe("CPU as stored", &shape, &reference, &reference, seconds);
        for (label, device, commit) in [
            ("CPU sliced", Device::Cpu, commit as gpu_runtime::Commit),
            ("DML as stored", Device::Gpu, gpu_runtime::as_stored),
            ("DML sliced", Device::Gpu, commit),
        ] {
            let mut session = open(&model, device, commit);
            let _ = run(&mut session, &input);
            let (shape, out, seconds) = run(&mut session, &input);
            describe(label, &shape, &out, &reference, seconds);
        }
    }

    /// AI Denoise of a whole photo on the CPU, then on DirectML, back to back
    /// (`AG_RAW`, at `AG_INTENSITY`, 0.5 by default), timed, and the two
    /// compared in ΔE2000 (the output is linear sRGB).
    #[test]
    #[ignore = "needs the NIND model, the DirectML runtime and a local RAW"]
    fn whole_photo_cpu_then_directml() {
        use argentum_engine::colour::{delta_e2000, lab};
        let model = sessions();
        let raw = var("AG_RAW");
        let intensity: f32 = std::env::var("AG_INTENSITY")
            .ok()
            .and_then(|v| v.parse().ok())
            .unwrap_or(0.5);
        let bytes = std::fs::read(&raw).expect("read the RAW");
        let settings = crate::app_settings::AppSettings::default();
        let input =
            crate::image_loader::load_base_image_from_bytes(&bytes, &raw, false, &settings, None)
                .expect("decode")
                .to_rgb32f();
        let megapixels = f64::from(input.width() * input.height()) / 1e6;

        let denoise = |device: Device| -> (Rgb32FImage, f64) {
            let session = AiModel::open(model.clone(), device, commit).expect("session");
            assert_eq!(
                session.device(),
                device,
                "the session runs where it was asked to"
            );
            let started = Instant::now();
            let out = crate::ai_processing::run_ai_denoise(&input, intensity, &session, &|_| {})
                .expect("denoise")
                .into_rgb32f();
            let seconds = started.elapsed().as_secs_f64();
            println!(
                "MEASURED: {} {seconds:.1} s for {megapixels:.1} MP",
                device.label()
            );
            (out, seconds)
        };
        let (cpu, cpu_seconds) = denoise(Device::Cpu);
        let (gpu, gpu_seconds) = denoise(Device::Gpu);

        let bad = gpu.as_raw().iter().filter(|v| !v.is_finite()).count();
        let mut de: Vec<f64> = cpu
            .pixels()
            .zip(gpu.pixels())
            .map(|(a, b)| delta_e2000(lab(a.0), lab(b.0)))
            .collect();
        de.sort_by(f64::total_cmp);
        let at = |q: f64| de[((de.len() - 1) as f64 * q) as usize];
        let mean = de.iter().sum::<f64>() / de.len() as f64;
        println!(
            "MEASURED: {}x faster; NaN/Inf {bad}; dE2000 vs CPU mean {mean:.4} p99 {:.4} p99.9 {:.4} max {:.4}",
            cpu_seconds / gpu_seconds,
            at(0.99),
            at(0.999),
            at(1.0)
        );
    }
}
