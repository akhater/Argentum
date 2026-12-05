//! RAWmakase's own tests of Shadows and Highlights, run on this copy.
//!
//! RAWmakase v0.12.0 (0170c9c9, MIT; the same as at v0.11.0, 9f6a5033): the Shadows
//! and Highlights tests of
//! `crates/rawmakase-engine/src/develop/local_tone.rs` (on `LocalToneMap`) and of
//! `tests/color/scene_probes.rs` (on their whole scene tone stage), with their scenes,
//! thresholds and Camera Raw 18.7 references as written there. The references of
//! `clipped_highlights_do_not_solarize` are their `tests/corpus/camera-raw/
//! highlight-spots.json`, copied as it is (`highlight_spots.json`, by
//! `scripts/rawmakase-tone-rule.mjs`).
//!
//! What changed in the copy: each test reads [`LocalTone`] where theirs reads
//! `LocalToneMap` (`log_gain` is their `gain_with`, a mask's and the sliders' one
//! operator, so their checks that the two agree have nothing left to compare). Their
//! scene-probe tests write a DNG, develop it and render their stage; here the scene's
//! luminance goes straight to the operator, reduced to the map as the app reduces a
//! picture ([`LocalTone::reduce`]). Their stage's white curve is the identity on these
//! probes (the sensor's white at 1, the default black off where they turn it off), so
//! the gain is what their render measured. Two of their tests measure Shadows with
//! their default black on, a stage Argentum has no counterpart for: each says how it
//! is held instead.

use super::*;

/// A map of the photo at its own size: rendered false, no Exposure.
fn tone(lum: &[f32], w: usize, h: usize) -> LocalTone {
    LocalTone::new(lum, w, h, false, 0., Fit::LATEST)
}

/// Their box reduction of a full-resolution scene onto a `mw` × `mh` map, `scale`
/// pixels to a cell.
fn boxed(mw: usize, mh: usize, scale: usize, full: impl Fn(usize, usize) -> f32) -> Vec<f32> {
    let mut map = vec![0f32; mw * mh];
    for my in 0..mh {
        for mx in 0..mw {
            let mut sum = 0f32;
            for dy in 0..scale {
                for dx in 0..scale {
                    sum += full(mx * scale + dx, my * scale + dy);
                }
            }
            map[my * mw + mx] = sum / (scale * scale) as f32;
        }
    }
    map
}

/// The base level at `x`, `y` of a `size` picture for a pixel of luminance `lum`.
fn base(t: &LocalTone, x: f32, y: f32, size: [usize; 2], lum: f32) -> f32 {
    t.base_level(x, y, size, level(lum))
}

// ---- local_tone.rs ----

#[test]
fn highlights_do_not_solarize_a_bright_spot_in_a_dark_scene() {
    let w = 240;
    let lum: Vec<f32> = (0..w * w)
        .map(|i| {
            let r = (i % w) as f32 - 120.;
            let y = (i / w) as f32 - 120.;
            let radius = r.hypot(y);
            (-7. + 7. * ((45. - radius) / 25.).clamp(0., 1.)).exp2()
        })
        .collect();
    let m = tone(&lum, w, w);
    let out = |x: usize| {
        let y = lum[120 * w + x];
        y * m.log_gain(x as f32, 120., [w, w], y, 0., -1.).exp2()
    };
    let centre = out(120);
    let rim = (121..165).map(out).fold(0., f32::max);
    // Camera Raw also has a modest edge lift on a clipped plateau: on this probe the
    // rim/centre ratio is 1.30. The broken fit produces 2.20.
    assert!(rim <= centre * 1.35, "centre {centre}, rim {rim}");
}

#[test]
fn negative_highlights_pull_a_bright_block_in_a_dark_frame() {
    let w = 256;
    let block = |stripes: bool| -> Vec<f32> {
        (0..w * w)
            .map(|i| {
                let (x, y) = (i % w, i / w);
                let inside = (88..168).contains(&x) && (88..168).contains(&y);
                if inside && (!stripes || y / 2 % 2 == 0) {
                    1.
                } else {
                    (-10_f32).exp2()
                }
            })
            .collect()
    };
    let pull =
        |stripes: bool| tone(&block(stripes), w, w).log_gain(128., 128., [w, w], 1., 0., -1.);
    let (flat, striped) = (pull(false), pull(true));
    assert!(flat < -1.5, "flat {flat}");
    assert!(
        (striped - flat).abs() < 2.,
        "flat {flat}, striped {striped}"
    );
}

