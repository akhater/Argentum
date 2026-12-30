# Credits

Argentum is other people's work with additions on top.

The app shows the same list under _Settings → About → Credits_, from
`src/argentum/credits.ts`, in the same groups. This file is the whole picture in
one place, because a reader on GitHub should not have to install the app to find
out whose work this is.

**The rule:** a project is credited when something of theirs is actually
shipped — not when we plan to take it, and not when we merely admired it. When
what we took changes, the wording changes with it.

---

## Built on

### [RapidRAW](https://github.com/CyberTimon/RapidRAW) — Timon Käch

Argentum is a fork of RapidRAW, taken at 1.6.6. The interface, the GPU render
pipeline, the catalogue, masking, inpainting, export, presets, tethering and
very nearly all of the application are his. Later releases are not merged;
what Argentum takes from them is credited in the CHANGELOG with its commit.

To be blunt about the proportions: almost everything you touch in Argentum is
Timon's work. Argentum changed what happens to the colour.

Licensed AGPL-3.0, which Argentum inherits unchanged.

### [darktable](https://github.com/darktable-org/darktable)

The source of Argentum's automatic white balance, and the reference it is measured
against. What has actually been taken:

| What                                                                | darktable source                                                                                                                                                              | Shipping? |
| ------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------- | --------- |
| Automatic white balance                                             | `src/iop/channelmixerrgb.c`, `_auto_detect_WB()` @ `98a9ade9`                                                                                                                 | Yes       |
| The unsharp mask in Sharpening                                      | `src/iop/sharpen.c` @ `39df8424` (`mods/sharpen.rs`)                                                                                                                          | Yes       |
| Opening a photo cropped to the aspect ratio set on its camera       | `src/common/exif.cc` `_camera_aspect_canon()` and `src/iop/crop.c` `reload_defaults()` @ `04fa4679` (`mods/camera_aspect.rs`, `src/argentum/cameraAspect.ts`)                 | Yes       |
| The Muted colours and Vivid colours sliders (`dt_saturation_curve`) | `src/iop/satcurvergb.c`, `src/common/colorspaces_inline_conversions.h`, `src/common/darktable_ucs_22_helpers.h` and `src/common/curve_tools.c` @ `f3d05307` (`release-5.8.0`) | Yes       |
| Raw-level behaviour, such as highlight recovery before demosaic     | method from darktable's highlight reconstruction, noted where it applies in `mods/highlights.rs` and the CHANGELOG                                                            | Yes       |

Beyond those, darktable's _behaviour_ is the yardstick — the comparison
harness in `mods/colour_compare.rs` measures Argentum against darktable renders
of the same files. Method that came from reading darktable, rather than copied
code, is noted in [CHANGELOG.md](CHANGELOG.md) where it applies.

Licensed GPL-3.0-or-later.

---

## Taken from pull requests

Work by RapidRAW's contributors that Argentum took from their pull requests.
Each is marked in the source between `// upstream #NNNN` and
`// end upstream #NNNN`.

