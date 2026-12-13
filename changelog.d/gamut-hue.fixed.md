- **Saturated LED and stage light keeps its hue in new edits.** Where the camera's colour matrix
  put a colour outside even the ProPhoto gamut, the decode clipped each channel at zero, which
  turned purple and blue LEDs toward electric blue and amber toward yellow. Such a colour is now
  pulled toward grey along its own hue in ProPhoto, just far enough to fit. Follows RAWmakase
  `51416770` (`crates/rawmakase-model/src/camera_profiles/mod.rs`, `clamp_gamut_hue_preserving`,
  MIT). Every other colour, and highlights at or past the sensor's clip, are unchanged, and edits
  made before keep their look (rule mark `...-mask-tone-gamut`).
  Thumbnails of photos never opened are drawn again once, so they match the editor's colours.