#[test]
fn highlights_tail_pulls_the_edge_of_a_large_block_like_its_inside() {
    let w = 256;
    let lum: Vec<f32> = (0..w * w)
        .map(|i| {
            let inside = (88..168).contains(&(i % w)) && (88..168).contains(&(i / w));
            if inside { 1. } else { (-10_f32).exp2() }
        })
        .collect();
    let m = tone(&lum, w, w);
    let at = |x: f32| m.log_gain(x, 128., [w, w], 1., 0., -1.);
    let inside = at(128.);
    for x in [88., 89., 90.] {
        assert!(at(x) < inside + 1., "x {x}: {}, inside {inside}", at(x));
    }
}

/// A 240 × 160 map of log2 luminance -2.5 with ±0.3 stops of pixel noise, `dark`
/// rectangles (x, y, width, height) 4 stops darker, as scene luminance.
fn scene(dark: &[[usize; 4]]) -> Vec<f32> {
    let (w, h) = (240, 160);
    (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let noise = ((i as u32).wrapping_mul(2_654_435_761) >> 16) as f32 / 65536. - 0.5;
            let inside = dark
                .iter()
                .any(|[dx, dy, dw, dh]| (*dx..dx + dw).contains(&x) && (*dy..dy + dh).contains(&y));
            (-2.5 + 0.6 * noise - if inside { 4. } else { 0. }).exp2()
        })
        .collect()
}

#[test]
fn positive_shadows_lifts_dark_areas_by_the_photo_rule() {
    let lum = scene(&[[20, 30, 100, 100], [190, 75, 8, 8]]);
    let m = tone(&lum, 240, 160);
    let at =
        |x: usize, y: usize| m.log_gain(x as f32, y as f32, [240, 160], lum[y * 240 + x], 1., 0.);
    let (large, small) = (at(70, 80), at(194, 79));
    assert!(large > 0.5 && small > 0.2, "large {large}, small {small}");
    // The surround is hardly changed.
    assert!(at(200, 20).abs() < 0.3, "{}", at(200, 20));
}

#[test]
fn negative_shadows_darkens_and_positive_highlights_lifts_by_the_rule() {
    let lum = scene(&[[20, 30, 100, 100]]);
    let m = tone(&lum, 240, 160);
    let (down, up) = (
        &m.units()[RuleCurve::ShadowsDown as usize],
        &m.units()[RuleCurve::HighlightsUp as usize],
    );
    assert!(down.table.iter().all(|g| *g <= 0.) && down.table.iter().any(|g| *g < -0.2));
    assert!(up.table.iter().all(|g| *g >= 0.) && up.table.iter().any(|g| *g > 0.2));
    // The slider scales the gain.
    for (x, y) in [(70, 80), (200, 20)] {
        let l = lum[y * 240 + x];
        let full = m.log_gain(x as f32, y as f32, [240, 160], l, -1., 0.);
        let half = m.log_gain(x as f32, y as f32, [240, 160], l, -0.5, 0.);
        assert!(
            (half - 0.5 * full).abs() < 1e-5,
            "{half} against half of {full}"
        );
    }
}

#[test]
fn shadows_and_highlights_together_blend_each_curve_toward_its_extreme() {
    let lum = scene(&[[20, 30, 100, 100], [190, 75, 8, 8]]);
    let m = tone(&lum, 240, 160);
    let pair = m.pair();
    for (s, h) in [(0.8f32, -0.6f32), (-0.5, 1.), (1., 1.), (-0.3, -0.9)] {
        let ([[fs, _], [fh, _]], shift) = pair.at(s, h).unwrap();
        assert!((0. ..=1.).contains(&fs) && (0. ..=1.).contains(&fh));
        assert!(shift.is_finite() && shift.abs() <= 1.5);
        // Equal half sliders scale the uniform shift linearly; vanishing either slider
        // makes the shift vanish smoothly.
        let (_, full_shift) = pair.at(s.signum(), h.signum()).unwrap();
        let (_, half_shift) = pair.at(0.5 * s.signum(), 0.5 * h.signum()).unwrap();
        assert!((half_shift - 0.5 * full_shift).abs() < 1e-5);
        let (_, tiny_shift) = pair.at(1e-4 * s.signum(), h.signum()).unwrap();
        assert!(tiny_shift.abs() < 1e-3);
        assert!(pair.at(s, 0.).is_none() && pair.at(0., h).is_none());
        // One slider alone renders as its unit curve scaled.
        let (x, y) = (70usize, 80usize);
        let l = lum[y * 240 + x];
        let alone = m.log_gain(x as f32, y as f32, [240, 160], l, s, 0.);
        let unit = m.log_gain(x as f32, y as f32, [240, 160], l, s.signum(), 0.);
        assert!((alone - unit * s.abs()).abs() < 1e-5);
    }
}