| Pull request                                                                                | What it gave Argentum                                                                                                                                                                                                                                       |
| ------------------------------------------------------------------------------------------- | ----------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------------- |
| [#1466](https://github.com/CyberTimon/RapidRAW/pull/1466), high-precision export, by dimafa | The idea behind the 16-bit TIFF export: build the export pipeline by rewriting the storage format in the shader source, and switch the 8-bit dither off with a pipeline constant. The code was written here; the 32-bit target and the tests are Argentum's |
| [#1307](https://github.com/CyberTimon/RapidRAW/pull/1307), the AI patch cache key           | Two AI patches of the same length no longer share a cache entry (`cache_utils.rs`)                                                                                                                                                                          |
| [#1633](https://github.com/CyberTimon/RapidRAW/pull/1633), the sRGB exponent                | sRGB decoding uses the standard's exponent of 2.4 (`raw_processing.rs`)                                                                                                                                                                                     |

---

## Sharpening

### [RawTherapee](https://github.com/RawTherapee/RawTherapee)

Capture sharpening is RawTherapee's, by Ingo Weyrich: the Richardson-Lucy
deconvolution, the radius it reads from the RAW, and the contrast mask that keeps
it off flat areas and noise, with its automatic threshold. Ported to the GPU from
`rtengine/capturesharpening.cc` and `rt_algo.cc` (`mods/sharpen.rs`,
`mods/sharpen_gpu.rs`). The manual Sharpen beside it is darktable's (above).

---

## Camera profiles

### [RawTherapee](https://github.com/RawTherapee/RawTherapee)

Argentum reads DCP camera profiles but **ships none**. The free collections are
published with their authors' individual permission rather than under a licence
that lets anyone else redistribute them — so when Argentum fetches a profile for
your camera, it comes from RawTherapee's collection, from the project that
published it, not from us.

---

## RAW decoding

### [FlashRaw](https://github.com/ybouane/flashraw)

Settings > Processing > RAW decoder can hand the unpacking of a RAW's pixels to
FlashRaw (`flashraw` 0.7.0, MIT or Apache-2.0), used as a library, built from its
v0.7.0 release commit as kept, unchanged, in our fork `akhater/flashraw`.
rawler still reads everything else in the file, and FlashRaw is used only on the
formats where its pixels were measured identical to rawler's: Canon CR3 and CR2,
Fujifilm compressed RAF, Olympus ORF, Panasonic RW2 (v8) and Pentax PEF
(`src-tauri/engine/src/flashraw.rs`).

### Demosaicing: RCD, residual interpolation, Markesteijn

New edits are demosaiced the way RapidRAW 1.7.0 does it (`demosaic.wgsl` and
`decode/demosaic.rs` @ `00379017`), run here on the CPU
(`src-tauri/engine/src/rr_demosaic.rs`). On Bayer sensors, green by RCD (Ratio
Corrected Demosaicing, by Luis Sanz Rodríguez) and red and blue by residual
interpolation and its minimised-Laplacian form (Kiku, Monno, Tanaka and Okutomi);
on Fujifilm X-Trans sensors, Frank Markesteijn's three-pass demosaic, with the
hexagon tables of dcraw's `xtrans_interpolate` (Dave Coffin).

---

## Sliders

### [RAWmakase](https://github.com/pch/rawmakase)

A slider dragged back to its default catches there by RAWmakase's rule,
with distances shortened for a shorter slider, in screen pixels, and Shift passes it
(`src/app/ui/widgets.rs` @ `ef11cc55`, PR 1761; MIT), in
`src/argentum/sliderDetent.ts`.

## Focus points

### [Shoebox](https://github.com/akhater/shoebox)

Focus points in the photo view (Shift+F) are Shoebox's. Its `focus-points` crate
(MIT, `src-tauri/focus-points` at `580c5a6d`), used as a library, reads where the
camera focused from Canon, Nikon, Sony, Fujifilm, Olympus / OM System, Panasonic /
Leica and Pentax / Ricoh maker notes, and a phone's EXIF SubjectArea. The code that
finds a file's maker note (`src-tauri/src/imaging.rs`), the adapter to rawler
(`src-tauri/src/focus.rs`), the icon and the drawing (`src/components/FocusPoints.tsx`,
`src/styles.css`) are copied from its app at the same commit
(`src-tauri/src/mods/focus_points.rs`, `src/argentum/FocusPoints.tsx`).

### [ExifTool](https://exiftool.org) — Phil Harvey

The maker-note formats the `focus-points` crate reads were researched from
ExifTool, the reference for them. No ExifTool code is used.

---

## Crop

### [RAWmakase](https://github.com/pch/rawmakase)

Turning the photo by dragging outside the crop frame follows RAWmakase
(`src/app/develop/tools/crop_drag.rs` and `docs/transform.md` @ `d7785929`,
PR 1756; MIT), in `src/argentum/cropTurn.ts`.

## RAW rendering

DNG Standard, under Edit > Profile > Rendering, is the default picture of a DNG renderer:
the camera's exposure offset and Adobe's default tone curve, applied as Adobe
applies it. Three sources:

### [RAWmakase](https://github.com/pch/rawmakase)

DNG Standard - the look every RAW now starts in - follows RAWmakase's default
rendering, its _Standard_ profile with Lightroom's default sharpening:

- **The exposure offset for each camera body** is RAWmakase's camera table
  (`data/cameras.toml`), measured by its contributors against Camera Raw - 280
  bodies across 10 makes, kept in Argentum as `src-tauri/src/mods/dng_baseline.tsv`
  and regenerated from each RAWmakase release, which the table names.
- **The approach** - camera matrix, exposure offset, then Adobe's default tone
  curve applied so hues hold - is the one RAWmakase's Standard profile takes.
- **The default sharpening** (Sharpen 25 at radius 1) was matched against
  RAWmakase 0.3.3's render of Camera Raw's defaults on 200% crops.

**Hot pixels** are removed by RAWmakase's rule (`hot_pixels.rs` @ `7b23d0861`,
v0.15.0; MIT): a photosite two stops above all of its 5 x 5 neighbourhood takes
the median of its own colour, on the mosaic before demosaic, in
`src-tauri/engine/src/rm_hot_pixels.rs`.

**The presets that come with Argentum** are RAWmakase's (`assets/presets` @
`7c3c81a`, and `BandW` @ `a8c5d6d7`, v0.4.0; MIT): Color, Creative, B&W, Curve,
Grain and Vignetting, 28 Lightroom XMP files shipped unchanged in
`src-tauri/resources/presets/rawmakase` with their licence, and read through
Argentum's own XMP import. The Amount slider for a preset follows its rule: it
starts from the photo as it was and moves only what the preset changes.

**Lightroom 3 and 4 presets** (process versions 2003 and 2010) import as
RAWmakase converts them, the way Lightroom 5's "Update to Current Process
(2012)" writes them: Exposure, Contrast, Brightness, Fill Light, Recovery,
Shadows and Clarity become the 2012 controls, and the preset's own tone curve
is read (`crates/rawmakase-interop/src/lr_develop.rs` @ `eb8a3356` and
`72eec1bf`, `xmp/mod.rs` @ `c83741ea`, v0.7.1; MIT), in
`src-tauri/src/mods/lr_legacy.rs`.

**B&W's black and white mix** is RAWmakase's (`black_white.rs` @ `a8c5d6d7`, its
chart at v0.4.1, unchanged since): the grey Camera Raw 18.7 makes of each colour, measured by its
contributors on a colour chart at a zero mix and with each of the eight bands at
four positions, kept in Argentum as `src-tauri/engine/src/rm_black_white_chart.tsv`
and regenerated from each RAWmakase release, which the chart names.

**Color Grading**, for new edits and Looks, is RAWmakase's
(`color_grade_curves.rs` and its tables @ `5a2414b4`, v0.4.1, unchanged since
v0.4.0): Camera Raw 18.7's grading, measured by its contributors on a colour
chart under about 740 grading settings and fitted as a curve per channel of
linear ProPhoto RGB, kept in Argentum as
`src-tauri/engine/src/rm_color_grade_curves.tsv` and regenerated from each
RAWmakase release, which the table names.

**Camera Look** (RAW > Rendering) is RAWmakase's Camera Look (fitted), from
v0.7.1 (`78069aa3`, first shipped in v0.4.10): a colour look - an HSV table and a
tone curve - fitted to the JPEG the camera embedded in the RAW, kept only when it
beats DNG Standard on a held-out third of the photo. The fit
(`crates/rawmakase-decode/src/camera_look/`), the table's apply and the curve rule
(`crates/rawmakase-model/src/camera_profiles/`) are in
`src-tauri/engine/src/rm_camera_look/`, over Argentum's DNG Standard instead of
RAWmakase's Standard. Auto-Matched lines the photo up with that JPEG and
picks the pixels it reads through the same fit's `pairs.rs`.

**The Fuji-ish film looks** (RAW > Rendering: Provia-ish, Velvia-ish, Astia-ish,
Classic Chrome-ish, Pro Neg Hi-ish, Pro Neg Std-ish, Monochrome-ish and Acros-ish
with their +Ye, +R and +G filters, Sepia-ish, and Classic Neg-ish, Eterna-ish,
Eterna Bleach Bypass-ish, Nostalgic Neg-ish and Reala Ace-ish) are RAWmakase's,
from v0.12.0 (`0170c9c9`, first shipped in `36e6e4ea`): twenty looks its
contributors measured from a Fujifilm X100F's and X100VI's own RAW conversion of
35,937 flat patches in each film simulation and fitted as an HSV table and tone
curves, with the exposure offsets of the Fujifilm bodies whose JPEGs sit above the
X100F's and the colour correction of other makes' bodies measured against a
Fujifilm (`assets/looks/fuji-ish`, `camera_profiles/film_looks.rs`). They are kept in
Argentum as `src-tauri/engine/src/rm_film_looks.tsv` and, their HSV tables in
fixed point, `rm_film_looks.bin`, regenerated from each RAWmakase release,
which the table names, with the table decoding and curve
interpolation of `camera_profiles/enhanced.rs` and `color/curve.rs`, and render
on Camera Look's stage over Argentum's DNG Standard. Their **Grain > Fuji-ish
Weak and Strong** presets come with the other presets. The looks are not made,
affiliated with or endorsed by Fujifilm; the film names are FUJIFILM
Corporation's trademarks, used only to say which camera setting each resembles.

**The camera's own lens correction** (Crop > Lens Correction) is read as
RAWmakase reads it: the distortion, lateral chromatic aberration and vignetting
tables each camera make stores in its RAW files, their units, and which of them
Lightroom applies by default (`crates/rawmakase-model/src/lens/embedded.rs`,
`optics/mod.rs` and `dng.rs`, from v0.4.0), and, from v0.4.6 (`52da1bf`), the optical
centre each is measured from and Lightroom's framing of the corrected photo. In new
edits, Sony's tables standing in for a lens profile are framed as that profile, zoomed
out until the edge touches (`lens/lcp.rs` and `optics/mod.rs` @ `e5279390f`, v0.12.1).
Each make's reader in
`src-tauri/engine/src/rm_lens_builtin/` names the RAWmakase commit it was copied from.
RAWmakase's own record of what its decoder reads from the golden photos
(`tests/corpus/dataset/pixls-decode.json`) is the test the copies are held to
(`src-tauri/tests/look/rm_lens_baselines.tsv`).

**A DNG already corrected for distortion**, such as a panorama stitched in Lightroom,
takes no distortion from a lens profile, as RAWmakase reads and applies the flag in the
file's XMP (`crates/rawmakase-model/src/dng.rs` @ `63ff8c1ca` and `6ed882c68`, v0.15.0;
MIT), in `src-tauri/src/mods/lens_applied.rs`.

