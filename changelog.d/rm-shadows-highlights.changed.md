- **Shadows and Highlights** in new edits are RAWmakase's (v0.11.0 @ `9f6a5033`, MIT;
  `crates/rawmakase-engine/src/develop/local_tone.rs`, `local_tone_rule.rs` and their data,
  `laplacian.rs`, `gpu/develop.wgsl`; commits `c57b4d1f`, `f317e3ba`, `79738a3f`, `171cd679`,
  `0669bbee`): a luminance gain from a local Laplacian base level, read off curves that
  RAWmakase's networks, fitted to Camera Raw 18.7, make for each photo, with both sliders
  together blended as Camera Raw blends them. By RAWmakase's own measurements against Camera Raw,
  the median ΔE00 at Shadows +100 went from 1.74 to 1.19 and every Highlights setting sits
  between 0.52 and 0.68. Edits saved before keep the earlier Shadows and Highlights exactly;
  the photo's sidecar records which it renders with. The shader matches its CPU twin
  (`src-tauri/engine/src/rm_local_tone.rs`) to under 0.0001 ΔE00 (mean and 99th percentile) on five
  test RAWs at Shadows and Highlights ±50 and ±100, and RAWmakase's own Shadows and
  Highlights tests pass on the twin.