#[test]
fn highlights_do_not_halo_dark_background_outside_bright_edge_when_upsampling() {
    let (mw, mh) = (64usize, 64usize);
    let scale = 12usize;
    let size = [mw * scale, mh * scale];
    let full_lum = |x: usize, y: usize| -> f32 {
        if (280..480).contains(&x) && (280..480).contains(&y) {
            1.
        } else {
            let d = (x as f32 - 380.).hypot(y as f32 - 380.);
            if d > 220. {
                (-6f32).exp2()
            } else {
                (-3.6f32).exp2()
            }
        }
    };
    let m = tone(&boxed(mw, mh, scale, full_lum), mw, mh);
    let bg = (-3.6f32).exp2();
    let near_map_center = m.log_gain(22. * scale as f32 + 5.5, 380., size, bg, 0., -1.);
    let mut worst_drop = 0f32;
    for x in 256..280 {
        let ev = m.log_gain(x as f32, 380., size, bg, 0., -1.);
        worst_drop = worst_drop.min(ev - near_map_center);
    }
    assert!(
        worst_drop > -0.1,
        "dark halo outside bright edge: worst_drop={worst_drop:+.3} EV (near_map_center={near_map_center:+.3} EV)"
    );
}

#[test]
fn highlights_do_not_solarize_soft_bokeh_edge_when_upsampling() {
    let (mw, mh) = (64usize, 32usize);
    let scale = 16usize;
    let size = [mw * scale, mh * scale];
    let full_lum = |x: usize, y: usize| -> f32 {
        let t = if y < 64 {
            0.
        } else {
            ((x as f32 - 480.) / 28.).clamp(0., 1.)
        };
        let s = t * t * (3. - 2. * t);
        let ev = if x >= 800 { -6. } else { -3.5 * s };
        ev.exp2()
    };
    let m = tone(&boxed(mw, mh, scale, full_lum), mw, mh);
    for (label, (sh, hl), tol) in [
        ("highlights-100", (0., -1.), 1e-4),
        ("shadows+100", (1., 0.), 0.01),
    ] {
        let y = 256usize;
        let out = |x: usize| {
            let l = full_lum(x, y);
            l.log2() + m.log_gain(x as f32, y as f32, size, l, sh, hl)
        };
        let mut prev = out(480);
        for x in 481..=508 {
            let cur = out(x);
            assert!(
                cur <= prev + tol,
                "{label}: solarization reversal at x={x}: {prev:+.4} -> {cur:+.4} EV (delta {:+.4} EV)",
                cur - prev
            );
            prev = cur;
        }
    }
}

#[test]
fn upsampling_bokeh_and_edge_matrix_stays_monotone_and_bounded() {
    let (mw, mh) = (48usize, 24usize);
    for scale in [12usize, 18usize] {
        let size = [mw * scale, mh * scale];
        for (width_cells, contrast_ev, phase) in [
            (0.4f32, 3.5f32, 0.0f32),
            (0.8, 3.5, 0.33),
            (1.5, 4.0, 0.67),
            (2.5, 5.0, 0.25),
            (1.2, 2.5, 0.5),
        ] {
            let x0 = (22. + phase) * scale as f32;
            let rw = (width_cells * scale as f32).max(2.);
            let full_lum = |x: usize, _y: usize| -> f32 {
                if x >= 36 * scale {
                    (-6f32).exp2()
                } else {
                    let t = ((x as f32 - x0) / rw).clamp(0., 1.);
                    let s = t * t * (3. - 2. * t);
                    (-contrast_ev * s).exp2()
                }
            };
            let m = tone(&boxed(mw, mh, scale, full_lum), mw, mh);
            let y = (mh / 2) * scale;
            // Numerical slope bound `∂base/∂l <= 1.15` across the transition cell.
            let eps = 0.02f32;
            for fx_off in [0.0f32, 0.25, 0.5, 0.75, 1.0] {
                let px = x0 + fx_off * rw;
                for step in 0..=20 {
                    let l = -contrast_ev * (step as f32 / 20.);
                    let b_hi = base(&m, px, y as f32, size, (l + eps).exp2());
                    let b_lo = base(&m, px, y as f32, size, (l - eps).exp2());
                    let slope = (b_hi - b_lo) / (2. * eps);
                    assert!(
                        slope <= 1.15,
                        "scale={scale} w={width_cells} c={contrast_ev} p={phase}: ∂base/∂l={slope:.3} > 1.15 at px={px:.1} l={l:.2}"
                    );
                }
            }
            let start = x0.floor() as usize;
            let end = (x0 + rw).ceil() as usize;
            let mut prev_base = base(&m, start as f32, y as f32, size, full_lum(start, y));
            for x in (start + 1)..=end {
                let cur_base = base(&m, x as f32, y as f32, size, full_lum(x, y));
                assert!(
                    cur_base <= prev_base + 0.02,
                    "base reversal scale={scale} w={width_cells} c={contrast_ev} p={phase} x={x}: {prev_base:+.4} -> {cur_base:+.4}"
                );
                prev_base = cur_base;
            }
            for (label, (sh, hl), tol) in [
                ("H-100", (0., -1.), 0.04),
                ("H-50", (0., -0.5), 0.04),
                ("S+100", (1., 0.), 0.04),
                ("S-100", (-1., 0.), 0.025),
            ] {
                let out = |x: usize| {
                    let l = full_lum(x, y);
                    l.log2() + m.log_gain(x as f32, y as f32, size, l, sh, hl)
                };
                let mut prev = out(start);
                for x in (start + 1)..=end {
                    let cur = out(x);
                    assert!(
                        cur <= prev + tol,
                        "{label} scale={scale} w={width_cells} c={contrast_ev} p={phase} x={x}: {prev:+.4} -> {cur:+.4} EV (delta {:+.4})",
                        cur - prev
                    );
                    prev = cur;
                }
            }
        }
    }
}