**Which Lensfun lens a photo was taken with** is decided by RAWmakase's matcher
(`crates/rawmakase-model/src/lens/lensfun/matching.rs` and `names.rs`, from v0.4.12,
`704ab207`, and v0.7.1, `26267b16`), in `src-tauri/src/mods/lens_match.rs` and
`lens_names.rs`: a lens's words, mount, coverage and focal range, the photo's frame
with its crop and aspect-ratio modes (Canon's from its maker note, `vendor/canon.rs`),
and Lensfun's aspect-ratio variants of a camera. Argentum's correction is checked
against what Lensfun itself computes on RAWmakase's six reference calibrations
(`tests/data/lensfun/reference.json`, v0.7.1), kept in
`src-tauri/fixtures/lensfun-reference`.

**Some RAW files are read as RAWmakase measured them**, in Argentum's copy of
rawler (`akhater/RapidRAW-DngLab`): the Canon EOS R8 Mark II's colour data
(ColorData version 67, `canon_cr3.rs` @ `3c54413`), and the corrected colour
matrices and white levels of a few bodies (`data/raw-matrices.toml` and
`data/raw-cameras.toml` @ `a8c5d6d7`), which carry Adobe DNG Converter 18.7's, and
the white balance of Sony M-size and S-size small RAWs (`arw.rs` @ `def9a7a5`).
rawler itself is dnglab's, at commit `70760326`; the development steps that used to
be patched into the fork (noise below black, colour kept below black) are now Argentum's
own copy in `src-tauri/engine/src/rawler_develop/` of our fork's earlier code.
Noise below black is clipped where RAWmakase clips it, after demosaicing a Bayer
sensor's samples (`crates/rawmakase-decode/src/demosaic.rs` @ `4d3f6f8c`), and
in new edits as RAWmakase clips it: a full-size pixel below black keeps the
brightness of a clip of each channel but its own colour, pulled toward grey, so
very high ISO deep shadows do not turn magenta (`clip_at_black` @ `23d6c1c4`).

**Highlight Recovery** in new edits rebuilds clipped highlights as
RAWmakase does (`crates/rawmakase-engine/src/develop/quality/highlights.rs` @
`8665ebda`, unchanged to v0.7.1): after demosaic, each channel is pulled towards
the mean of the other two by a weight that rises with its own level, the rule
RAWmakase measured on flat patches rendered by Camera Raw 18.7. Edits saved
before keep Argentum's earlier recovery.

**Shadows and Highlights** in new edits are RAWmakase's (v0.11.0 @ `9f6a5033`;
`crates/rawmakase-engine/src/develop/local_tone.rs`, `local_tone_rule.rs`,
`laplacian.rs` and `gpu/develop.wgsl`, from `c57b4d1f`, `f317e3ba`, `79738a3f`,
`171cd679` and `0669bbee`): a gain per pixel from a local Laplacian base level,
carried to full size by per-corner guided upsampling, read off curves that small
networks fitted to Camera Raw 18.7 make for each photo. The networks' weights are
RAWmakase's, copied as data (`local_tone_rule_data.rs`, `local_tone_rule_ext_data.rs`,
`local_tone_rule_pair_data.rs`) by `scripts/rawmakase-tone-rule.mjs` into
`src-tauri/engine/src/rm_local_tone/`, with RAWmakase's own tests and its Camera Raw
fixture for clipped spots. Edits saved before keep Argentum's earlier Shadows and
Highlights. The first ensemble's weights are v0.12.0's refit (`0170c9c9`, from
`01ba9a5d`), which stops Highlights −100 darkening bright and clipped skies more
than Camera Raw; edits made before it keep v0.11.0's weights
(`data_first_v0_11.rs`, copied by the same script).

**Dehaze** in new edits is RAWmakase's haze model (v0.12.0 @ `0170c9c9`;
`crates/rawmakase-engine/src/develop/scene_tone/haze.rs` and `gpu/develop.wgsl`, from
`a42d327a`): the photo's airlight and haze density measured once on a small copy by
the dark channel, a joint bilateral filter and, for JPEGs, a guided filter, then
removed or added per pixel with tables fitted to Camera Raw 18.7, ported with its
tests into `src-tauri/engine/src/rm_haze.rs`. Edits saved before keep Argentum's
earlier Dehaze.

**Negative Blacks** in new edits follows RAWmakase's measurement of Camera Raw 18.7
(v0.12.1 @ `dadf8d0b`; `crates/rawmakase-engine/src/develop/scene_tone/blacks.bin`
and `default_black.bin`, copied byte for byte into `src-tauri/engine/src/rm_blacks/` and
kept current by `scripts/rawmakase-tone-rule.mjs`: v0.13.1 @ `0552795c` has the same bytes,
with the layout and interpolation of `scene_tone/global.rs` and the photo's black and
dark keys of `measures.rs` and `pipeline/tone.rs`): a black point that follows the
photo's darkest level, applied as a gain per channel in `src-tauri/engine/src/rm_blacks.rs`.
Edits saved before keep Argentum's earlier Blacks, and positive Blacks is unchanged. New edits
also place Blacks' input through Camera Raw's default white curve, from the Whites tables
below and RAWmakase's `black_correction` (`scene_tone/global.rs`), as Camera Raw's default
render does before its Blacks reads it.