#[test]
fn upsampling_sharp_silhouettes_and_thin_features_have_no_halos() {
    let (mw, mh) = (48usize, 48usize);
    for scale in [12usize, 18usize] {
        let size = [mw * scale, mh * scale];
        let bg = (-3.6f32).exp2();
        for shift in [0usize, scale / 4, scale / 2, (3 * scale) / 4, scale - 1] {
            let x0 = 20 * scale + shift;
            let x1 = x0 + 10 * scale;
            let full_lum = |x: usize, y: usize| -> f32 {
                if x < 6 * scale || x >= 42 * scale || y < 6 * scale || y >= 42 * scale {
                    (-6f32).exp2()
                } else if (x0..x1).contains(&x) && (14 * scale..34 * scale).contains(&y) {
                    1.0
                } else {
                    bg
                }
            };
            let m = tone(&boxed(mw, mh, scale, full_lum), mw, mh);
            let y = 24 * scale;
            let ref_dark = m.log_gain((x0 - 2 * scale) as f32, y as f32, size, bg, 0., -1.);
            for dx in 1..=(2 * scale) {
                let drop = m.log_gain((x0 - dx) as f32, y as f32, size, bg, 0., -1.) - ref_dark;
                assert!(
                    drop > -0.10,
                    "scale={scale} shift={shift} -{dx}px: dark halo {drop:+.3} EV"
                );
            }
        }
        // Curved circular silhouette (bird head) checked along 0°, 30°, 45°, 60°, 90°.
        let cx = 24.3 * scale as f32;
        let cy = 24.7 * scale as f32;
        let r = 6.2 * scale as f32;
        let full_circle = |x: usize, y: usize| -> f32 {
            let d = (x as f32 - cx).hypot(y as f32 - cy);
            if d <= r {
                1.0
            } else if d > 18. * scale as f32 {
                (-6f32).exp2()
            } else {
                bg
            }
        };
        let m = tone(&boxed(mw, mh, scale, full_circle), mw, mh);
        for deg in [0f32, 30., 45., 60., 90.] {
            let rad = deg.to_radians();
            let (ux, uy) = (rad.cos(), rad.sin());
            let ref_r = r + 3. * scale as f32;
            let ref_dark = m.log_gain(cx + ref_r * ux, cy + ref_r * uy, size, bg, 0., -1.);
            for dr in 1..=(2 * scale) {
                let rr = r + dr as f32;
                let drop = m.log_gain(cx + rr * ux, cy + rr * uy, size, bg, 0., -1.) - ref_dark;
                assert!(
                    drop > -0.10,
                    "circle scale={scale} deg={deg} +{dr}px: dark halo {drop:+.3} EV"
                );
            }
        }
    }
    // Thin dark twig (3 px wide) on bright sky at 16x upsampling: no ringing halo.
    let scale = 16usize;
    let size = [mw * scale, mh * scale];
    let sky = 1.0f32;
    let twig = (-3.8f32).exp2();
    let dark_scene = |x: usize, _y: usize| -> f32 {
        if x >= 36 * scale {
            (-6f32).exp2()
        } else if (20 * scale + 5..20 * scale + 8).contains(&x) {
            twig
        } else {
            sky
        }
    };
    let m = tone(&boxed(mw, mh, scale, dark_scene), mw, mh);
    let y = 24 * scale;
    let out = |x: usize, l: f32| l.log2() + m.log_gain(x as f32, y as f32, size, l, 0., -1.);
    let sky_far = out(16 * scale, sky);
    let twig_out = out(20 * scale + 6, twig);
    assert!(
        twig_out < sky_far - 1.0,
        "thin dark twig should stay clearly darker than sky: twig={twig_out:+.2}, sky={sky_far:+.2}"
    );
    for x in [
        20 * scale + 3,
        20 * scale + 4,
        20 * scale + 8,
        20 * scale + 9,
    ] {
        let sky_near = out(x, sky);
        assert!(
            (sky_near - sky_far).abs() < 0.12,
            "sky ringing beside thin dark twig at x={x}: {sky_near:+.3} vs {sky_far:+.3}"
        );
    }
    // Small bright lamp (2x2 map cells at 0 EV) in a dark night scene (-8 EV): the base
    // stays close to the Laplacian level instead of being pulled up toward 0 EV.
    let mut night = vec![(-8f32).exp2(); mw * mh];
    for dy in 0..2 {
        for dx in 0..2 {
            night[(24 + dy) * mw + (24 + dx)] = 1.0;
        }
    }
    let m_night = tone(&night, mw, mh);
    let lamp_lap = m_night.map.laplacian[24 * mw + 24];
    let lamp_base = base(&m_night, 24., 24., [mw, mh], 1.0);
    assert!(
        (lamp_base - lamp_lap).abs() < 0.25,
        "small bright lamp in dark scene pulled away from laplacian: base={lamp_base:+.3} vs lap={lamp_lap:+.3}"
    );
}