**Positive Whites** in new edits on RAW files follows RAWmakase's measurement of Camera
Raw 18.7 (v0.12.1 @ `dadf8d0b`; `crates/rawmakase-engine/src/develop/scene_tone/white3.bin`
and `white.bin`, copied byte for byte into `src-tauri/engine/src/rm_whites/` and kept
current by `scripts/rawmakase-tone-rule.mjs`: v0.13.1 @ `0552795c` has the same bytes, with the
white curves, RGBTone and layout of `scene_tone/global.rs`, the stretch level and white
point of `scene_tone/measures.rs`, and the photo's maximum and textured 99th percentile of
`pipeline/tone.rs`): a stretch toward the photo's brightest level, applied as Camera Raw's
lift below its shoulder and its share of the room to white near it, in
`src-tauri/engine/src/rm_whites.rs`.
Edits saved before keep Argentum's earlier Whites, and negative Whites is unchanged.

**Resize to Fit sizes at export** (Export > Image Sizing > Resize to Fit: Dimensions,
Megapixels, Percentage and Print size) are RAWmakase's (v0.14.0 @ `6c24b086`;
`crates/rawmakase-interop/src/export_settings/fit.rs`: `Fit::scale`, `Fit::max_edge`,
`Fit::size` and the print-unit conversion): the scale taken from the photo's own
size, the long edge rounded first and the other edge from it, so a mode's own
edge comes out exact, in `src-tauri/src/mods/rm_resize_fit.rs`. Argentum's
Don't Enlarge decides whether a size may enlarge, where RAWmakase never does, and
print sizes are in centimetres; the strict width-and-height box is not offered.

**Output sharpening at export** (Export > Image Sizing > Sharpen for) is RAWmakase's
(v0.14.0 @ `a5ed45fd`; `crates/rawmakase-model/src/model/output_sharpening.rs` for the
Screen, Matte paper and Glossy paper strengths and how paper widens with the
resolution, and `crates/rawmakase-engine/src/develop/quality/detail.rs` for the
luminance unsharp mask with its threshold and halo limit): applied after the
resize and before a border or watermark, in `src-tauri/src/mods/rm_output_sharpening.rs`.
The Custom amount, radius and threshold, and the GPU and HDR paths, are not taken.

**The names Adobe profiles some cameras under** - the Lumix G97 and its twins as
the DC-G99, the E-M10 Mark III S as the Mark III, and a few more - are RAWmakase's
(`data/adobe-camera-names.toml`), each checked by its contributors against what
Camera Raw installs, kept in Argentum as `src-tauri/src/mods/adobe_camera_names.tsv`
and regenerated from each RAWmakase release, which the table names.

**HEIC and HEIF photos open as RAWmakase opens them** (v0.4.12, `704ab207`):
the header is read in Argentum for the primary image's size, clean-aperture crop,
`irot` / `imir` turn and `colr` colour (`crates/rawmakase-decode/src/raster/heic.rs`
and `heif.rs`, and the box reading of `crates/rawmakase-interop/src/isobmff.rs`),
and the pixels are decoded by the system's own HEVC decoder: Windows Imaging
Component, macOS's ImageIO or the system's libheif (`raster/heic/wic.rs`,
`imageio.rs` and `libheif.rs`), so Argentum ships no HEVC decoder. Kept in
`src-tauri/src/mods/heic.rs` and `src-tauri/src/mods/heic/`; the test files in
`src-tauri/fixtures/heic/` are RAWmakase's, unchanged.

**When a graphics driver refuses a GPU device**, Argentum tries the next backend
in RAWmakase's order - DirectX 12, then Vulkan, then OpenGL on Windows - and names
the call that failed in its error (`crates/rawmakase-engine/src/develop/gpu/mod.rs`
@ `02c5335d`), kept in `src-tauri/src/mods/gpu_backend_fallback.rs`.

**What a crash leaves behind** is RAWmakase's (`src/app/crash_log.rs` and
`show_error` in `src/main.rs` @ `e62bf3e` and `fb6c877`, unchanged at v0.7.1):
every panic appended to a `crash.log` that outlives the next launch, and on
Windows a message naming it when a panic ends the app, kept in
`src-tauri/src/mods/crash_log.rs`.

**ONNX Runtime's telemetry is off** as RAWmakase switches it off
(`crates/rawmakase-inference/src/runtime.rs` @ `4b8d6d04`): every AI feature runs
in one environment built without Microsoft's usage telemetry, made in
`private_environment` in `src-tauri/rm_selection/src/runtime.rs`.

**A mask's red overlay hides while a slider is dragged**, as RAWmakase hides it
(`src/app/develop/tools/mask_tool.rs` @ `3fc76cae1`, v0.12.1): it comes back on
release, and O alone turns it off and on; an overlay turned off with O stays off.
Kept in `src/argentum/maskOverlay.ts`.

**A part added to an inverted mask acts on the mask as shown**, as RAWmakase
makes it (`crates/rawmakase-model/src/model/masks.rs` @ `5d0dbd4f4`, v0.12.1):
Argentum stores the new part translated rather than folding the inversion into
the parts already there, so masks saved before render as they did. Kept in
`src/argentum/maskPartAsShown.ts`.