#[test]
fn guided_upsampling_preserves_flat_centers_and_stays_continuous() {
    let (w, h) = (32usize, 32usize);
    let lum: Vec<f32> = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            if (10..22).contains(&x) && (10..22).contains(&y) {
                1.
            } else {
                (-4. - 0.05 * x as f32).exp2()
            }
        })
        .collect();
    let m = tone(&lum, w, h);
    let flat = tone(&[0.5; 64], 8, 8);
    for y in 0..8 {
        for x in 0..8 {
            let got = base(&flat, x as f32, y as f32, [8, 8], 0.5);
            let want = flat.map.laplacian[y * 8 + x];
            assert!((got - want).abs() < 1e-6, "flat ({x},{y}): {got} vs {want}");
        }
    }
    for y in 0..h {
        for x in 0..w {
            let idx = y * w + x;
            let got = base(&m, x as f32, y as f32, [w, h], lum[idx]);
            let want = m.map.laplacian[idx];
            let tol = if (12..20).contains(&x) && (12..20).contains(&y) {
                0.05
            } else {
                0.15
            };
            assert!(
                (got - want).abs() < tol,
                "({x},{y}): got {got} against {want} (tol {tol})"
            );
        }
    }
    let mut prev = base(&m, 9.5, 16., [w, h], (-6f32).exp2());
    for step in 1..=6000 {
        let l = -6. + step as f32 * 0.001;
        let cur = base(&m, 9.5, 16., [w, h], l.exp2());
        assert!(
            (cur - prev).abs() < 0.02,
            "discontinuity at l={l:.3}: {prev} -> {cur}"
        );
        prev = cur;
    }
}

#[test]
fn guided_upsampling_is_spatially_smooth_across_full_cells_and_edges() {
    let (w, h) = (12usize, 5usize);
    let cases: &[(&str, [f32; 12], f32)] = &[
        (
            "straddling-stripe",
            [0., 0., 0., 0., -3.6, -0.8, -0.8, 0., 0., 0., 0., 0.],
            -3.6,
        ),
        (
            "border-stripe",
            [-3.6, -0.8, -0.8, 0., 0., 0., 0., 0., 0., 0., 0., 0.],
            -3.6,
        ),
        (
            "two-stop-step",
            [0., 0., 0., -2., -2., 0., 0., 0., 0., 0., 0., 0.],
            -2.0,
        ),
        (
            "six-stop-step",
            [0., 0., 0., -6., -6., 0., 0., 0., 0., 0., 0., 0.],
            -6.0,
        ),
    ];
    for &(name, row, l_ev) in cases {
        let lum: Vec<f32> = (0..h)
            .flat_map(|_| row.iter().map(|&ev| ev.exp2()))
            .collect();
        let m = tone(&lum, w, h);
        let lum_px = l_ev.exp2();
        let mut prev = base(&m, 0.0, 2.0, [w, h], lum_px);
        for step in 1..=(w - 1) * 12 {
            let fx = step as f32 / 12.0;
            let cur = base(&m, fx, 2.0, [w, h], lum_px);
            assert!(
                (cur - prev).abs() < 0.15,
                "{name}: sharp per-pixel step at fx={fx:.3} (l={l_ev}): {prev:.4} -> {cur:.4}"
            );
            prev = cur;
        }
    }
}

#[test]
fn guided_upsampling_stays_continuous_through_range_underflow() {
    let (w, h) = (8usize, 8usize);
    let m = tone(&vec![1.0f32; w * h], w, h);
    let mut prev = base(&m, 3.3, 3.4, [w, h], 1.0);
    assert!(prev.abs() < 1e-5, "at l=0: got {prev}");
    for step in 1..=14000 {
        let l = -(step as f32) * 0.001;
        let cur = base(&m, 3.3, 3.4, [w, h], l.exp2());
        assert!(cur.is_finite(), "non-finite base at l={l:.3}");
        assert!(
            cur <= prev + 1e-6 && cur >= l - 1e-5 && cur <= 1e-5,
            "out of monotone bounds at l={l:.3}: {prev} -> {cur}"
        );
        assert!(
            (cur - prev).abs() < 0.005,
            "discontinuity at l={l:.3}: {prev} -> {cur}"
        );
        prev = cur;
    }
    assert!(
        (prev - (-14.0)).abs() < 1e-4,
        "at l=-14: expected -14, got {prev}"
    );
}

// ---- tests/color/scene_probes.rs ----

/// A full-resolution scene's luminance, reduced to its map, and the operator's log2
/// gain at each of its pixels.
struct Probe {
    w: usize,
    h: usize,
    lum: Vec<f32>,
    tone: LocalTone,
}

impl Probe {
    fn new(w: usize, h: usize, lum: Vec<f32>) -> Self {
        let (map, mw, mh) = LocalTone::reduce(w, h, |x, y| lum[y * w + x]);
        let tone = tone(&map, mw, mh);
        Probe { w, h, lum, tone }
    }

    /// The scene's log2 luminance at `x`, `y` after Shadows `s` and Highlights `h`.
    fn out_ev(&self, x: usize, y: usize, s: f32, h: f32) -> f32 {
        let l = self.lum[y * self.w + x];
        l.max(1e-8).log2()
            + self
                .tone
                .log_gain(x as f32, y as f32, [self.w, self.h], l, s, h)
    }

    /// The median log2 gain of Shadows +100 over the pixels their test measures.
    fn median_shadow_lift(&self, region: impl Iterator<Item = (usize, usize)>) -> f64 {
        let mut gains: Vec<f64> = region
            .filter_map(|(x, y)| {
                let l = self.lum[y * self.w + x];
                (f64::from(l) > 2_f64.powi(-11) && f64::from(l) < 0.15).then(|| {
                    f64::from(
                        self.tone
                            .log_gain(x as f32, y as f32, [self.w, self.h], l, 1., 0.),
                    )
                })
            })
            .collect();
        assert!(!gains.is_empty());
        gains.sort_by(f64::total_cmp);
        gains[gains.len() / 2]
    }
}

fn shadow_gap_scene(size: u32) -> Vec<f32> {
    (0..size * size)
        .map(|i| {
            let x = (i % size) as f64;
            let y = (i / size) as f64;
            let mut level = -6.3
                + 0.7
                    * (x / 640. * std::f64::consts::TAU).sin()
                    * (y / 640. * std::f64::consts::TAU).sin();
            for (cx, cy) in [
                (100., 220.),
                (200., 250.),
                (160., 400.),
                (400., 150.),
                (470., 350.),
                (550., 200.),
            ] {
                let spot = 0.7 - 8. * ((x - cx).hypot(y - cy) - 4.).max(0.) / 6.;
                level = level.max(spot);
            }
            level.exp2() as f32
        })
        .collect()
}

fn inner_640() -> impl Iterator<Item = (usize, usize)> {
    (100..540).flat_map(|y| (100..540).map(move |x| (x, y)))
}

#[test]
fn shadows_lift_dark_scene_without_default_black() {
    let probe = Probe::new(640, 640, shadow_gap_scene(640));
    let median = probe.median_shadow_lift(inner_640());
    // Camera Raw 18.7 (2743), Process Version 15.4, linear embedded profile,
    // DefaultBlackRender None, all Basic settings zero except Shadows +100.
    let camera_raw = GAP_LIFT_NO_DEFAULT_BLACK;
    // Known gap of the global rule on this sparse-gap scene.
    let known_gap = 0.25;
    assert!(
        (median - camera_raw).abs() < known_gap,
        "Shadows +100 lifts the scene by {median} EV; Camera Raw {camera_raw} EV"
    );
}