**The histogram and every clipping view judge the photo in Melissa RGB**
(ProPhoto's primaries with the sRGB curve), as RAWmakase and Lightroom judge it
(`crates/rawmakase-model/src/rendered.rs` and
`crates/rawmakase-engine/src/develop/gpu/present.wgsl` @ `9964cc43`, v0.13.0): a
saturated colour that only the screen's sRGB clips is not shown as clipped, and the
histogram is counted on the GPU as the photo renders. Kept in
`src-tauri/src/mods/judge.rs` and `modules.wgsl`.

RAWmakase is also where the comparison started: it showed that the flatness of
Argentum's default rendering was the tone, not the decoder. What Argentum does not
take from it: its own decoder and demosaic, its _Color_ look, its measured
highlight and shadow tables, and its default colour noise reduction. MIT licence, in
full in [docs/licenses/RAWmakase-MIT.txt](docs/licenses/RAWmakase-MIT.txt).

### [RawTherapee](https://github.com/RawTherapee/RawTherapee)

How the curve is applied - to each pixel's largest and smallest channel, the
middle one kept in its place between them - is RawTherapee's
`AdobeToneCurve::RGBTone` (`rtengine/curves.h` @ `46b92d8e`), ported to the GPU as
`rt_rgb_tone`. The curve's 1025 samples are copied from RawTherapee's
`rtengine/dcp.cc` @ `ca9234b1`.

### Adobe DNG SDK

The default tone curve itself is Adobe's, from the DNG SDK, copyright Adobe Inc.,
distributed under the SDK's licence:
[docs/licenses/Adobe-DNG-SDK.txt](docs/licenses/Adobe-DNG-SDK.txt). Argentum is not
affiliated with or endorsed by Adobe; Adobe, Lightroom and Camera Raw are
trademarks of Adobe Inc.

---

## Edit panel

### [RAWmakase](https://github.com/pch/rawmakase)

The dot beside an edited section follows RAWmakase's rule: a section's settings
and its switch, compared with what that photo starts as
(`crates/rawmakase-model/src/model/panels.rs` @ `bff2dd263`, PR 1777; MIT).

## AI masks

### [RAWmakase](https://github.com/pch/rawmakase)

Subject, Sky and Background, and Object by clicking, are RAWmakase's selection
code (`crates/rawmakase-inference` @ `7c3c81a`), taken whole into
`src-tauri/rm_selection`: DETR finds the people, animals and sky, SAM 2.1 draws
their outlines, and its edge refinement and its rule for where a sky stops are
kept as written. MIT.

### [SAM 2.1](https://github.com/facebookresearch/sam2) — Meta AI

Segment Anything Model 2.1, Hiera small, draws the outline of each selection.
Apache-2.0; ONNX export by the Hugging Face onnx-community.

### [DETR](https://github.com/facebookresearch/detr) — Facebook AI Research

DETR ResNet-50 panoptic, trained on COCO, says where a photo's people, animals and
sky are. Apache-2.0; ONNX export by Xenova.

### [EfficientSAM3](https://github.com/SimonZeng7108/efficientsam3)

The Text mask finds what is typed with EfficientSAM3 EV-M, an image encoder, a
text encoder and a decoder distilled from Meta's SAM 3, reading the words through
CLIP's word list. Apache-2.0 as its authors publish it; SAM 3 itself is under
Meta's SAM License. The ONNX files and the code that runs them are RapidRAW
1.6.7's (`ai_processing.rs` @ `211ef559` and `ebe1d4a2`). It also finds the faces
for the Face mask.

### [MediaPipe](https://github.com/google-ai-edge/mediapipe) — Google

The Face mask draws each face's parts with MediaPipe's face landmarks (478 points)
and its selfie multiclass segmenter (hair, face and body skin). Apache-2.0. The
ONNX files and the code that runs them are RapidRAW 1.6.7's (`face_masking.rs` @
`07ef9211` and `49beb431`).

---

## Edit panel groups

### [RAWmakase](https://github.com/pch/rawmakase)

The Edit panel's groups (Basic, Color, Details, Effects) follow the way RAWmakase
groups its develop tools (MIT). The code is ours.

---

## AI enlargement and restoration

### [Real-ESRGAN](https://github.com/xinntao/Real-ESRGAN)