/// Camera Raw 18.7's Shadows +100 lift of the gap scene with DefaultBlackRender None
/// (`shadows_lift_dark_scene_without_default_black`).
const GAP_LIFT_NO_DEFAULT_BLACK: f64 = 0.5244576436042451;

#[test]
fn shadows_lift_a_dark_scene_with_small_bright_gaps() {
    let scene = shadow_gap_scene(640);
    // Theirs holds the lift to Camera Raw's with the default black on, at Exposure −2,
    // 0 and +2 (0.600, 0.785 and 0.572 EV): their stage moves the default black with
    // Shadows, which adds 0.26 EV at Exposure 0 (0.785 against Camera Raw's 0.524
    // without it). Argentum has no default black, so the operator is held to Camera
    // Raw's lift without one, within their known gap, at each of their exposures.
    for exposure in [-2, 0, 2] {
        let k = 2f32.powi(exposure);
        let probe = Probe::new(640, 640, scene.iter().map(|v| v * k).collect());
        let median = probe.median_shadow_lift(inner_640());
        let known_gap = 0.25;
        assert!(
            (median - GAP_LIFT_NO_DEFAULT_BLACK).abs() < known_gap,
            "Exposure {exposure}, Shadows +100 lifts the scene by {median} EV; Camera Raw {GAP_LIFT_NO_DEFAULT_BLACK} EV"
        );
    }
}

#[test]
fn shadows_respond_to_spatial_arrangement_with_the_same_histogram() {
    let scattered = shadow_gap_scene(640);
    let mut sorted = scattered.clone();
    sorted.sort_by(f32::total_cmp);
    let gains: Vec<f64> = [scattered, sorted]
        .into_iter()
        .map(|scene| {
            let probe = Probe::new(640, 640, scene);
            probe.median_shadow_lift((0..640).flat_map(|y| (0..640).map(move |x| (x, y))))
        })
        .collect();
    // Camera Raw lifts the scattered arrangement 0.79 EV and the sorted one 0.44, with
    // the default black on. Theirs asks both to be lifted more than 0.3 EV, and the
    // sorted one never more than the scattered one by more than the noise of the
    // measurement. Without the default black (see the test above) Camera Raw's lift is
    // two thirds of it (0.524 against 0.785), so the floor here is two thirds of theirs.
    let floor = 0.3 * GAP_LIFT_NO_DEFAULT_BLACK / 0.7852627805513078;
    assert!(
        gains[0] > floor && gains[1] > floor && gains[1] - gains[0] < 0.1,
        "scattered/sorted Shadows gains {gains:?} EV, floor {floor}"
    );
}

#[test]
fn clipped_highlights_do_not_solarize() {
    #[derive(serde::Deserialize)]
    struct Spot {
        background_ev: i32,
        highlights: i32,
        ratio: f64,
    }
    #[derive(serde::Deserialize)]
    struct Spots {
        cases: Vec<Spot>,
    }
    let refs: Spots = serde_json::from_str(include_str!("highlight_spots.json")).unwrap();
    for key in [-5, -7, -9] {
        let lum: Vec<f32> = (0..480 * 480)
            .map(|i| {
                let radius = ((i % 480) as f64 - 240.).hypot((i / 480) as f64 - 240.);
                let level = f64::from(key) * (1. - ((90. - radius) / 50.).clamp(0., 1.));
                level.exp2() as f32
            })
            .collect();
        let probe = Probe::new(480, 480, lum);
        for reference in refs.cases.iter().filter(|r| r.background_ev == key) {
            let slider = reference.highlights as f32 / 100.;
            let out = |x: usize, y: usize| f64::from(probe.out_ev(x, y, 0., slider).exp2());
            let centre = (235..245)
                .flat_map(|y| (235..245).map(move |x| (x, y)))
                .map(|(x, y)| out(x, y))
                .sum::<f64>()
                / 100.;
            let rim = (240..331).map(|x| out(x, 240)).fold(0., f64::max);
            assert!(centre > 0. && centre.is_finite());
            let ratio = rim / centre;
            // Allow 5 percentage points for a different spatial filter; Camera Raw's
            // ratios are not re-blessed.
            assert!(
                ratio <= reference.ratio + 0.05,
                "key {key}, Highlights {}: rim/centre {ratio}, Camera Raw {}",
                reference.highlights,
                reference.ratio
            );
        }
    }
}

#[test]
fn highlights_bokeh_edges_do_not_solarize() {
    let (w, h) = (3072usize, 256usize);
    let bands: [(&str, usize, usize, usize, f64, f64); 4] = [
        ("tight-bokeh-cell-aligned", 0, 1536, 12, 0.85, 0.06),
        ("medium-bokeh-shifted", 1, 1539, 24, 0.85, 0.05),
        ("sub-cell-optical-edge", 2, 1538, 4, 0.85, 0.04),
        ("high-contrast-backlit", 3, 1540, 18, 0.95, 0.02),
    ];
    let lum: Vec<f32> = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let (_, _, x0, rw, bright, dark) = bands[y / 64];
            let v = if x >= 2560 {
                0.008
            } else if x <= x0 {
                bright
            } else if x >= x0 + rw {
                dark
            } else {
                let t = (x - x0) as f64 / rw as f64;
                let s = t * t * (3. - 2. * t);
                (bright.log2() * (1. - s) + dark.log2() * s).exp2()
            };
            v as f32
        })
        .collect();
    let probe = Probe::new(w, h, lum);
    for (edit_name, (s, hl), rev_tol) in [
        ("highlights-100", (0., -1.), 0.005),
        ("highlights-60", (0., -0.6), 0.005),
        ("shadows+100", (1., 0.), 0.015),
    ] {
        for (band_name, band_idx, x0, rw, _, _) in bands {
            let row = band_idx * 64 + 32;
            let lum_ev = |x: usize| probe.out_ev(x, row, s, hl);
            let mut prev = lum_ev(x0);
            for x in (x0 + 1)..=(x0 + rw) {
                let cur = lum_ev(x);
                assert!(
                    cur <= prev + rev_tol,
                    "{edit_name} / {band_name}: solarization reversal at x={x}: {prev:+.4} -> {cur:+.4} EV"
                );
                prev = cur;
            }
            let far_sky = lum_ev(x0 - 96);
            for x in (x0 - 48)..x0 {
                let dip = lum_ev(x) - far_sky;
                assert!(
                    dip > -0.15,
                    "{edit_name} / {band_name}: dark sky trough at x={x}: {dip:+.3} EV vs far sky"
                );
            }
        }
    }
}

#[test]
fn highlights_sharp_silhouettes_do_not_halo_dark_background() {
    let (w, h) = (3072usize, 384usize);
    let (bright, dark_bg, outer) = (0.88f32, 0.065f32, 0.012f32);
    let shifts: [usize; 5] = [0, 1, 2, 3, 5];
    let (circle_cx, circle_cy, circle_r) = (1600.0f64, 5. * 64. + 32., 22.0f64);
    let lum: Vec<f32> = (0..w * h)
        .map(|i| {
            let (x, y) = (i % w, i / w);
            let band = y / 64;
            if x < 512 || x >= w - 512 {
                outer
            } else if band < shifts.len() {
                let x0 = 1536 + shifts[band];
                if x >= x0 && x < x0 + 512 {
                    bright
                } else {
                    dark_bg
                }
            } else {
                let d = (x as f64 - circle_cx).hypot(y as f64 - circle_cy);
                if d <= circle_r { bright } else { dark_bg }
            }
        })
        .collect();
    let probe = Probe::new(w, h, lum);
    let lum_ev = |x: usize, y: usize| probe.out_ev(x, y, 0., -1.);
    for (band, &shift) in shifts.iter().enumerate() {
        let y = band * 64 + 32;
        let x0 = 1536 + shift;
        let far_dark = lum_ev(x0 - 72, y);
        // From 3 px out, as theirs (their first two pixels are their demosaic's edge).
        for dx in 3..=48 {
            let drop = lum_ev(x0 - dx, y) - far_dark;
            assert!(
                drop > -0.10,
                "shift={shift}: dark halo -{dx}px outside edge: {drop:+.3} EV"
            );
        }
        let far_bright = lum_ev(x0 + 72, y);
        for dx in 3..=36 {
            let diff = lum_ev(x0 + dx, y) - far_bright;
            assert!(
                diff.abs() < 0.25,
                "shift={shift}: bright edge rim/crush +{dx}px: {diff:+.3} EV"
            );
        }
    }
    let cy = circle_cy as usize;
    let edge_x = (circle_cx - circle_r).floor() as usize;
    let near_dark = lum_ev(edge_x - 18, cy);
    for dx in 3..=18 {
        let drop = lum_ev(edge_x - dx, cy) - near_dark;
        assert!(
            drop > -0.10,
            "circle: dark halo -{dx}px outside silhouette: {drop:+.3} EV"
        );
    }
}