The local 2x and 4x photo enlargement models. Argentum downloads the selected
ONNX artifact on first use, verifies its SHA-256 digest, and runs it locally
through ONNX Runtime. The original project is released under the BSD-3-Clause
licence.

### [OmniLens](https://github.com/zju-jiangqi/OmniLens)

Restore's model, by Qi Jiang and colleagues at Zhejiang University: a SwinIR
network (Jingyun Liang et al.) pretrained on a library of thousands of
simulated lens designs, so it undoes the softness of a lens it has never seen.
Argentum converts it to ONNX, publishes that copy in
[argentum-models](https://huggingface.co/akhater77/argentum-models), and downloads it
the first time Restore is used. Code and weights are Apache-2.0.

### [FFTformer](https://github.com/kkkls/FFTformer) and RapidRAW's Shake Reduction

Reduce shake's model: FFTformer, by Lingshun Kong, Jiangxin Dong, Jianjun Ge,
Mingqiang Li and Jinshan Pan ("Efficient Frequency Domain-based Transformer for
High-Quality Image Deblurring", CVPR 2023, MIT licence), trained on the
[RealBlur](https://github.com/rimchang/RealBlur) dataset by Jaesung Rim,
Haeyun Lee, Jucheol Won and Sunghyun Cho (ECCV 2020, CC BY 4.0), then
fine-tuned and exported to ONNX by RapidRAW. The code around the model, which
runs it at half size and keeps the photo's colour, grain and highlights, is
RapidRAW 1.7.3's Shake Reduction (`ed0b35bc2`, Timon Käch). Argentum downloads
the model the first time Reduce shake is used, from its copy in
[argentum-models](https://huggingface.co/akhater77/argentum-models) first.

### [ONNX Runtime with DirectML](https://github.com/microsoft/onnxruntime)

Microsoft's DirectML build of the runtime RapidRAW already uses. On Windows it is
downloaded the first time a photo is enlarged, restored or steadied, and runs the model on
the graphics card. MIT licence.

---

## Inherited with RapidRAW

Argentum ships all of RapidRAW's functionality, so everything he depends on,
Argentum depends on too. These are his credits, repeated here because they are
just as true of this app.

| Project                                                                        | What it does here                                                                                           |
| ------------------------------------------------------------------------------ | ----------------------------------------------------------------------------------------------------------- |
| [rawler](https://github.com/dnglab/dnglab)                                     | RAW decoding. The foundation everything else stands on                                                      |
| [little_exif](https://github.com/TechnikTobi/little_exif)                      | Metadata of exported files: our fork `akhater/little_exif`, 0.6.23 plus one fix                             |
| [lensfun](https://lensfun.github.io/)                                          | The lens correction library and its camera/lens database                                                    |
| [Segment Anything (SAM)](https://github.com/facebookresearch/segment-anything) | The model that cuts out what a box is drawn around, for Quick Erase and Inpainting                          |
| [U²-Net](https://github.com/xuebinqin/U-2-Net)                                 | The architecture behind Foreground detection                                                                |
| [LaMa](https://github.com/advimman/lama)                                       | Inpainting — content-aware fill and object removal                                                          |
| Depth Anything                                                                 | Depth estimation, which drives the Depth mask, Lens blur and Fog                                            |
| NIND                                                                           | The models behind AI noise reduction                                                                        |
| [NegPy](https://github.com/marcinz606/NegPy)                                   | The approach the film-negative conversion is based on                                                       |
| Spektrafilm — Andrea Volpato                                                   | The spectrally-based film emulation LUTs. Licensed CC BY-SA 4.0                                             |
| [libgphoto2](https://github.com/gphoto/libgphoto2)                             | Camera communication for tethering, only in builds from source for macOS and Linux (`--features tethering`) |

Two entries are deliberately named without a link: **Depth Anything** and
**NIND** have several plausible upstreams and none is cited in the code, so
naming them is honest where guessing a URL would not be.

---

## Licence

Argentum is licensed **AGPL-3.0** — RapidRAW's licence, inherited unchanged. See
[LICENSE](LICENSE).

darktable is GPL-3.0-or-later, which is compatible with the AGPL: the combined
work is distributed under the AGPL. Spektrafilm's LUTs are CC BY-SA 4.0 and are
attributed above as that licence requires.
