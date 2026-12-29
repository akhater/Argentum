# Changelog

Newest first.

**Forked from RapidRAW `1.6.6` @ `52138689`**; later releases are harvested by hand, read up to `v1.7.4`.

## 26.53.1 — 2026-12-29

### Fixed

- An update that changes how photos render no longer deletes every cached thumbnail. Unedited RAW photos that show their camera's built-in JPEG keep their thumbnails, as those would come out the same; only the thumbnails Argentum renders itself are made again. Thumbnails cached before this version cannot be told apart, so the next such update still makes them again once (`src-tauri/src/mods/thumbnail_files.rs`).
- The "thumbnails ready" count above the filmstrip shows only while thumbnails are being made, not when a folder's thumbnails are read from the cache.

## 26.52.3 — 2026-12-26

### Added

- **A photo shot with the camera set to another aspect ratio opens in that shape.** A Canon RAW taken at 1:1, 4:3 or 16:9 holds the whole sensor and a note of the shape chosen; a photo with no saved edit now opens cropped to it, centred, as the camera's own JPEG is. It is an ordinary crop: Crop shows it, moves it, and Reset brings back the whole image. A photo shot at the sensor's own shape, and any photo that already has an edit, opens as before. From darktable 5.8.0, `src/common/exif.cc` (`_camera_aspect_canon`) and `src/iop/crop.c` (`reload_defaults`) @ `04fa46790eb2`; the ratio codes agree with ExifTool 13.71's `Canon.pm` `AspectInfo`.
- **In Crop, a drag just outside the frame turns the photo.** It also works from the margin around the photo, so a frame that fills the photo can still be turned. The angle follows the pointer around the photo's centre, stops at 45 degrees as the Rotation slider does, and is one step in History. Farther than 40 pixels from the frame, a drag on the photo still draws a new crop. The corner and side handles are smaller, and are taken from as far as before. After RAWmakase's PR 1756 (`src/app/develop/tools/crop_drag.rs` and `docs/transform.md`, commit `d7785929`).
- **Two new sliders in Basic: Muted colours and Vivid colours.** They are in a group called Colour range, under Vibrance, which is folded until you open it and stays as you left it. Each changes saturation by how saturated a colour already is. Vivid colours turned down holds back the strongest colours and leaves the rest of the photo as it is; Muted colours turned up lifts the dull colours without pushing the strong ones to the edge of what the screen can show. Both run from -100 to 100 and do nothing at 0, so a photo that does not use them renders exactly as before. They belong to the photo (a mask has none), are left out in B&W as Vibrance and Saturation are, travel with Copy settings and presets, and have Slider Keys of their own (N and J). From darktable 5.8.0's saturation curve module, `src/iop/satcurvergb.c` @ `f3d05307` (`release-5.8.0`), with the colour conversions of `src/common/colorspaces_inline_conversions.h`, the gamut table of `src/common/darktable_ucs_22_helpers.h` and the curve of `src/common/curve_tools.c` at the same commit: its dt UCS formula, with the two ends of its saturation curve on sliders instead of a drawn curve, and without its brilliance curve and guided filter.
- **A dot shows which sections of the Edit panel are edited.** It sits beside the section's heading when the section differs from what that photo starts as, or is switched off, and on the Crop and Masks tabs when the photo is cropped, turned, lens-corrected by hand or masked. The camera's own white balance, the profile new photos from a camera open with and a RAW's default sharpening are not edits. The rule is RAWmakase's (PR 1777, `crates/rawmakase-model/src/model/panels.rs`, `EditSection::is_edited`, commit `bff2dd263`); the keys compared are the ones a section's reset, copy and paste use.
- **Hot pixels are removed from RAWs.** A single photosite stuck bright, which shows as a dot or a small coloured cross, is replaced by its neighbours of the same colour before demosaicing. It applies to every Bayer and X-Trans RAW, with no setting; a star or a fine edge that reaches into a neighbouring photosite is kept. Small RAWs (sRAW, mRAW), linear DNGs and merged files are left as they are. From RAWmakase (MIT), `crates/rawmakase-decode/src/raw/hot_pixels.rs` @ `7b23d0861`.
- **Pointing at a preset in Looks now says what it would change**, in one line under the list (for example "Highlights -48 · Shadows +34 · +8 more"), beside the preview on the photo. The names are in English.

### Changed

- **A slider you have changed reads brighter**: its name and value stand out and a solid line runs from the default to the knob. Untouched sliders look as before.
- **The Edit panel shows one group at a time: Basic, Color, Details or Effects**, named in the row under the tabs with a dot on each edited one, so there is no long list to scroll past. Profile, Basic and Curves are together under Basic. The panel stays on the group you left, and Alt+1 to 4 pick one. Lens Correction and Transform stay in Crop. The grouping follows RAWmakase’s.
- Highlight recovery on the sensor data, which edits saved before the pull still open with, asks first whether any photosite reaches a ceiling, and where none does it leaves the photo without copying or walking it, as the engine's `dt_highlights` already did. The question is the one darktable 5.8.0's inpaint opposed asks while it builds its mask (`src/iop/hlreconstruct/opposed.c`, `anyclipped`, darktable a42d70c8bc). The picture does not change: on five RAWs the sensor data after recovery is bit for bit what it was, clipped or not. Measured on the two of them with nothing clipped, recovery went from 34 ms to 5 ms on a 5 MP sRAW and from 17 ms to 6 ms on a 34 MP mosaic.
- **Profile starts folded in the Edit panel, and its header says what it is set to** (for example "DNG Standard · Basic"). It is set once per photo, so the sliders under it now show on opening. Open it with a click and it stays open. Everyone sees it folded once, whatever it was before.
- **The Lumix DC-S5D is treated as a DC-S5** for its default exposure and for matching Adobe camera
  profiles: the camera table and the Adobe camera names now come from RAWmakase v0.15.0 (`b77a5e37`,
  MIT; `data/cameras.toml`, `data/adobe-camera-names.toml`). The Fuji-ish film looks, B&W's chart,
  Color Grading's curves, the golden photos' lens baselines and the Shadows, Highlights, Whites and
  Blacks tables name the same release with the same values, and the camera table's script no longer
  counts a new alias as a changed exposure.
- **A slider dragged back to its default catches there.** Coming back within 3 pixels of the default, the knob holds it until the pointer is more than 4 pixels past, then catches up with the pointer by 12 pixels. A drag that starts at the default moves freely until it has been 5 pixels away. Holding Shift passes it, as it already makes the drag finer. Typed values, arrow keys, the wheel and a plain click on the track are as before, as are sliders whose default is at one end. On Exposure at the panel's usual width this catches within 0.20 stops and lets go past 0.26. The rule is RAWmakase's, with shorter distances for the shorter bar (PR 1761, `src/app/ui/widgets.rs`, commit `ef11cc55`).

### Fixed

- A DNG that says its distortion is already corrected, such as a panorama stitched in Lightroom, no longer has the lens profile's distortion applied a second time, including in saved edits; vignetting, colour fringing and the Distortion slider still work (RAWmakase `crates/rawmakase-model/src/dng.rs`, 63ff8c1ca and 6ed882c68).
- **A straightened or transformed photo no longer drifts towards its right edge.** With Rotate, Vertical, Horizontal, Aspect, Scale or an offset set, the geometry warp found each pixel by adding a step to the pixel before it, and the rounding added up along the row: by the right edge of a rotated 45 MP photo the picture sat 2 px from where masks and picked points placed it. Each pixel is now worked out from the start of its row, within 0.002 px. A photo with none of those set renders exactly as before.

## 26.52.2 — 2026-12-24

### Added

- Automatic lens correction knows three more lenses, from Lensfun's lens database of 2026-12-16: the Sigma 85mm F1.4 DG HSM Art (016), the 7Artisans 35mm f/2.0 II and the Pergear 35mm f/1.4; lateral CA and vignetting are now corrected on the Canon EF 28mm f/1.8 USM. No cameras were added. From Lensfun `data/db` @ `3e7ee6fb` (was `0fff48cc`), in `src-tauri/lensfun_db`.
- **Slider Keys: move a slider from the keyboard.** Turn it on with Shift+K or in Settings > General (it is off until you do, and remembered). Hold a slider's letter (E Exposure, C Contrast, H Highlights, S Shadows, W Whites, B Blacks, T Temp, G Tint, X Structure, L Clarity, D Dehaze, V Vibrance, A Saturation) and press the arrow keys, turn the mouse wheel or drag up and down on the photo: the slider's name and value show over the photo, Shift or Alt moves it by less, and letting go of the letter is one History step. With a mask selected in Masks, the mask's slider moves. Each letter can be changed under Settings > Controls. While it is on, those letters pressed alone no longer run their usual command (D, B, L, A, E, S, X and T keep it with Shift, Ctrl or Cmd held, or with Slider Keys off). Slider Keys is from RAWmakase 0.10.0 (a6c85666) and its drag on the photo from 0.14.0 (pull request 1609: d1a22d0f, 2584529c, a0b28bd3).
- Settings > General > Theme has a fourth choice, System: the app follows the operating system's light or dark setting, switching as the system does (Light when the system is light, Grey when it is dark). The default stays Grey, and nothing changes for anyone who does not pick it. The splash screen stays dark. After RapidRAW's System theme (`19552958d`, `af5158f6f`).

### Changed

- The new engine is now the only one the app runs: the "RAW engine" choice in Settings > Processing is gone, and so is the old engine. Pictures are unchanged (the two agreed to under 0.01 ΔE on every case measured). Typical edits render 5 to 30% faster at full size; the heaviest edits (a dozen colour and tone tools with masks) can take up to 8% longer, and up to 12% longer for the first moments after a change of tools while the app prepares a faster program for them.
- Photos edited with masks that also use Shadows, Highlights, Dehaze, Whites or Blacks render a little faster: the four tools now share one pass over the masks instead of making one each. The picture is the same, bit for bit.
- On Windows, the editor's GPU programs, which take about 14 to 17 seconds to prepare on a DirectX 12 graphics card (a second launch is no faster), are now prepared in the background while the app starts, instead of when the first photo is opened. A photo opened after that wait starts at once; one opened sooner waits only for what is left.

### Removed

- The old engine's colour calibration, HSL, hue, saturation and vibrance and black-and-white code is removed from the main shader, which the new engine's tools had replaced. Pictures are unchanged: the compiled program of every variant is identical.
- The old engine's curves code is removed from the main shader, which the new engine's curves had replaced. Pictures are unchanged: the compiled program of every variant is identical.
- The old hand-written processing path is gone: the app always edits through the engine. The `AG_ENGINE=classic` debug switch and the hand rules for Shadows and Highlights, Dehaze, Blacks and Whites are removed. Pictures are unchanged.
- The old engine's colour grading code is removed from the main shader, which the new engine's grading had replaced. Pictures are unchanged: the compiled program of every variant is identical.
- One more graphics-memory buffer the old processing path used for Shadows and Highlights, Dehaze, Blacks and Whites is no longer created. Pictures are unchanged.
- The old engine's Shadows, Highlights, Dehaze, Whites and Blacks code is removed from the main shader, which the new engine's tools had replaced. Pictures are unchanged: the compiled program of every variant is identical.
- The hand-written places in the main shader that the engine's tools fill are now plain markers, one named after each tool site. Pictures are unchanged: the compiled program of every variant is identical.
- The old engine's White Balance and Contrast/Highlights/Shadows code is removed from the main shader, which the new engine's tools had replaced. Pictures are unchanged: the compiled program of every variant is identical.
- Two graphics-memory buffers the old engine's shader read for black-and-white and colour grading are no longer created. Pictures are unchanged.

## 26.52.1 — 2026-12-21

### Added

- Linear masks have an Angle setting in the mask's properties, in degrees from -180 to 180 (0 is a sky filter: full effect at the top, fading down; positive turns it clockwise, as Straighten does). Typing or sliding a value turns the mask about its centre and keeps its width; a double-click squares it to the nearest 45 degrees. Holding Shift while drawing a linear mask or dragging its 100% or 0% handle snaps it to 45-degree steps, as in RAWmakase's gradient (`src/app/develop/tools/mask_gradient.rs`, 0552795c), which snaps to 90.
- Export has a Sharpen for choice under Resolution in Image Sizing: Off (the default), Screen, Matte or Glossy paper, each at a Low, Standard or High amount. The photo is sharpened once, after it is resized and before a border or watermark; paper follows the Resolution. It is kept with the export settings and in export presets, and the headless `export` command takes `--sharpen-for` and `--sharpen-amount`. An export with it Off is unchanged (RAWmakase `a5ed45fd`, `crates/rawmakase-model/src/model/output_sharpening.rs` and `crates/rawmakase-engine/src/develop/quality/detail.rs`).
- Settings > Processing has a new "RAW engine" choice: Classic (the default) or Argentum (preview). Argentum makes the picture with the new engine for the tools it has taken over so far (exposure and the tone sliders, white balance, curves, the colour tools, colour grading, dehaze and black and white), and the picture looks the same. Switching takes effect on the next render, with no restart.
- Export > Resize to Fit also offers Dimensions (a width and height box, either way round), Megapixels, Percentage and Print size (centimetres, at the Resolution), each with its own numbers. They are kept with the export settings and in export presets, batch export and the size estimate use them, and the headless `export` command takes `--fit dimensions:WxH`, `megapixels:N`, `percent:N` or `print:WxH` (cm). Long Edge, Short Edge, Width and Height, and presets saved before, work as they did (RAWmakase `6c24b086`, `crates/rawmakase-interop/src/export_settings/fit.rs`).

### Changed

- Opening a RAW needs about a third of the memory at its peak: the decode no longer makes three extra copies of the developed picture (rawler fork commit `4412445`, which takes the raw image by value and calibrates it in place). A 24 MP photo peaked at about 1.1 GB while opening and a 61 MP one at about 2.8 GB; they now peak at about 0.35 GB and 0.9 GB. Opening a folder of edited RAWs, preloading the next photo and exporting no longer ask the machine for the old amount. The pixels are identical.
- RAW decoding moves to dnglab's newer reader (commit `70760326`, rawler 0.8.0), the one RapidRAW 1.7.4 is built on. Most photos develop the same: on five test photos (two Canon EOS 5D Mark II, three Canon EOS R6 Mark III) the picture is bit for bit the same, except for a handful of edge pixels on the R6 Mark III, whose active sensor area is now read as 6984 x 4656 instead of 6982 x 4654 (mean colour difference 0.0001 to 0.0003 ΔE, at most 0.6 to 4.2 ΔE on a few pixels at the last row and the seams of the demosaic; size and crop unchanged). Colour changes on 41 cameras, which take dnglab's newer matrices, in old edits and new alike: 8 have a corrected main matrix (Adobe's, to four decimals; Canon EOS-1Ds, Sony ILCE-7M4, Pentax K-1 II, K-m and K10D, PowerShot SX710 HS, Olympus SP-565UZ and SP-570UZ) and 33 gain a second, tungsten matrix that mixes in below daylight (most Pentax, Canon EOS M200, Fujifilm X100VI and GFX100 II, Olympus Stylus 1). On the test photos the Sony ILCE-7M4 shifts by a mean 1.1 ΔE and the Pentax K-5 II s by 0.2. Newly read cameras: Canon EOS R6 V, EOS Ra, PowerShot SX20 IS and ELPH 180; Fujifilm X-A20; GoPro HERO5 to HERO11 Black (GPR files); Hasselblad CFV-50c, Lunar, Stellar and X2D II 100C; Kodak DCS520C; Leica (M, M10, M11, S, Q2 Mono, Q3, SL2-S, SL3, T, TL, X and D-Lux families); Nikon 1 J4 and S1, D1H, D810A, COOLPIX P7700 and the COOLSCAN IV ED and V ED film scanners; Olympus SH-3; OM System PEN; Panasonic DC-TZ300; Pentax K-01, K-30, K-50, K-500, K2000 and *ist DS2; Phase One IQ160 and P40+; Ricoh GR, GR II, GR III, GR IIIx and GR IV Monochrome; Samsung GX-1L, GX-1S and NX U; Sigma fp and fp L; Sinar eVolution 75; Sony ILME-FX2 and ILX-LR1. None of them could be tried here, so they are read as dnglab reads them. Sony M-size and S-size small RAWs now get their as-shot white balance applied after the gains already baked into the data (From RAWmakase `def9a7a5`). The development steps our edits depend on (the sensor-to-colour steps, the highlight and shadow rules) now live in Argentum's own engine, so every edit saved so far still develops the same.
- A Bayer RAW edited before 26.49.1 now gets RapidRAW 1.7.2's fix to the demosaic's green near black too, like photos edited since: flat deep shadows are no longer slightly too dark. The change is far below what the eye can see (CIEDE2000 under 0.01 on the test photos). Thumbnails are made again once.
- A float RAW (an HDR or panorama merge saved as a float DNG) edited before 26.50.1 now keeps its highlights as merged too, like photos edited since: they are no longer judged as clipped, rebuilt and neutralised. Thumbnails are made again once.
- A Bayer RAW edited before 26.47.3 now keeps the colour of very high ISO deep shadows too, like photos edited since: a pixel below black is pulled toward grey instead of each channel being clipped at zero, so the red and blue cast in noisy shadows is smaller. The change is far below what the eye can see on the test photos (CIEDE2000 under 0.05). Thumbnails are made again once.

### Fixed

- The Sony A7CR renders its ISO 50, 64 and 80 photos a stop darker, as Camera Raw does (its lowest native ISO is 100, as RAWmakase 0.14.0 has it; `data/cameras.toml` @ `4a711d53`, in `src-tauri/src/mods/dng_baseline.tsv`). Edits saved before follow it too.
- Apple RAW 9 (macOS) checks the size Core Image reports for a render before it makes the buffer for it: a size that is not a number, is empty, is over the usual pixel limit or does not fit in memory is refused with an error, where before the buffer size was worked out without checking.
- Images with a side longer than 16.7 million pixels no longer have their edge pixels read past the end of the image buffer by the geometry warp; a RAW file the frame reader cannot parse gives no frame instead of stopping the folder's metadata read; and a mask type written by hand in an edit file that is not one of the known types (such as "constructor") shows the circle icon instead of breaking the AI and Masks panels.
- Copying photos, moving them to another drive and making a virtual copy no longer follow a link that sits beside the photo under the name of a sidecar, EXIF cache, look file or XMP: copies are written only to names where nothing is, a sidecar or look file that is itself a link is refused with a message instead of being copied as the file it points to (a move on the same drive still renames the link), the sidecar of a super-resolution result is written whole-or-not-at-all, and "Refresh metadata" leaves a linked sidecar alone.
- A RAW file that states an impossible white level (far above what 16-bit data holds) no longer makes the app reserve gigabytes to look for clipped highlights, and a float image (EXR, float TIFF) whose decoded size is over the 3.2 GB decode budget is now refused with a message like any other image that is too large, instead of the app reserving that memory twice over.
- An edit file with out-of-range numbers can no longer crash or stall the app: an AI patch whose colour image is smaller than its mask, a curve with points past the end of the scale, and a liquify stroke with a point that is not a number or is very far away are handled. The AI patches of an edit are now decoded and laid down a few at a time instead of all at once, so any number of them renders within the decode memory budget (only a single patch larger than the budget is refused, with a message), relight shadows are limited to what fits that budget (a light past it is lit without its shadow), and a liquify stroke makes at most a million dabs.
- Images and offsets that a file or an edit declares are checked before they are used: a look image or a depth or normal map is judged by its header's size (against the usual decode budget) before it is decoded, and a RAW with a crafted chain of TIFF sub-directories is scanned for a bounded number of them.
- Enhance says why a photo could not be processed (not enough free memory for the enlargement, a model that failed) instead of only "the model could not process this image".
- The photo details read just before the app is closed are kept, so the next start does not read them again. (RapidRAW `cd2f3e85b`, `src-tauri/src/lib.rs`)
- A RAW exported with its metadata no longer gets its focal length written as its 35 mm equivalent: only the equivalent the camera recorded is written, and none when it recorded none. The Metadata panel still shows the focal length where there is no equivalent (RapidRAW e2381070f).
- Focus stacking keeps the frames it sets aside on disk in a new private folder with a random name, instead of one named after the process and the time in the shared temporary folder, so another user of the same computer can neither read the decoded photos nor plant files in it.
- A render that hits a GPU error now fails instead of handing back unfinished pixels: an export or a preview no longer writes tiles the GPU never finished (RapidRAW 7ad221218).
- Several inputs that come from a file or the internet are now bounded: a very long lens name in a photo, an EXIF block with thousands of tags to drop when exporting a JPEG, an edit's history with thousands of steps, the AI connector's reply (it now has a connection timeout and a size cap, and its image is decoded within the usual limits), and the community preset list (the number of presets, the size and the masks of each). A LUT path under the macOS automounter's `/net` folder is refused like a network path.
- A photo whose metadata is damaged on purpose can no longer make the app run out of memory or stall when the metadata is read or copied into an export. Metadata is read with little_exif 0.6.23 plus one fix (a chain of metadata directories that links back to itself is refused instead of being read for ever), taken from our copy of the library (`akhater/little_exif`, based on 0.6.23, commit `2d6d73a`) and proposed upstream (TechnikTobi/little_exif#108); at most 1,000 tags are copied from one metadata directory of a source into an export, where camera files hold under 40 (the rest are left out and the log says so).
- A LUT on a network or device path is refused in every spelling Windows reads as one (`\\host\share`, `//host/share`, `\\?\UNC\...`, `\??\UNC\...`, `\\.\...`), where before the `\??\` form got through. Presets that are imported, saved from the community page or listed in the community manifest no longer keep such a LUT, so a preview cannot reach out to a network share.
- A mask's feather from an edit file far beyond the slider (or not a number) no longer makes the blur run for hours or stop the app: it is held at ten times the slider's range, where edits within the range render exactly as before; and an edit with more than 32 masks drawn builds bitmaps only for the 32 the renderer reads, which also ends a failure on export of masks for edits with more.
- Stitching a panorama whose images do not line up (a near-degenerate match that would make a canvas of billions of pixels) now stops with a message instead of the app running out of memory.
- A sidecar larger than 1 GB, or an external `.xmp` larger than 16 MB, is treated as one that cannot be read instead of being read into memory whole, and a sidecar with thousands of top-level keys is no longer re-read key by key without limit, so a damaged or hostile file in a folder cannot stall or crash the app when the folder is opened.
- Updated the JSON library (serde_json 1.0.151 to 1.0.157), which fixes a stack overflow on deeply nested input in an edit file.
- Two photo moves started together can no longer land on each other: they now run one after the other. (RapidRAW `1d7c3f058`, `src-tauri/src/library/file_ops.rs`)
- A `settings.json` that starts with a byte-order mark (some Windows editors add one) is read as it is, instead of being taken for damaged and reset to the defaults (RapidRAW 6be43a5fd).
- Shake Reduction no longer leaves black rectangles on some photos: a value the model left slightly below zero in a dark area turned into an invalid pixel that later steps spread into blocks (RapidRAW ad1d9c3ed).
- Duplicating, renaming and copying a photo no longer follow a link that sits in its folder under the name of a sidecar, XMP, look file or backup: those files are written only where nothing is, a name that holds a link is passed over, and a sidecar or XMP that is itself a link is refused with a message instead of being copied. A sidecar that does not read is kept as `.bak` as a new file, replacing a link at that name rather than writing through it.
- Tethered captures no longer replace an earlier capture of the same name: the camera restarting its numbering now saves the new photo as `name_1`, `name_2`... (RapidRAW `92084821d`, `src-tauri/src/integrations/tethering.rs`)

## 26.51.1 — 2026-12-15

### Fixed

- Enhance > Denoise (BM3D) now checks that your computer has enough free memory before it starts, and says so with a clear message instead of slowing the computer down or closing the app on a very large photo. It also holds about a quarter less memory while it runs, with exactly the same result.
- Enhance (super resolution) now counts all the memory it really uses before it starts, so a large enlargement on a machine without enough free memory is refused with a clear message instead of slowing the computer down or closing the app. It also needs a third less memory while it blends the tiles, and the same result as before.
- Editing EXIF fields (lens, date and so on) in the Metadata panel now says which photos could not be saved instead of reporting success, and a photo whose original cannot be read (a drive that went offline) is left as it was instead of having its stored EXIF replaced by only the typed fields.
- Copying, moving, renaming, duplicating and deleting photos, and clearing the thumbnail cache or every edit file of a folder, no longer freeze the window while they run: the work happens off the interface thread, with the same result as before.
- HDR merge: each photo is released as soon as it has been prepared for the merge, instead of being kept alongside its prepared copy until the end, so merging several large photos needs far less memory. The merged picture is unchanged.
- Importing or loading a LUT, drawing a mask overlay and the automatic adjustments no longer freeze the window while they run: the work happens off the interface thread, with the same result as before.
- Panorama: loading the photos now takes two at a time instead of one per processor core, and keeps one fewer copy of each, so stitching a long row of large photos no longer runs a computer short of memory. The stitched picture is unchanged.
- A damaged look-picks file is no longer read as "no picks" and then overwritten by the next pick: it is kept aside as a `.bad` copy and the problem is reported. The picks file and the LUT library list are now saved whole or not at all.
- A crash in one background task no longer leaves later actions in the app failing until you restart it: thumbnails, AI tools, exports and tethering carry on after a worker hits an error.
- The camera profile on the photo you have open no longer stops applying after the app reads another photo that has no colour data of its own, for example while thumbnails load.
- Opening a folder of large edited RAW photos no longer asks for more memory than the computer has free: the thumbnail workers you set in Settings are now the most that run at once, and fewer run while free memory is short (never fewer than one). Thumbnails and their look are unchanged.

## 26.50.3 — 2026-12-13

### Added

- AI masks (Subject, Foreground, Sky, Depth, Quick Erase and the one-click selections) stay on their subject when the photo is rotated, flipped, straightened or reshaped by lens correction or perspective afterwards, and so do their subject boxes and Object clicks. The stored mask is never resampled: after a lens or perspective change it is read where that part of the photo was when it was found. AI masks in edits saved before this stay as they were. From RapidRAW 8fca73832 and 067526501 (`src-tauri/src/masks/anchor.rs`), without their live GPU retouching (`src-tauri/src/mods/bitmap_anchor.rs`, `src-tauri/src/mods/mask_anchor.rs`, `src/argentum/maskAnchor.ts`).
- Masks stay on what they were drawn on when the photo is rotated, flipped, straightened, cropped, or reshaped by lens correction or perspective afterwards: radial, gradient, brush and colour or luminance masks move with the picture, and their handles with them. Each mask keeps the geometry it was drawn under and is carried onto the new one through the photo's own pixels. A mask in an edit saved before this keeps its place on screen, so older edits render exactly as they did, until it is drawn or changed again. From RapidRAW 067526501 and 26dbfbaf9 (`src-tauri/src/masks/anchor.rs`), without their live GPU retouching (`src-tauri/src/mods/mask_anchor.rs`, `src-tauri/src/mods/geometry_point.rs`, `src/argentum/maskAnchor.ts`).
- Clone, Heal, Liquify, Retouch and Remove spots keep their strokes and source point on what they were drawn on when the photo is rotated, flipped, straightened or reshaped afterwards: their handles stay on the spot, a spot made again lands where it was, and a Liquify twirl keeps its direction on a flipped photo. Spots in edits saved before this stay as they were. From RapidRAW 067526501 (`src-tauri/src/masks/anchor.rs`, `anchored_definition` in `src-tauri/src/retouch/inpainting.rs`), without their live GPU retouching (`src-tauri/src/mods/mask_anchor.rs`, `src/argentum/maskAnchor.ts`).

### Changed

- Escape in the Crop tool now cancels instead of applying: it puts back the crop, aspect ratio, straighten, rotation, flips and perspective the photo had when Crop opened, as one Undo step, and leaves the tool. Enter or a double-click inside the crop still applies it. Lens corrections are left as they are. As in Lightroom (`src/argentum/cropCancel.ts`).
- Denoise joins the Enhance window as its first step: Denoise, Reduce shake, Restore and Enlarge run in that order, stated in the window, and save one new file (`photo_Denoised_Steadied_Restored_Upscaled_x2`). Denoise uses the same AI (NIND) and classic (BM3D) denoisers as before, on the photo as framed; on macOS, Apple RAW 9 is offered where the Denoise dialog offered it, and denoises as the RAW is developed, before the other steps. Denoise… in Edit > Detail and in the right-click menus open Enhance with Denoise ticked, and the separate Denoise dialog is gone. In AI-Free mode the Enhance button and menu item are back: Denoise works with BM3D (or Apple RAW 9) there, and Reduce shake, Restore and Enlarge are greyed with the reason (`src-tauri/src/mods/enhance_denoise.rs`, `src/argentum/SuperResolutionModal.tsx`).
- Reduce shake, Restore and Enlarge open from a new **Enhance…** button on the top bar, just left of the photo/grid switch: on an open photo it works on that photo, in the grid on every selected photo. The thumbnail right-click menu gains **Enhance N Images…** for the same. The Enhance section at the bottom of Edit > Detail is gone; Denoise… stays under Noise Reduction. Below 1200 px window width, Enhance, Before and Clipping show only their icons, with the name as a tooltip, and below 1024 px the thumbnail-size slider is shorter, so the folder path keeps its room and back/forward no longer run into undo/redo at 800 px (`src/argentum/modern/EnhanceButton.tsx`).
- **Fit view renders at the screen's own pixels.** On a high-DPI display (125%, 150%, 200%
  scaling) the editor's Fit view was rendered at one pixel per layout point and scaled up, which
  looked soft. High-DPI Rendering (Settings > Processing) is now on by default, as Lightroom and
  darktable render Fit. Settings files from earlier releases move to on once; turn it off there to
  go back to the lighter preview.
- **The camera table, Fuji-ish film looks, B&W's chart, Color Grading's curves, the Adobe camera
  names, the golden photos' lens baselines and the Shadows and Highlights rule name RAWmakase
  v0.13.0** (`53b11c69`, MIT), regenerated by their seven scripts. No value they take changed since
  the releases they named, so only their Source lines move and no photo renders differently. The
  rule's code (`rm_local_tone`) and Dehaze's (`rm_haze`) were read again at v0.13.0: changed there
  only for speed and for HDR, which Argentum's preview does not render.
- **The camera table, Fuji-ish film looks, B&W's chart, Color Grading's curves, the Adobe camera
  names, the golden photos' lens baselines and the Shadows and Highlights rule name RAWmakase
  v0.13.1** (`0552795c`, MIT), regenerated by their seven scripts. No value they take changed since
  v0.13.0, so only their Source lines move and no photo renders differently. The rule's code
  (`rm_local_tone`) and Dehaze's (`rm_haze`) were read again at v0.13.1: changed there only for
  speed.
- Shadows and Highlights respond faster when Exposure changes: the photo's tone map is now filtered on the GPU (about 4 ms instead of 30 ms on the reference laptop), on every GPU backend, with the CPU filter kept as the fallback and giving the same picture. The GPU program compiles in the background when the editor's pipelines are built, so no render waits for it (RAWmakase b7741a7d; `src-tauri/src/mods/local_laplacian_gpu.rs`).
- Edits without masks render faster: the editor's main shader is also built without its mask code, in the background, and used for every render that has no masks. That saves about a tenth of a 24 MP render on DirectX 12 and Vulkan, with the same pixels (RAWmakase b7741a7d; `src-tauri/src/mods/gpu_pipelines.rs`).
- **Folders' Add Folder is a `+` in the section's header, and Export… is pinned at the foot of
  the left column**, as in RAWmakase 0.13.1 (`f648038f`, `src/app/library/sidebar.rs` and
  `src/app/shell/workspace.rs`, MIT): the full-width "Add folder" row under the tree is gone,
  the Modern window's sections get 12 px between them and an empty section's note lines up with
  its title. Export… opens the Export tab.

### Fixed

- **An action made right after a change uses the change.** For a fraction of a second after a change, the photo's edit and its History were still waiting to be written. Duplicate, Create Virtual Copy, a collage and a batch Enhance started in that moment took the edit from before the change. Renaming, moving or deleting the photo in that moment could leave a stray edit file where the photo used to be (a deleted virtual copy could come back) or lose the photo's last History steps. These now write what is waiting first.
- **A save that does not finish no longer blocks file actions without a message.** Renaming, moving, copying, deleting and duplicating waited for it without end. After 30 seconds the action now stops with a message and changes nothing.
- Auto-Matched no longer turns a photo flat and washed out when its lens darkens the corners and the lens correction is on ([#638](https://github.com/akhater/Argentum/issues/638)). Its curve was matched between the whole RAW, corners still dark, and the camera's JPEG, corners already corrected, so it lifted and flattened the photo once the lens correction had brightened the corners too; a plain wall showed it most. The curve is now matched pixel for pixel on the photo lined up with its JPEG, with the lens shading the camera took out of the JPEG measured and set aside, and it runs from black to white, so a colour beyond the photo's darkest or brightest grey is no longer held flat. A photo already set to Auto-Matched keeps its curve until the rendering is picked again; Camera Look refits its Auto-Matched fallback on its own. A JPEG that cannot be lined up with the photo is matched as before (`src-tauri/engine/src/rm_camera_look/matched.rs`, on RAWmakase's `pairs.rs`; `src-tauri/src/mods/auto_matched.rs`).
- **Saturated colours no longer show as clipped when they are not.** The histogram, the clipping warnings (all channels and each one alone) and the white and black point views held from Exposure, Highlights, Shadows, Whites and Blacks judged the picture after its conversion to the screen's sRGB, so a saturated flower or a neon sign showed a channel blown or crushed that the edit had not touched. They now judge it in Melissa RGB (ProPhoto's primaries with the sRGB curve), as Lightroom does: a render with a clipping view on or the histogram showing runs its display chain once more on the same picture in ProPhoto, and the histogram is counted on the GPU as the photo renders, its 4 KB of counts read back in place of the whole frame. Black, white and a truly blown highlight still show as before, and the photo itself is unchanged. Ported from RAWmakase `9964cc43` (v0.13.0, #1526 and #1527, MIT: `crates/rawmakase-model/src/rendered.rs`, `crates/rawmakase-engine/src/develop/gpu/present.wgsl`), in `src-tauri/src/mods/judge.rs` and `src-tauri/src/shaders/modules.wgsl`.
- **A batch Enhance that fails on one photo tells which photos were saved.** The photos before the failing one were saved but the window only showed an error, and the photos after it were not processed. Every photo is now tried; the window stays open with how many were saved and which were not, and why, and the library shows the new files.
- **Saturated LED and stage light keeps its hue in new edits.** Where the camera's colour matrix
  put a colour outside even the ProPhoto gamut, the decode clipped each channel at zero, which
  turned purple and blue LEDs toward electric blue and amber toward yellow. Such a colour is now
  pulled toward grey along its own hue in ProPhoto, just far enough to fit. Follows RAWmakase
  `51416770` (`crates/rawmakase-model/src/camera_profiles/mod.rs`, `clamp_gamut_hue_preserving`,
  MIT). Every other colour, and highlights at or past the sensor's clip, are unchanged, and edits
  made before keep their look (rule mark `...-mask-tone-gamut`).
  Thumbnails of photos never opened are drawn again once, so they match the editor's colours.
- **A LUT export no longer measures its own test cube.** For an edit made under the latest rules, Blacks, Whites, Dehaze and Shadows/Highlights were measured on the cube the LUT is rendered on, not on a photo, so the LUT depended on what the cube happens to contain. These stages are now off in a LUT, which carries only what is the same for every photo: Blacks, Whites and Shadows/Highlights keep their per-pixel curves, and Dehaze has no effect in a LUT.
- **A mask's Shadows and Highlights follow Camera Raw's own curve in new edits.** Camera Raw
  applies a mask's ±25, ±50 and ±75 as about 0.32, 0.59 and 0.81 of ±100, where Argentum applied
  them in a straight line, so a mask's middle values did too little. Ported from RAWmakase
  `992eabdc` (`crates/rawmakase-engine/src/develop/masks/local.rs`, `mask_tone`, MIT), measured
  there against Lightroom Classic 16.0.1 on 13 photos. ±100 and 0 are unchanged, and edits made
  before keep their look (rule mark `...-fringe-mask-tone`).
- **A RAW's export no longer carries a comment made of hex digits.** When the camera had written
  a UserComment as a block of zero bytes (Canon) or spaces (Nikon), the exported file got a comment
  reading `0x0000...`. Such a value, an empty one and the `...` placeholder now write no comment;
  a typed comment is still written. (`src-tauri/src/exif_processing.rs`.)
- **In the editor, Export waits until the open photo has loaded**, so it never exports before
  the photo's edit is read (RAWmakase 0.13.1 `36effcf7`, `src/app/shell/workspace.rs`, MIT).
- A Sony RAW no longer has its vignetting corrected twice ([#638](https://github.com/akhater/Argentum/issues/638)). An E-mount body (ILCE, ZV-E, ILME) with Shading Compensation on Auto, its default, corrects the vignetting in the RAW's own data, and Lens Correction then added the lens profile's vignetting (or the camera's own table, where the profile has none) on top: the corners came out brighter than the camera's JPEG, by half a stop on an E PZ 16-50mm at 34 and 50 mm. The Sony reader now says which parts the camera corrected in the RAW, and for those files nothing corrects the vignetting again while the camera's built-in correction is on (where a Sony photo starts): the Vignetting row is greyed, as for a lens with no vignetting data, and distortion and colour fringing are corrected as before. A photo edited before keeps its look; Reset in Lens Correction gives it the new one. With the camera's built-in correction switched off, the profile corrects every part, as before (`src-tauri/engine/src/rm_lens_builtin/sony.rs`).
- The app could stop responding when a photo with Dehaze, Blacks, Whites or Shadows/Highlights was opened while many thumbnails were being made.

## 26.50.2 — 2026-12-09

### Added

- Reduce shake, in the Reduce Shake, Restore & Enlarge window (Edit > Details > Enhance): sharpens a photo blurred by handheld camera shake with an AI model, at the photo's own size, before Restore and an enlargement; saved as a new `_Steadied` file. The 38 MB model (FFTformer, fine-tuned on RealBlur-J by RapidRAW) downloads the first time it is used and is listed in Settings > AI Models. Harvested from RapidRAW 1.7.3 Shake Reduction (`src-tauri/src/ai/shake_reduction.rs` at `ed0b35bc2`, with `b4dd01980` and `43c642976`; `src-tauri/src/mods/rr_shake_reduction.rs`).

### Changed

- Blacks below 0 now darkens the deepest tones the way Lightroom does, in new edits: a black point that follows each photo's darkest level, from RAWmakase's measurements of Camera Raw 18.7. At −100 it used to darken the darkest tones by at most about half a stop; it now clears them to black as Camera Raw does. Measured on Camera Raw's two black ramps, the effect of −50 and −100 is now within 0.01 to 0.13 stops of Camera Raw's, from 0.3 to 1.3 stops before. Positive Blacks is unchanged, and photos edited before keep their Blacks. The held black point view (Ctrl while dragging Blacks) shows what it clears (`src-tauri/src/mods/blacks.rs`).
- Blacks below 0 now also follows how Camera Raw rolls a photo's brightest tones toward white before its Blacks reads them, in new edits: on a photo whose highlights reach its sensor's white, Blacks −100 darkens the bright tones as Camera Raw does. On Camera Raw's bright black ramp the effect of −100 is now within 0.04 stops of Camera Raw's, from 0.13 (`src-tauri/src/mods/blacks.rs`). Photos edited before keep their Blacks.
- The FlashRaw RAW decoder is updated from 0.1.1 to 0.7.0 (`ybouane/flashraw` `b5894040`, kept in `akhater/flashraw` as tag `pinned-b589404`). On the formats Argentum hands it (Canon CR3 and CR2, Fujifilm compressed RAF, Olympus ORF, Panasonic RW2 v8, Pentax PEF) its pixels are still identical to rawler's, so photos look exactly as before; Olympus ORF files unpack faster (`src-tauri/engine/src/flashraw.rs`).
- A mask's red overlay now hides only while you drag one of its sliders and comes back when you let go; moving a slider no longer turns the overlay off until you press O. O (Show Overlay) stays your own on/off switch (from RAWmakase `3fc76cae1`, `src/app/develop/tools/mask_tool.rs`; `src/argentum/maskOverlay.ts`).
- A photo that is only rated, flagged, colour-labelled or tagged, with no adjustment, mask, crop or look, now renders like an untouched photo, by the newest rendering rules. Before, giving a photo a star kept it on the rules of the release it was rated in. Photos with a real edit, on the photo itself or on one of its virtual copies, keep the look they were edited with. The thumbnails of those photos are drawn again once (`src-tauri/src/mods/highlight_rule.rs`).
- Whites above 0 now brightens the brightest tones the way Lightroom does, in new edits on RAW files: a stretch toward each photo's brightest level, from RAWmakase's measurements of Camera Raw 18.7. Below Camera Raw's highlight shoulder each tone takes Camera Raw's own lift; near white it takes the same share of the way to white that Camera Raw does, so nothing is pushed past white. At +100 it used to lift near-white tones by at most about half a stop; it now lifts them by up to about two stops, as Camera Raw does, and on Camera Raw's three white ramps the effect of +50 and +100 is within about 0.01 stops of Camera Raw's. Photos edited before keep their Whites, and negative Whites is unchanged. Presets, copied settings and synced settings of your own that set Whites above 0 render stronger on photos you edit from now on (`src-tauri/src/mods/whites.rs`).

### Fixed

- Exporting, renaming, moving, copying, deleting or batch-editing photos right after changing them now waits for the change to be saved, so the action no longer uses the older edit or leaves a stray edit file behind.
- Automatic lens correction is its own undo step: one Undo no longer also takes back a slider change made just before it.
- Community preset previews draw the presets' colour and luminance range masks, which came out empty there although the editor and exports applied them (`src-tauri/src/lib.rs`, `src-tauri/src/mask_generation.rs`; adapted from RapidRAW `26dbfbaf9`).
- An exported photo's EXIF user comment carries the character code the EXIF standard requires (ASCII, or Unicode for any other text), so other apps read it instead of dropping or garbling it (`src-tauri/src/exif_processing.rs`; RapidRAW `797cf5421`).
- Adding a part to an inverted mask now acts on the mask as it is shown: Add grows the selection on screen instead of shrinking it, and Subtract and Intersect act on what you see too. Masks saved before render as they did (from RAWmakase `5d0dbd4f4`, `crates/rawmakase-model/src/model/masks.rs`; `src/argentum/maskPartAsShown.ts`).
- Typing a long tag in the context menu's Tagging submenu no longer closes the menu and loses the tag: a scroll inside the menu leaves it open, and long tags wrap inside it (`src/context/ContextMenuContext.tsx`, `src/context/TaggingSubMenu.tsx`; RapidRAW `af8431bde`).
- A LUT swatch in the Looks panel is no longer replaced by an older file's, one preset swatch that fails no longer stops the others, and preset swatches are freed when the panel closes.
- In new edits, the manual Chromatic Aberration sliders shift red and blue by fractions of a pixel: small settings that did nothing now take effect, and larger ones no longer move fringes in whole-pixel steps. Edits made before keep their look (new rule mark `...-white-roll-fringe`; `src-tauri/src/shaders/shader.wgsl`, `src-tauri/src/mods/highlight_rule.rs`; from RapidRAW `68504f7f8`).
- An export from a RAW keeps its ModifyDate, OffsetTime, SubSecTime and SubSecTimeDigitized EXIF tags, which it dropped while keeping the capture date (`src-tauri/src/exif_processing.rs`; RapidRAW `98580422e`).
- Settings reports a failed cache, sidecar or layout reset with a plain reason instead of the raw error text.
- Pressing Escape while recording a keyboard shortcut in Settings cancels the recording and keeps the shortcut, instead of erasing it, and the Escape no longer reaches the rest of the app. To unassign a shortcut, use the clear button that appears beside it on hover; once cleared, the same button puts back its default (`src/components/panel/SettingsPanel.tsx`; RapidRAW `99cd77845`).
- On Sony bodies with interchangeable lenses and the RX1 series, the camera's own distortion correction, used when no lens profile corrects distortion, is now framed the way Lightroom frames the Adobe profile it stands in for, in new edits: a barrel correction zooms out until the edge touches instead of never zooming out, so the photo is up to about 6% wider. Compacts keep the camera's framing, and photos edited before keep theirs (from RAWmakase `e5279390f`, `crates/rawmakase-model/src/lens/lcp.rs` and `optics/mod.rs`; `src-tauri/engine/src/rm_lens_builtin.rs`).

### Removed

- The one-click quick tag buttons in the Metadata panel and the right-click Tagging menu are gone, since their list could no longer be edited; typing tags by hand works as before and tags already on your photos are kept.

## 26.50.1 — 2026-12-08

### Added

- `sessions.log`, beside `app.log`, records when the editor starts and each step on the way out: close requested, window destroyed, exit requested, exited. When the window disappears without a word, the next launch says in `app.log` that the last session never exited, and the previous session's log is kept as `app.previous.log` instead of being emptied.
- The next photo, in the direction you are going, is decoded while you look at the open one, so the arrow key opens it straight from memory. One photo only, on half the cores, and only when it fits the Decoded Image Cache beside what it holds and free memory covers the decode: it never pushes out a photo you opened. Adapted from RapidRAW `9aae4523` (`src-tauri/src/image_preload.rs`, `src/hooks/useImagePreloader.ts`).

### Changed

- Moving an edit slider no longer re-renders the app's top-level component on every step.
- **Dehaze** in new edits is RAWmakase's haze model (v0.12.0 @ `0170c9c9`, MIT; `crates/rawmakase-engine/src/develop/scene_tone/haze.rs` and `gpu/develop.wgsl`, from `a42d327a`): the photo's airlight and haze density are measured once by the dark channel on a 512 px copy, then removed (positive) or added (negative) per pixel with tables fitted to Camera Raw 18.7, after Shadows and Highlights as Camera Raw orders them. On RAWmakase's Camera Raw 18.7 probe scenes, the mean error of Dehaze ±40's effect falls from 0.25 EV to 0.04 EV. Edits saved before keep the earlier Dehaze exactly; the photo's sidecar records which it renders with. The shader matches its CPU twin (`src-tauri/engine/src/rm_haze.rs`) to under 0.0001 ΔE00 (99th percentile) on five test RAWs, and RAWmakase's own haze tests pass on the twin.

### Fixed

- Holding Ctrl (Cmd on macOS) while dragging the Parametric Curve's Highlights or Shadows slider, or Negative Conversion's Exposure, no longer blanks the picture to the clipping view: each Basic tone slider now declares its view instead of being found by its label (`src/argentum/thresholdSliders.ts`, `src/components/ui/Slider.tsx`).
- A cut-off tone-slider label keeps its full-text tooltip: the hold-key hint is on the label's box and no longer replaces or removes it (`src/argentum/useThresholdPreview.ts`).
- The clipping view no longer stays up after a pen or touch drag the system cancels, and letting go no longer turns off a before/after view switched on during the hold (`src/argentum/useThresholdPreview.ts`).
- The compatibility test that holds stored edits to their render now renders each stored edit by the rule its sidecar names, as the app does, and records that rule's Shadows and Highlights fit and DNG Standard exposure offset. Before, every stored edit was checked under today's rule, so a change to how an older edit renders could pass unnoticed. The fixtures of 26.48.1 to 26.49.4 now carry the rule mark those releases wrote (`src-tauri/src/mods/compat_snapshot.rs`).
- In Crop, Enter on a focused dropdown (the lens maker or model) opens it or picks the option, and no longer applies the crop and leaves the tool (`src/components/ui/Dropdown.tsx`, `src/argentum/keyOwner.ts`).
- The Ctrl double-click that resets the crop uses the same double-click time as the double-click that applies it (`src/argentum/cropFinish.ts`).
- Dragging an AI depth mask's range, or redrawing a soft AI sky mask, at preview size is fast again: the edge smoothing added for AI masks covered nearly every pixel of such a mask on one thread, and now runs its rows in parallel (`src-tauri/src/mask_generation.rs`).
- While a slider moves, the editor no longer reads the photo's sidecar from disk several times for every preview, and a virus scanner or a sync client holding that file for a moment no longer stalls the preview. The file is read again once it changes (`src-tauri/src/mods/highlight_rule.rs`).
- Saving an edit while a virus scanner or a sync client held its sidecar for a moment could drop the mark that keeps the edit's look, so the photo went back to the oldest highlight, Shadows and Highlights and exposure rules for good. The save now waits the hold out, as writing the file already did, and fails rather than write the edit without its mark (`src-tauri/src/mods/highlight_rule.rs`).
- A float RAW (an HDR or panorama merge saved as a float DNG) edited before 26.49.3 renders again as it did when it was edited: leaving a float RAW's highlights as merged (RapidRAW `3bb441705`) now applies only to photos with no edit yet and to edits made from this release on. A float RAW edited in 26.49.3 or 26.49.4 takes the older look too, since its edit carries no mark that tells it apart. Thumbnails are made again once (`src-tauri/src/mods/decode.rs`).
- Looks > Save > As LUT file no longer leaves the Export panel on CUBE for the rest of the session when the LUT save is abandoned: the next visit opens on the format from before (`src/argentum/exportSession.ts`).
- An export no longer copies the source file's own colour profile, XMP, IPTC or Photoshop blocks out of its EXIF. A TIFF exported from an Adobe RGB TIFF carries the sRGB profile its pixels are in, and with Remove GPS on, the location in a source TIFF's XMP is no longer written (`src-tauri/src/mods/export_metadata.rs`).
- A camera's MakerNote, whose offsets point into the original file, and the TIFF layout tags RapidRAW skips (subfile type, fill order, thresholding, colour map, interoperability pointer) are no longer copied into exports (`src-tauri/src/mods/export_metadata.rs`).
- When a rating, flag, colour label or tag cannot be saved to a photo, Argentum now says so and how many photos were affected, instead of acting as if it was saved.
- The preview, thumbnails and export could freeze until a restart after pasting or resetting edits on more photos than the computer has cores, then opening a photo or exporting: the thumbnail jobs filled every worker of the shared thread pool while waiting for the GPU, and the render holding the GPU handed its own CPU work (the upload conversion, the Shadows and Highlights fit, the Capture sharpening measure) to that same pool. That work now runs on a pool of its own that never waits for the GPU.
- When a photo's edit file can't be read for a moment, exports and thumbnails no longer render it with an older look: the export reports the photo as failed and the thumbnail is made later.
- A photo whose lens name matches another maker's lens exactly now gets its own maker's lens profile for distortion and vignetting correction.
- Switching to another photo right after pointing at a look no longer leaves the new photo showing the previous photo's edit.
- A film LUT or Camera Look put on within half a second of a slider change is its own Undo step: one Undo takes off the look and keeps the slider change (`src/argentum/looks/LooksPanel.tsx`; RapidRAW `caeb9940`).
- Removing a LUT and importing another file of the same name shows the new file's swatch, not the old one's (`src/argentum/looks/lutSwatches.ts`; RapidRAW `34781a58b`).
- Rating, flagging, labelling, tagging and saving an edit no longer freeze the window while a slow or unresponsive drive is writing.
- Opening a photo edited in a newer version of Argentum and saving it in an older one (a new rating is enough) no longer removes the mark that keeps the edit's look, so back in the newer version the photo renders as it was edited. The older version still shows it with its oldest rules (`src-tauri/src/mods/highlight_rule.rs`).
- On the OpenGL processing backend, a GPU job that held the graphics context for more than a second (the first shader compile after launch, a long render's wait) made any other thread that wanted it panic: wgpu gives up after 1 s on Windows and 6 s on Linux. A thumbnail or histogram then stopped working, and the crash log recorded "Could not lock adapter context". Every GPU user now takes its turn on OpenGL and waits for as long as it takes; Vulkan, DirectX 12 and Metal are unchanged.
- On the OpenGL processing backend, switching photo, re-decoding a RAW or clearing the image caches while an export or a histogram read the GPU could still crash with "Could not lock adapter context": freeing the preview's GPU image skipped the turn every other GPU user takes. It now waits for its turn too, and a 16-bit export gives the turn back as soon as its pixels are read back, so the preview no longer waits out the conversion. Vulkan, DirectX 12 and Metal are unchanged.
- A damaged photo next to the open one can no longer close the app while it is being loaded ahead of time.
- A photo given by a relative path on the command line, or to a second launch while Argentum is open, opens from the folder the command was typed in; an external edit's output path is resolved the same way (RapidRAW `e6289a0c`, `src-tauri/src/launch_request.rs`).
- On Linux with a decimal-comma locale (German, French and others), the AI sky, subject, face and text masks no longer break: numbers are read in the C locale while the rest of the language settings stay (RapidRAW `fd48c2dc`, `src-tauri/src/lib.rs`).
- AI masks no longer look jagged in the preview: at a preview size, a mask's edge pixels average the area they cover. Export from the dialog is unchanged; thumbnails are made again once (RapidRAW `b6365892b`, `src-tauri/src/mask_generation.rs`).
- Sorting by file name reads the digits in a name as numbers, so IMG_2 comes before IMG_10 (RapidRAW `9d3f0d1e`, `src/hooks/useSortedLibrary.ts`).
- Pressing Enter in a field that leaves itself on Enter, such as an export size or a slider's number, no longer also opens the selected photo (RapidRAW `44790ff32`, `src/hooks/useKeyboardShortcuts.ts`).
- On macOS a Ctrl+click on the photo, a library thumbnail, the filmstrip or a colour wheel no longer opens the right-click menu: it pans, selects or drags as on other systems (RapidRAW `5a7836cc3` and `4e17e94d6`, `src/hooks/useCtrlClickMenuGuard.ts`).
- A dropdown's list is no longer cut off by the scrolling panel it sits in, and opens upwards when there is no room below (RapidRAW `b6365892b`, `src/components/ui/Dropdown.tsx`).
- A virtual copy of a RAW now gets a new thumbnail when "Always decode RAW thumbnails" or the RAW tone mapper changes, as its photo does, and no longer when the non-RAW tone mapper changes (RapidRAW `49beb4314`, `src-tauri/src/file_management.rs`).
- When an open photo's edit rule changed during a session (its edit reset to nothing, then edited again), AI masks, the Crop view and the preview could keep using the picture warped under the old rule. The rule is now part of those caches' keys (`src-tauri/src/mods/cache_key.rs`).
- Choosing Camera Look again after resetting an older edit no longer reuses the look fitted over the older exposure offset for the twelve cameras RAWmakase 0.12.0 moved (`src-tauri/src/mods/camera_look.rs`).
- With the Super Resolution window open, the rating, flag, arrow, Delete and Escape shortcuts no longer act on the photos behind it (`src/argentum/SuperResolutionModal.tsx`).
- A thumbnail that failed with an internal error no longer stops its thumbnail worker for the rest of the session, and that photo can get its thumbnail again without a restart. After an internal error in the preview, the export size estimate keeps working and Clear Image Caches still empties the preview cache.
- Dragging or resizing the window no longer starts a thread for every move event: one thread refreshes the screen's colour conversion and redraws, with the window's latest position. On the OpenGL backend, where each refresh waits its turn at the GPU, a long drag during thumbnail generation or an export used to leave hundreds of threads queued.
- The session log now records a clean exit only after every background helper has stopped, so a hang while quitting is reported on the next launch.

## 26.49.4 — 2026-12-06

### Added

- **Double-click inside the crop, or press Enter, to apply it and leave the Crop tool**, as in Lightroom; Escape still does the same. A double-click on a handle or a side, after a drag, with Ctrl or another modifier, or while the Straighten ruler is drawing does nothing, and Enter in a text box of the Crop panel stays that box's. The double-click rule is RAWmakase's (v0.12.0, #1530, `7379a246`, `src/app/develop/tools/crop_drag.rs` `CropClicks`, MIT), in `src/argentum/cropFinish.ts`, which also holds the one action all three share.
- Automatic lens correction knows nine more lenses and five more cameras, from Lensfun's lens database of 2026-12-03: the OM System M.Zuiko 40-150mm R, 75-300mm II and 14-42mm EZ, Nikkor Z 24mm f/1.8 S and Z 24-70mm f/2.8 S II, Nikon AF VR 80-400mm D (full frame), Tamron 70-300mm Di III RXD (Nikon Z and Sony E), Fujifilm GF63mm F2.8, the Super-Multi-Coated Takumar 28mm f/3.5, and the Fujifilm X-T6, Nikon Z70, Sigma FP2, Leica Q3 43 Monochrom and Sony HX200V. Lateral CA and vignetting are now corrected on the Canon EF 17-40mm f/4L and lateral CA on the smc Pentax-DA 21mm Limited; the Sigma 17-40mm F1.8 Art's vignetting is remeasured. From Lensfun `data/db` @ `0fff48cc` (was `43f9e001`), in `src-tauri/lensfun_db`, now written by `scripts/lensfun-db.mjs`.
- **The held clipping view works on Exposure, Highlights and Shadows too**, not only Whites and Blacks: hold Ctrl (Cmd on macOS) while dragging Exposure or Highlights and the picture goes black with only the blown channels lit; while dragging Shadows it goes white with only the crushed channels taken out. Which slider shows which view is RAWmakase's mapping, as in Lightroom (v0.12.0, #1515, `3e92b2af`, `src/app/develop/clipping.rs` `threshold_side`, MIT), kept in one table, `src/argentum/thresholdSliders.ts`. The views still judge the picture on screen in sRGB, as the clipping button does; RAWmakase judges in Melissa RGB from a second render that ends in ProPhoto. The held key now has one definition, shared with the sharpening masks' (`src/argentum/heldViewKey.ts`), and a slider is now matched by its whole label, so a heading that only contains the word no longer counts.

### Changed

- Photos with no edit yet from twelve camera bodies open at Camera Raw's exposure, as RAWmakase 0.12.0 rechecked it: Sony A7 V, Nikon D500, D5600, D850 and Z 7, Olympus PEN-F, Pentax K-70, Sony RX100 VII, Canon PowerShot G5 X Mark II, and Fujifilm X-H2, X-T30 II and X100VI (between -0.15 and +0.2 EV). Nikon bodies missing from the camera table follow their make's median, +0.05 EV. The Fuji-ish looks keep their brightness on the X-T30 II and X100VI. Edits saved before keep their exposure. From RAWmakase `data/cameras.toml` and `crates/rawmakase-model/src/camera_profiles/film_looks.rs` @ `0170c9c9` (v0.12.0; `0ac36b7d`, `d67b5602`), in `src-tauri/src/mods/dng_baseline.tsv` and `src-tauri/engine/src/rm_film_looks.tsv`.
- **Highlights −100 on bright and clipped skies** in new edits follows Camera Raw more closely: Shadows and Highlights now read RAWmakase v0.12.0's refit of its first ensemble (`crates/rawmakase-engine/src/develop/local_tone_rule_data.rs` @ `0170c9c9`, from `01ba9a5d`, MIT), which no longer darkens such skies 0.2–0.7 EV more than Camera Raw. The rule's code is unchanged. Edits saved before keep v0.11.0's weights and look exactly as they did. On five test RAWs, the new weights moved renders at Highlights −100 by a mean CIEDE2000 of 0.12–0.27 (p99 under 1), and at Shadows +100 by 0.13–0.36.

### Fixed

- A photo replaced by another file at the same path (an overwritten RAW, a re-export under the same name) kept the first file's DNG Standard exposure offset and, with a Fuji-ish look, its body's offset and colour correction, until the app restarted. They are now read again whenever the file changes, and memory holds them for the last 256 photos only.
- A download that failed for any reason (a proxy's or antivirus' certificate, a timeout, a network that refuses HTTP/2) said "No internet connection." Only a network that cannot be reached says that now; any other failure says its cause, such as "invalid peer certificate" or "operation timed out". AI model downloads now report that cause too, and the Looks panel and the AI effects log the full error.

## 26.49.3 — 2026-12-05

### Fixed

- A command-line export with an edit for every photo (`--adjustments`) now makes that edit's AI masks and Lens Blur, Fog and Relight maps for each photo. Before, a Sky or Subject mask kept the outline found on the photo the edit was made on, and an effect used that photo's depth map, or none at all. A mask that finds nothing, or an effect whose models are not downloaded, is named in a warning and the rest of the edit still applies. Ported from RapidRAW `d01150362` (`src-tauri/src/ai_jobs.rs`, `src-tauri/src/export_processing.rs`).
- The Crop view showed lens vignetting correction at 40% (80% for JPEGs) of its strength, so the photo seemed to get it twice when you returned to editing. Crop now shows the same correction as the editor and the export ([#529](https://github.com/akhater/Argentum/issues/529)). The same damping was removed in RapidRAW `f9d95eaa7` (`src-tauri/src/lib.rs`).
- On Windows, a screen connected at the moment the editor reads the display setup no longer makes that read fail: it is asked again with the new screen count (up to three times). Before, the failed read counted the screen as not colour-managed by Windows, so with Windows HDR or Auto colour management on, the preview could be converted twice until the next check a second later. Ported from RAWmakase `4749c20b` (`src/platform/display.rs`).
- A preset, Paste Adjustments, Auto or Reset made just after a click joined that click's undo step, so one Undo took back both. Each is now its own step. Ported from RapidRAW `caeb9940` (`src/hooks/useEditorActions.ts`, `src/components/panel/right/ControlsPanel.tsx`).
- Opening Crop for the first time on a photo with a saved crop, or after an undo or rotation outside Crop, refit the crop and could lose it (an off-centre crop became the full frame). Crop now opens on the crop as saved. Ported from RapidRAW `0641b671` (`src/components/panel/Editor.tsx`).
- Show Original dropped guided perspective, so the frame jumped while the original showed. It now keeps it. Ported from RapidRAW `ad0b36370` (`src/hooks/useEditorActions.ts`).
- With Clone, Heal, Liquify or Retouch active, Shift-drag drew the straighten line and Ctrl double-click reset the crop. Shift and Ctrl now stay with the stroke, as with the brush. Ported from RapidRAW `19427777f` (`src/components/panel/Editor.tsx`).
- A preview finishing just after a photo loaded could leave AI patches and AI mask images out of later previews. Ported from RapidRAW `8e84c0aa3` (`src/utils/backendPayload.ts`).
- Exports and the library are more accurate. Exporting from a TIFF (including our own panoramas, HDR merges, focus stacks and scans) now keeps the photo's EXIF; a LUT removed and then imported again under the same name renders as the new one; an export watermark whose name does not match its format (a PNG named .jpg) no longer fails the export; and a photo whose only edit is Lens Blur, Relight or Fog shows as edited. Ported from RapidRAW `7d29a368` (`src-tauri/src/exif_processing.rs`), `34781a58b` (`src-tauri/src/adjustments/lut_processing.rs`), `8e84c0aa3` (`src-tauri/src/export/watermark.rs`) and `ba6b18715` (`src-tauri/src/image_processing.rs`).
- Float RAWs and DNG lens corrections render more faithfully. A float RAW or DNG (an HDR or panorama merge saved by another app) no longer has its bright areas treated as clipped highlights and neutralised; and a DNG's vignetting correction now follows Camera Raw: every FixVignetteRadial before the warp applies (phones and drones write theirs in OpcodeList3), several multiply, one Camera Raw ignores is left out without dropping the distortion correction, and the iPhones and iPad Pros Camera Raw limits get its 2.5 corner gain. Ported from RapidRAW `3bb441705` (`src-tauri/src/decode/raw_processing.rs`) and RAWmakase `27755d3b` (`crates/rawmakase-model/src/dng.rs`).
- Fewer hangs and lost saves. Asking for thumbnails of more than 500 photos at once no longer stops thumbnails for good; a preview render that fails badly no longer stops the editor updating until a restart; HDR, panorama, focus stack, collage and other generated files now save on macOS network shares and exFAT drives that refuse a full flush; and opening a photo no longer freezes the window while a slow or sleeping drive answers. Ported from RapidRAW `9036822f` (`src-tauri/src/library/thumbnails.rs`), `cc480a4e2` (`src-tauri/src/lib.rs`), `9be11cd8c` and `707a78d67` (`src-tauri/src/file_management.rs`).
- HDR merges and merge windows are more reliable. A photo without an exposure time but with a shutter speed value (APEX) no longer gets wrong HDR exposure ratios, and one over a second no longer crashes the merge; closing the Panorama, HDR or Focus Stack window without saving now frees the merged image instead of keeping it in memory, including one that finishes after the window closed; a merge from a photo whose name is not valid Unicode keeps that name instead of "hdr", "collage" or "panorama"; and a command-line export of a JPEG XL source can read it. Ported from RapidRAW `8e84c0aa3` (`src-tauri/src/metadata/exif_processing.rs`), `5e7882fe7` (`src-tauri/src/merge/panorama/mod.rs`, `src-tauri/src/merge/mod.rs`, `src/store/useUIStore.ts`), `3bb441705` (`src-tauri/src/merge/mod.rs`) and `d01150362` (`src-tauri/src/lib.rs`).
- HEIC photos: on macOS a HEIC with transparency now opens (composited over black) instead of being refused as undecodable, and a HEIC image that needs a feature Argentum does not read is refused with a clear message instead of being shown wrongly. Ported from RAWmakase `c084fa2a` (`crates/rawmakase-decode/src/raster/heic/imageio.rs`) and `4cb05966` (`crates/rawmakase-interop/src/isobmff.rs`).
- Back in the Library after editing a photo with a mask selected, Delete removed that mask instead of deleting the selected files. Delete now removes a mask only in the editor. Ported from RapidRAW `8e84c0aa3` (`src/hooks/useKeyboardShortcuts.ts`).
- Enter or Escape in a slider's typed value, or in Crop's custom W/H boxes, also reached the app's shortcuts: Escape deselected the mask, left Crop or left the editor, and Enter applied the crop. Those keys now stay in the box. Ported from RapidRAW `442a9227` (`src/components/ui/Slider.tsx`, `src/components/panel/right/CropPanel.tsx`).
- Escape in the Library switched the hidden right panel away from Crop instead of doing the Library's own Escape. Ported from RapidRAW `8e84c0aa3` (`src/hooks/useKeyboardShortcuts.ts`).
- Escape during a thumbnail drag cancelled the drag and also left the folder or the editor. It now only cancels the drag. Ported from RapidRAW `8e84c0aa3` (`src/App.tsx`).
- Escape closing a context menu also deselected the mask, left Crop or left the editor. It now only closes the menu. Ported from RapidRAW `8e84c0aa3` (`src/context/ContextMenuContext.tsx`).
- New edits crop a lens correction exactly: barrel corrections are no longer zoomed in further than needed, and mustache-shaped profiles no longer leave thin black slivers at the edges. The Distortion slider now bends the lens-corrected picture instead of the uncorrected one. Existing edits keep their framing and pixels. From RapidRAW `f9d95eaa7` (`src-tauri/src/image_processing.rs`: `compute_auto_crop_scale`, `WarpModel::radial_factor`).
- Typing a colour in the Collage background box painted the collage black until the colour was complete, and a save in that moment saved it black. The collage now keeps its last whole colour. Ported from RapidRAW `94cb4f5b6` (`src/components/modals/CollageModal.tsx`).
- With file names shown Always, grid file names were white on a light strip, invisible on the Light theme. They now take the theme's text colour. Ported from RapidRAW `aba77a549` (`src/components/panel/library/LibraryItems.tsx`).
- An expanded folder with no subfolders showed the open-folder icon. Ported from RapidRAW `b407d3482` (`src/components/panel/right/FolderTree.tsx`).
- A folder still loading, or with no photos, said "No images found that match your filter". A loading folder now shows an empty grid and an empty folder says so. Ported from RapidRAW `8e84c0aa3` (`src/components/panel/MainLibrary.tsx`).
- Shortcuts acted on the photos behind the HDR, Focus Stack and Configure Preset dialogs, for example rating them. Every dialog now holds the shortcuts while open. Ported from RapidRAW `8e84c0aa3` (`src/hooks/useKeyboardShortcuts.ts`).
- Ctrl and "+" did not zoom in on US and German keyboard layouts, and zoomed out on Nordic ones. Ported from RapidRAW `8e84c0aa3` (`src/utils/keyboardUtils.ts`).
- Switching away from the Export tab and back reset its settings to the last-used preset, losing changes not yet exported. Ported from RapidRAW `8e84c0aa3` (`src/hooks/useExportSettings.ts`).
- Two changes to a mask's adjustments made before the panel redrew, such as a slider move and a section's eye toggle, kept only the second. Both now apply. Ported from RapidRAW `f3e9fe4f1` (`src/components/panel/right/MasksPanel.tsx`).
- The Mask Adjustments sections were squeezed into the space left in the Masks panel and ran over its bottom padding. They now take the room they need. Ported from RapidRAW `b6365892b` (`src/components/panel/right/MasksPanel.tsx`).
- Escape could not deselect a single Clone, Heal, Liquify or Retouch spot: the panel selected the spot again at once. One Escape now deselects it. Ported from RapidRAW `1a5326422` (`src/components/panel/right/AIPanel.tsx`).
- On a rotated, straightened or warped photo, a Clone or Heal spot took its pixels a few pixels away from the source its line pointed to. Ported from RapidRAW `19427777f` (`src-tauri/src/inpainting.rs`).
- Zoomed in, a small radial or linear mask snapped back to its default size, brush strokes kept too few points and drags needed a long pull to start: the canvas's thresholds grew with the zoom. They are now distances on screen. Ported from RapidRAW `dc4032588` (`src/components/panel/editor/ImageCanvas.tsx`).
- A Crop view preview still rendering when the next photo opened could show under the new photo's crop frame. It is now shown only for the photo still open. Ported from RapidRAW `346a49eab` (`src/hooks/useImageProcessing.ts`).
- A photo opened from the edit cache whose full image then failed to load marked the editor ready even when another photo had been opened since, and a cancelled load left the photo never ready. Ported from RapidRAW `8e84c0aa3` (`src/hooks/useAppNavigation.ts`).
- Changing folder kept the medium-size thumbnails of every folder visited before. Ported from RapidRAW `346a49eab` (`src/hooks/useAppNavigation.ts`).
- The Crop view kept showing a preview made at the old size after the editor preview resolution changed. Ported from RapidRAW `346a49eab` (`src-tauri/src/lib.rs`).
- Changing the tone-mapper override or "always decode RAW thumbnails" kept showing thumbnails made with the old setting. Thumbnails made with both settings at their defaults stay cached. Ported from RapidRAW `49beb4314` (`src-tauri/src/file_management.rs`).
- A Deflate-compressed floating-point DNG stored without a predictor, or in strips, no longer crashes the decode, and a damaged one fails with an error instead of a crash. Our rawler fork follows dnglab `e8f03dbac` (`rawler/src/decompressors/deflate.rs`, `rawler/src/decoders/mod.rs`) in fork commit `4b9df773`.
- Saving edits is safer when several things write a photo's edit file at once. Copying the photo's EXIF into its edit file (on open, and when denoise, panorama, focus stacking, super resolution or negative conversion make a new file) and shortening over-long EXIF values now wait for a rating or edit being saved at that moment instead of overwriting it; one crash while removing an emptied edit or making a virtual copy no longer makes every later save fail; a missing XMP is created whole or not at all; the EXIF folder cache is written atomically; and Reset returns only once every edit is reset. Ported from RapidRAW `922fb9018` (`src-tauri/src/exif_processing.rs`) and `ad1dc9b96` (`src-tauri/src/metadata/sidecar.rs`, `src-tauri/src/metadata/xmp.rs`, `src-tauri/src/library/sidecars.rs`).
- Tooltips showed while a mouse button was held over a control, stayed up after a click on a control that handles its own press, and a long one ran on one line past the window's edge. They now wait for the buttons to be up, close on any press, and wrap. Ported from RapidRAW `8e84c0aa3` (`src/components/ui/GlobalTooltip.tsx`).
- A section title, dropdown choice or slider label too long for its row wrapped onto several lines and squeezed the controls beside it. It now ends in an ellipsis, and a cut slider label shows its full text as a tooltip. Ported from RapidRAW `8e84c0aa3` (`src/components/ui/CollapsibleSection.tsx`, `src/components/ui/Dropdown.tsx`, `src/components/ui/Slider.tsx`).
- A slider removed while it was being dragged, for example by switching tab, left the editor in its dragging state after the button came up. Ported from RapidRAW `346a49eab` (`src/components/ui/Slider.tsx`).
- The "Copied" and "Pasted" badges could stay up while thumbnails were loading. Ported from RapidRAW `7d6dd5c03` (`src/store/useProcessStore.ts`).
- Argentum no longer stops at start with "Failed to build window ... The requested resource is in use" when its WebView2 profile folder is briefly held, for example by WebView2 processes left behind by a run that was closed abruptly. It closes those leftover processes (only the ones on Argentum's own profile) and builds the window again, up to five times.

## 26.49.2 — 2026-12-04

### Changed

- **Camera Look and the Fuji-ish film looks moved to the Looks tab.** They are a new first group there, "Camera looks": Camera Look (matches the camera's JPEG), then the Fuji-ish colour looks, then the Fuji-ish black and white ones, with swatches, hover preview, favourites and search like every other look. "On this photo" shows the one on, with a button to take it off. A camera look and a Film LUT replace each other, since only one can show; LUTs and presets still go on top, and each group's heading says which it does. Edit > Profile > Rendering lists only its five technical choices again; with a camera look on it shows the look's name, and picking a rendering there takes the look off. Edits, presets and copied settings that use these looks render exactly as before.
- **The Looks list works from the keyboard.** Click the list (or Tab to it), then Up and Down preview each look on the photo, Enter applies it, and Esc puts the photo back. Left and Right still change photo.
- **The Fuji-ish film looks take 0.44 MB less in every installer.** Their HSV tables were kept as the look files hold them, Adobe's base 85 over zlib, which an installer cannot compress further: 790 KB of text, 636 KB gzipped. They are now `src-tauri/engine/src/rm_film_looks.bin`, written by `scripts/rawmakase-film-looks.mjs` from the same RAWmakase v0.11.0 files (`9f6a5033`), as fixed point (hue shifts to 1/64 of a degree, saturation and value scales to 1/4096), each node stored as its difference from its neighbours; the curves stay in `rm_film_looks.tsv` (16 KB). Compressed, the looks' data goes from 636 KB to 194 KB with gzip, 637 to 171 KB with xz and 635 to 188 KB with zstd. Every look, on the GPU and on its CPU twin, on five test RAWs: at most 0.015 ΔE00 from before, 0.0015 on average. The engine no longer depends on `miniz_oxide` directly.

## 26.49.1 — 2026-12-04

### Added

- **Fuji-ish film looks** under RAW > Rendering, for every RAW: Provia-ish, Velvia-ish, Astia-ish, Classic Chrome-ish, Pro Neg Hi-ish, Pro Neg Std-ish, Monochrome-ish and Acros-ish (each also with +Ye, +R and +G filters), Sepia-ish, Classic Neg-ish, Eterna-ish, Eterna Bleach Bypass-ish, Nostalgic Neg-ish and Reala Ace-ish. They are RAWmakase's twenty looks (first shipped in `36e6e4ea`, MIT; taken at v0.11.0 `9f6a5033`: `assets/looks/fuji-ish` and `camera_profiles/film_looks.rs`), measured from a Fujifilm X100F's and X100VI's own RAW conversion; on the X100F RAWmakase reports them 0.77-0.99 ΔE00 from the camera for the colour looks, 0.56-1.00 for black and white and 0.99 for Sepia-ish, where its Standard alone is 1.6-20.9. Each is an HSV table and tone curves rendered on Camera Look's stage over DNG Standard, with rawler's colour at every white, the exposure offset of the 16 Fujifilm bodies RAWmakase measured, and its colour correction for the Nikon Z f. The table is `src-tauri/engine/src/rm_film_looks.tsv`, written by `scripts/rawmakase-film-looks.mjs`. Grain gains RAWmakase's **Fuji-ish Weak** and **Fuji-ish Strong** presets. Not made, affiliated with or endorsed by Fujifilm. Edits made before keep their rendering.
- **HDR HEIF and HIF photos open** (PQ or HLG, as a camera or phone set to HDR or HLG writes them) instead of being refused. Their light is made SDR on opening: code values to light, everything above white rolled off smoothly into it, reaching white at the photo's peak (its `clli` maximum content light for PQ, else 1,000 nits), with hue kept and nothing below 80% of white moved; then from BT.2020, Display P3 or BT.709 primaries to sRGB. Only photos that were refused before change. From RapidRAW `src-tauri/src/decode/hdr_source.rs` and `src-tauri/src/decode/heic.rs` @ `3e854111` (`HdrTransfer`, `pq_to_relative`, `hlg_to_relative`, `pq_from_nits`, `sdr_rolloff`, `hdr_peak`, and the Windows decode that tells the file's `nclx` PQ and codes WIC's floats back), in `src-tauri/src/mods/hdr_transfer.rs` and `src-tauri/src/mods/heic.rs`; on macOS the image is drawn in ImageIO's own colour space, from RAWmakase v0.10.0 (`88a86a50`, `crates/rawmakase-decode/src/raster/heic/imageio.rs`). An HDR HEIF with an ICC profile beside its `nclx`, or other primaries, is still refused.
- CI runs the shaders on OpenGL (Mesa llvmpipe), Vulkan (Mesa lavapipe) and Metal as well as DirectX 12: `dx12.yml` is now `shaders.yml`, one job per runner, and each job fails if a backend it should have did not run. Taken from RapidRAW's shader CI (`.github/workflows/shaders.yml`, ec60abc3).

### Changed

- Denoise Image (AI) now runs on the graphics card on Windows, through DirectML, as Enlarge does, and falls back to the CPU when the GPU runtime is missing, the GPU will not take the model, or a run fails on it. The first use downloads the same 18 MB GPU runtime Enlarge uses, if it is not already there. On DirectML the model returned an all-zero picture: it ends in a crop written as a negative `Pad`, whose amounts DirectML reads as unsigned. That crop is now a `Slice`, added while the model loads (the file is unchanged); on the CPU the output is bit-identical to before. Measured on a 32.3 MP Canon R6 Mark III RAW at strength 0.5 (Balanced tiles), CPU and GPU back to back on an Intel Arc 140V: 353 s on the CPU, 111 s on the GPU (3.2x faster), ΔE2000 between the two p99 0.0001 and max 0.0005, no NaN or Inf. From RapidRAW `cc480a4e2` (`src-tauri/src/ai_processing.rs`, `denoise_crop_as_slice`).
- Error messages say what went wrong in plain words when the cause is a common one: out of GPU memory, permission denied, a missing file or folder, a full disk, or no internet connection. Other errors show their first line only. From RapidRAW `8e84c0aa` (`src/utils/errors.ts`), through the existing messages.
- **Exports and the editor use less memory, with the same pixels.** A photo now goes to the GPU in strips of about 16 MB instead of through a half-float copy of the whole photo (8 bytes a pixel: 246 MB at 32 MP), and a JPEG is encoded straight from the render instead of from a copy without its alpha channel (3 bytes a pixel). Measured on a 32 MP EOS R6 Mark III photo (Rust heap at the peak, before → now): preparing the 8-bit render 618 → 388 MB (370 MB of it the decoded photo), encoding the JPEG 117 → 24 MB, a 16-bit TIFF export 1234 → 988 MB. Every JPEG, PNG and 16-bit TIFF of the five test photos is byte-identical to before. A test holds the conversion of a 24 MP photo to one strip. The same strip upload serves Capture sharpening before enlarging. From RapidRAW `src-tauri/src/render/gpu/compute.rs` and `src-tauri/src/export/encode.rs` @ `83c62cb7`, in `src-tauri/src/mods/gpu_upload.rs`.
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

### Fixed

- Denoise Image (AI) no longer leaves a faint grid or maze pattern in shadows and soft gradients, nor a colour cast near black. The network's 16 px lattice is now removed after denoising, the image's own colour in 16 px blocks is put back, and tiles get a 40 px margin with every tile step a whole number of lattice periods. Measured on three Canon R6 Mark III crops (1536 x 1152), darkened and given synthetic noise so the clean crop is the truth: the 16 px pattern in flat shadows dropped from 1.1-2.4 times that of plain noise to 0.85-0.96 (below 1 means no pattern left). The colour error in the shadows dropped from 0.12-2.23 to 0.23-0.59 (x 1e-4 linear), and PSNR rose by 0.3-3.6 dB. Fine detail kept is unchanged (0.165-0.485 before, 0.166-0.484 after). On the six high-ISO crops of the denoise sheet (Nikon D5600 ISO 12800, Canon R10 ISO 32000), the shadows' colour departure from the photo dropped from 30-201 to 1.2-16 (x 1e-4). Denoising takes about a quarter longer (22 to 27 s per 1.8 MP on the CPU), because the wider margins mean more tiles. Only new Denoise outputs change; files already denoised stay as they are. From RapidRAW `e5987d23` (`src-tauri/src/ai/denoise.rs`, `src-tauri/src/ai/tiling.rs`).
- Auto lens correction from the photo menu now applies to the photo open in the editor as an ordinary edit: it can be undone, and a change made just before it is kept. Other photos are still corrected in the background. From RapidRAW `0570602f` (`src/hooks/useEditorActions.ts`).
- Crop: leaving the crop keeps the crop exactly where a fast drag or a nudge left it, opening Crop no longer moves it by a pixel, and a crop as large as its ratio allows stays the largest, where it was, when the ratio changes (also on a straightened photo). From RapidRAW `e9d41275`, `50bb4067` (`src/components/panel/Editor.tsx`) and `3e93097a` (`src/utils/cropUtils.ts`).
- A new virtual copy or panorama shows its thumbnail in the filmstrip without needing an edit, and a folder opened while another was still loading keeps both in the folder list. From RapidRAW `7af29d6f` (`src/components/panel/Filmstrip.tsx`) and `4cbc0056` (`src/hooks/useAppNavigation.ts`).
- Windows: Argentum no longer loads another application's `dxcompiler.dll` found on `PATH` (one shipped with Obsidian crashed RAWmakase with 0xC000001D). Every graphics instance now loads DirectX's shader compiler only by absolute path from beside the executable, and otherwise uses FXC, the compiler built into Windows. `WGPU_DX12_COMPILER` still overrides it. From RAWmakase `49778402` (`crates/rawmakase-engine/src/develop/gpu/mod.rs`, MIT).
- Merged, stacked, enlarged and other generated photos now save on drives that cannot rename a file without replacing another (exFAT and network shares on macOS, os error 45): the name is claimed with an exclusive create first. From RapidRAW `7af29d6f` (`src-tauri/src/library/file_ops.rs`).
- On the OpenGL fallback (computers with no Vulkan or DirectX 12), the tone curve lookups no longer read past the 32 mask slots, which left the photo black there. Nothing changes on Vulkan, DirectX 12 or Metal. From RapidRAW `4a11c30b` (`src-tauri/src/shaders/shader.wgsl`).
- **EXR, Radiance HDR and 32-bit float TIFF files open with their real tones** in new edits instead of washed out. These files hold linear light and usually carry no colour profile (or a linear one); they were read as if their numbers were sRGB-encoded, so mid-grey 0.18 showed as 0.18 instead of 0.46. They are now encoded to sRGB on load, primaries moved to sRGB's when a linear profile names them, and values above white are kept for Highlights or Exposure to bring back. Files with an encoded profile, and every other format, are unchanged. Edits saved before keep the look they were made with: a photo's decode rule gains a value, `"pull-shadows-demosaic-profiles-linear"`, the rule of photos with no edit yet. Cached thumbnails are made again once (pipeline 19). From RapidRAW `src-tauri/src/decode/hdr_source.rs` @ `a3307960` (`is_linear_float`, `has_linear_trc`), in `src-tauri/src/mods/icc_input.rs`.
- **macOS: the photo preview shows sRGB colours on wide-gamut screens.** The native preview's Metal layer named no colour space, so macOS showed its sRGB numbers as the screen's own: on a Display P3 MacBook or iMac, colours came out more saturated than they are. The layer is now tagged sRGB after every configure, so macOS converts it to the screen like every other window. Windows and Linux are unchanged. From RapidRAW `src-tauri/src/platform/monitor.rs` @ `12a47cf3` and `941d9eb7` (`tag_surface`, cut to sRGB) and `src-tauri/src/render/gpu/display.rs` (`configure_surface`), in `src-tauri/src/mods/preview_surface.rs`.
- On Linux and macOS a failed file operation no longer says "Permission denied." for an input/output error (a card pulled out mid-copy), nor "The disk is full." when a folder is not empty: the plain sentences read an os error's number only as the platform that gave it means it. Windows' numbers still match its messages in any language.
- Esc or a right-click with the white balance picker, the relight lights, the centre marker or straighten on now puts that tool away, instead of leaving the editor or opening the menu. From RapidRAW `4d52ecd4` (`src/store/useEditorStore.ts`, `src/hooks/useKeyboardShortcuts.ts`, `src/components/panel/Editor.tsx`).
- In new edits the demosaic no longer makes green a touch too dark just above black. RCD's direction estimate lacked the small offset its divisor has, so in flat areas a fraction of a level above black, green at red and blue photosites came out too dark: 13% on a flat grey a tenth of a 14-bit level above black, 4% at a quarter, which turns magenta once deep shadows are lifted. The green debias already evened it out from about half a level up, so on three Canon EOS R6 Mark III photos the darkest 5% moved under 0.001 CIEDE2000 as shot and 4 stops darker, under 0.01 at 8 stops darker, and nothing else more than 0.35. Edits saved before keep their pixels, bit for bit. Found by Hanno Schwalm for darktable; from RapidRAW `ffaa8793` (`src-tauri/src/decode/demosaic/cpu.rs`).
- Exporting one photo now shows the File Naming template, and the save dialog suggests the name it makes, dates and sequence filled in, instead of a name with `{YYYY}` left in it. An export into the folder on show appears in it without a refresh. From RapidRAW `c36604d3` (`src-tauri/src/export/mod.rs`, `src/components/panel/right/ExportPanel.tsx`, `src/hooks/useTauriListeners.ts`).
- **Windows: the photo preview is no longer colour-converted twice with Windows HDR or Auto colour management on.** Those modes colour-manage every window themselves, and the native preview also applied the screen's ICC profile on top, which washed colours out. When Windows reports advanced colour active for the screen the window is on (HDR, or Auto colour management), the preview now leaves the conversion to Windows, re-checked every second as before. Screens without either mode are unchanged. From RapidRAW `src-tauri/src/platform/monitor.rs` @ `12a47cf3` (the advanced-colour test, `config_path`, `device_info`), in `src-tauri/src/mods/display_monitor.rs`.

### Removed

- AI tagging. Its switch could not be reached from the interface. Tags already on photos stay, and tagging by hand (right-click, Info tab) works as before. If its model was downloaded (about 580 MB), Settings > AI Models lists the file as a leftover and can clear it.
- Albums. Nothing in the window could create or show one, so "Add to Album" and the album code are gone; Shoebox is the library. An existing albums file is left on disk, unread, and an album that was left open opens the first folder instead.
- The Cull dialog (right-click > Productivity > Cull), which grouped look-alike and blurry photos. Shoebox's cull replaces it. Ratings, flags and colour labels stay.
- The Cull compare view and the List view. Neither could be opened from the interface; a settings file that still asks for one opens the grid. The Cull dialog (right-click) stays.

## 26.48.2 — 2026-11-24

### Fixed

- Argentum 26.48.1 closed itself about half a second after its window opened, on every start. It starts normally again.

## 26.48.1 — 2026-11-24

### Changed

- The Metadata panel no longer loads a map from the internet when a photo has GPS data: it shows a "Show map" button, and the map loads when you click it.
- The app no longer re-reads the optional GPU runtime at every start; it is verified again whenever the file changes and before first use after a download.
- Eight large dialogs (panorama, HDR, focus stacking, negative conversion, denoise, culling, collage and super resolution) now load the first time they are opened, so the app reads about 88 KB less script at start. They look and work as before.
- The Settings window, the About tab (release notes, credits, known issues, roadmap), the Community presets page and the Tethering panel now load the first time they are shown. The script read at start drops from 1,985,209 to 1,867,618 bytes (about 118 KB, 6%). They look and work as before.
- The lens database is read the first time a lens is needed (shortly after the window appears) instead of before the window opens, so Argentum starts a little faster.
- Deleting photos or a folder now never deletes for good without asking. When the Recycle Bin cannot take the files (some network drives, memory cards or protected locations), nothing is deleted at that point: a dialog says how many files cannot go to the Recycle Bin and will be deleted permanently, with Cancel as the default choice. Files the Recycle Bin can take still go there as before, and an ordinary delete asks nothing new.
- The cache of recently opened photos is now limited by memory, not by a number of photos: Settings > Processing > Decoded Image Cache is a size in MB, so a few large files can no longer hold several gigabytes. The open photo is always kept. The default is a tenth of installed memory (1,024 to 2,048 MB), and an old photo count converts once to that many typical 24-megapixel photos.
- Exported images, XMP packets and the community-preset request now name the application "Argentum" instead of "RapidRAW". Files written before keep their old name.
- The engine test bench (`?shell=new`) is now part of development builds only.

### Fixed

- Batch edits (paste, reset) no longer carry on as if a photo was saved when its edit file could not be written: the failure is logged with the path, and that photo's XMP is not updated and its thumbnail is not redrawn.
- A damaged camera list (`cameras.json`) is no longer replaced by an empty one when a photo is opened, so each camera's default profile is kept; saving a camera's default profile or forgetting a camera now says when it could not be saved, and the list is written whole or not at all.
- Clear AI tags and Clear all tags now work on current edit files (`.agdata`, virtual copies included), and clearing tags no longer risks overwriting an edit saved at the same moment.
- A request that names a virtual copy with an invalid id, or a LUT outside the LUT library, is now refused and changes nothing.
- A tone curve is limited to 16 points: the editor adds no point past that, and a longer curve (an older edit, a converted preset) is thinned to the points that change its shape least, so it renders as drawn instead of using only the first 16.
- Non-RAW images (PNG, TIFF, JPEG and similar) now have a size limit when decoded: a file whose header declares more than 400 megapixels is refused with a normal "cannot open" error instead of trying to reserve memory for it. Every real photo and stitched panorama below that size opens as before.
- Holding a key no longer runs a once-per-press shortcut again and again (delete, paste files, ratings, toggles); stepping, zoom, undo and brush size still follow the key. Paste files, Generate and a confirm dialog's action run once, however often they are triggered. Shortcuts now stay quiet while a dropdown has focus, and work again after a switch was clicked.
- Exports are written to a temporary file in the same folder and renamed over the final name only once complete, so a full disk, a crash or a cancelled batch no longer leaves a truncated file, and re-exporting over an existing file keeps the old one until the new one is whole.
- An export preset now keeps its DPI when it is saved, and the export preset type in the interface is generated from the one stored in the settings file, so the two cannot differ. Presets saved before keep loading at 300 DPI, as they did.
- The export dialog no longer lets a typed size past 400 megapixels (an extra zero) reach the export, which used to run out of memory and crash: the size field is flagged and Export is disabled, and the export itself refuses such a size with a clear message naming it and the limit.
- A DNG whose gain map list is larger than a camera writes is no longer applied, so such a file opens without a long delay.
- Browsing a folder of very large HEIC photos (over 64 megapixels) no longer decodes several of them at once: their thumbnails and previews are made one at a time, so memory use stays at one large photo. Every HEIC that opened before still shows a thumbnail. A HEIC with a colour profile is also converted to sRGB without a second full-size copy.
- Switching to another photo while a metadata refresh, a lens pick in the Crop panel, an AI mask or a generative replace is still working no longer writes the first photo's result into the photo you moved to. The result is saved on the first photo, which no longer stays stuck on a spinner, and a History step queued for one photo is no longer added to another's.
- Switching to another photo while Auto, a LUT pick, Paste, Reset or a batch refresh is still working no longer writes the first photo's result into the photo you moved to; the result is dropped for the open photo, and the first photo is still updated on disk.
- Lens colour-fringe correction now stays inside the image on images one pixel wide or tall, and leaves normal images unchanged.
- A LUT file whose declared size does not match its data, or is outside 2 to 256, is refused with a message instead of being imported.
- Downloading an AI model no longer waits forever on a server that stops answering: after 30 seconds without data the download moves on to the next address, and Stop takes effect within about a second even while waiting for the network.
- Moving photos to another folder now carries each photo's edits, virtual copies, XMP and look files over before the photo itself, and undoes that photo's move if any of them fails, so a photo is never left in one folder with its edit in the other. Across drives a file appears under its real name only when completely copied, and a failed copy leaves no partial file.
- Settings and edit files written by a newer version keep the parts this version does not understand, instead of losing them the next time they are saved.
- Opening a photo whose edit file cannot be read now shows an error instead of an unedited photo that could overwrite the real edit.
- New installs and Reset layout start the side panels at their designed widths, 268 px for the left column and 330 px for the right, in the Modern window.
- Panels still at the old starting width (320 px in both columns) move to the designed widths once; widths you set yourself are kept.
- Showing a hidden side panel again, by button or by key, now keeps the width you gave it; only a width below the column's smallest allowed one comes back at its starting width.
- Presets: a presets file that is there but cannot be read or parsed is no longer shown as an empty list and then saved over by the next change. A copy of it is kept beside it, changes are not saved while it cannot be loaded (a message says so), and importing presets or saving a community preset stops with an error instead of overwriting it.
- A change made just before closing the window is now saved: the open photo's last edit, its last History step and the last preset change are written first, waiting at most two seconds.
- A change made just before switching photo, changing folder or going back to the library is now saved instead of being lost.
- The message shown when an enlargement needs more memory than is free now gives the size in the right unit.
- A photo's snapshots are saved one at a time and through the sidecar's lock and atomic write, so a quick second change, or the editor's own save, can no longer put an older edit or snapshot list back, and a failed save leaves the sidecar as it was.
- An edit file that cannot be read for a moment (a network share dropping out, another program holding it) is left alone and the save reports an error, instead of being replaced by an empty edit or deleted. An edit file with bytes that are not valid text is copied aside and read as far as it goes, instead of showing as unedited.
- Converting old white balance edits in a folder now works from each photo's saved edit at the moment it is saved, so exposure or other changes made while the folder was still being converted are no longer overwritten; the session also keeps far less of each converted edit in memory.

### Removed

- Removed the unused cloud branch of generative replace (its request code and web address). It could not be selected, so no feature changes.
- The unused cloud client code and its two npm packages (`tauri-plugin-clerk`, `@tauri-apps/plugin-http`) were removed. No feature changes.
- Removed the unused file-system plugin registration and its direct dependency. Nothing in the interface called it, so no feature changes.
- Removed the Flatpak packaging files inherited from RapidRAW; they built RapidRAW, not Argentum, and nothing used them.
- The `uuid` npm package was removed. Random ids now come from the built-in `crypto.randomUUID()`, which the app already uses elsewhere. No feature changes.

## 26.47.3 — 2026-11-22

### Added

- Golden photos can be re-blessed on CI, where the samples already are: the **Golden photos - bless** workflow (`.github/workflows/golden-bless.yml`, started by hand with the branch, the reason, the cases and the pull request) runs the check with `AG_LOOK_BLESS` on the branch and commits the new references and their `LEDGER.tsv` row to it. The samples' fetch and the app's system packages are shared with `app.yml` as two composite actions (`.github/actions/golden-samples`, `.github/actions/app-system-deps`).
- Masks: moving a mask's adjustment sliders (or Reset Mask Adjustments) now leaves its red overlay hidden once the slider is let go, as in Lightroom, so the change shows. O brings it back, as does selecting or adding another mask or component; an overlay turned off with O stays off. The shortcut is listed under Settings > Controls > Keyboard Controls, under View. From RAWmakase `d2bafbff` (`src/app/develop/tools/mask_tool.rs`).

### Changed

- **Faster, with no pixel changed.** The GPU's shaders are compiled once per graphics device instead of each time the editor makes a bigger working area (a zoom to 100%, a portrait after landscapes, an export): on an Intel Arc 140V a rebuild at preview size drops from 20-30 ms to 3-5 ms on DirectX 12 and from 11 ms to 1 ms on Vulkan, and a second 16-bit TIFF export in a session no longer recompiles its shaders (330 ms to 60 ms). Every render tested is bit-identical (400 renders of five photos in every RAW rendering, on both backends). From RapidRAW `2c1dca20` (`src-tauri/src/gpu_processing.rs`).
- Preview JPEGs are encoded in parallel strips that decode to the same pixels: 64 to 31 ms at preview size, 778 to 120 ms at 24 MP, on 8 cores. This is the path for full-size previews and for the editor where the GPU viewer is off. From RapidRAW `35fdc7c9` (`src-tauri/src/preview_jpeg.rs`).
- Mask feathering runs on every core, byte-identical to before: 9-83 s to 0.3-2.9 s on a 24 MP mask at Feather 25-100. From RapidRAW `15a9ff2e` (`src-tauri/src/mask_generation.rs`, `gaussian_blur_mask`).
- **New edits are demosaiced the way RapidRAW 1.7.0 does it**: finer detail and less false colour, and far less on Fujifilm X-Trans. On Bayer sensors, green by RCD with the green checkerboard taken out, red and blue by residual interpolation (RI and MLRI), in place of rawler's PPG; on X-Trans sensors, Markesteijn's three-pass demosaic in place of rawler's simpler one. Measured on three EOS R6 Mark III photos binned to a true-colour picture and mosaiced again (CIEDE2000 mean, 99th percentile, CPSNR), today → now: Bayer 3.16 → 2.91, 10.90 → 9.82, +0.88 dB (street); 1.02 → 0.91, 4.17 → 3.42, +1.38 dB (beach); 3.27 → 3.04, 11.23 → 10.30, +0.80 dB (cyclist); X-Trans 4.03 → 3.02, 16.10 → 10.03, +3.27 dB; 1.53 → 0.95, 8.11 → 3.52, +5.39 dB; 4.08 → 3.19, 17.53 → 10.99, +2.88 dB. The green checkerboard in flat bright areas is four times weaker than PPG's. It runs on the CPU, the same picture on every machine: on a 32 MP photo the demosaic takes about 0.57 s for Bayer (PPG 0.08 s) and 1.6 s for X-Trans (rawler's 0.43 s), so a new edit opens about half a second later on Bayer. Pixels below black keep their colour as before (what the new demosaic clips at black is added back as a local mean, then the shadow rule judges it). Edits saved before keep rawler's demosaic bit for bit: a photo's decode rule gains a fourth value, `"pull-shadows-demosaic"`, the rule of photos with no edit yet. Cached thumbnails are made again once (pipeline 17). From RapidRAW `src-tauri/src/shaders/demosaic.wgsl` and `src-tauri/src/decode/demosaic.rs` @ `00379017` (`041a4f43`, `80f6e635`, `dbb84900`), in `src-tauri/engine/src/rr_demosaic.rs`.
- **The camera table, B&W's chart, Color Grading's curves, the Adobe camera names and the golden
  photos' lens baselines name RAWmakase v0.7.2** (`76d1a58b`, MIT), regenerated by their five
  scripts. No value the first four take changed from v0.4.12 to v0.7.2, so only their Source line
  moves and no photo renders differently. In `tests/corpus/dataset/pixls-decode.json` RAWmakase
  now records the DJI drone photo's OpcodeList3 vignette, which Argentum already read: the golden
  photos' check now holds that vignette to RAWmakase's record too, instead of excusing it as ours
  alone. The record's new `vignetting_measured` flag is left out of the lens baselines, as Argentum's
  lens correction has no such flag.

### Fixed

- An image wider or taller than the graphics card's largest texture (16384 px on most cards, a stitched panorama passes it) now fails to export with a message saying so. It used to export without its edits, and without a word. The editor, the Preview-precision and LUT exports, and capture sharpening share one check. From RapidRAW `dfb0cba4` (`src-tauri/src/gpu_processing.rs`).
- JPEG, TIFF and PNG photos with an embedded Adobe RGB, Display P3 or ProPhoto profile, and camera JPEGs marked Adobe RGB only in their EXIF, are shown in their own colours instead of washed out. A colour outside sRGB is clipped below zero, as a RAW's is, and kept above white for Highlights to bring back; HEIC photos are converted the same way, so their brightest P3 colours are no longer clipped at white. Plain sRGB and untagged files are unchanged, bit for bit, and edits saved before keep their look. Measured on five photos converted to each space with the profile embedded, CIEDE2000 against the sRGB original: as 16-bit TIFF, mean 0.34-3.06 (99th percentile 0.69-5.27) before, 0.01-0.02 (0.02-0.04) after; as 8-bit JPEG, ProPhoto 2.47-3.20 before and 0.76-0.96 after, Adobe RGB and Display P3 0.67-1.00 before and 0.68-0.85 after, where JPEG re-encoding is most of what remains. RapidRAW's pull of an out-of-sRGB colour toward its brightest channel landed further from the colour than clipping (mean 4.7 against 4.3 in Adobe RGB, 3.0 against 2.7 in Display P3, 10.3 against 9.5 in ProPhoto) and is not taken. From RapidRAW `47e6274b` (`src-tauri/src/image_loader.rs`).
- **Very high ISO deep shadows keep their colour in new edits.** A full-size Bayer pixel below black now keeps the brightness of clipping each channel at zero but its own colour, pulled toward grey, so the darkest noisy areas at ISO 32,000 and above no longer turn magenta. Photos with an edit saved before keep their look. From RAWmakase 23d6c1c4 (`clip_at_black` in `crates/rawmakase-decode/src/demosaic.rs`), in the rawler fork at akhater/RapidRAW-DngLab `pinned-8b7378a`.

## 26.47.2 — 2026-11-21

### Added

- RAW > Rendering has a new choice, **Camera Look**: DNG Standard with a colour look fitted to the JPEG the camera embedded in the RAW, so a photo starts close to how the camera rendered it. The look (an HSV table and a tone curve) is fitted once per photo, in a few seconds, and cached; it is used only when it matches the JPEG better than DNG Standard on a third of the photo the fit did not learn from, and otherwise the photo shows Auto-Matched and a note says so. On five test RAWs the look came within a mean ΔE00 of 0.7 to 1.6 of the camera JPEG, against 1.7 to 3.8 for Auto-Matched, with skin hues 1 to 3 degrees off the JPEG's against 3 to 7. Every other rendering is unchanged. Harvested from RAWmakase v0.7.1 (`78069aa3`): `crates/rawmakase-decode/src/camera_look/` (`solve.rs`, `gate.rs`, `pairs.rs`, `mod.rs`) and `crates/rawmakase-model/src/camera_profiles/` (`fitted.rs`, `mod.rs` `Table::apply`, `enhanced.rs` `apply_curve`), MIT.
- When a crash ends Argentum on Windows, a message now says so, names the crash log and offers to open its folder, instead of the window closing without a word. Every crash is recorded in `crash.log` beside `app.log` (message, place, backtrace, version, OS), which, unlike `app.log`, is not emptied at the next launch; past 1 MB it moves to `crash.old.log`. macOS and Linux record the crash log without the message. From RAWmakase `src/app/crash_log.rs` and `src/main.rs` (`e62bf3e`, `fb6c877`), unchanged at v0.7.1.
- `npm run check:downloads` asks every address Argentum downloads from (the build's ONNX Runtime, the DirectML package, every AI model, both our copy and the original) whether it still answers, and warns, never fails, for any that does not. It runs weekly in CI. The addresses come from a list a test writes from the code's own lists (`src-tauri/download-addresses.tsv`), so it cannot drift from what the app downloads.
- AI masks in a preset or a paste find their own area on each photo they reach: a preset that darkens the sky through a Sky mask darkens each photo's own sky, not the first photo's sky shape. Subject, Sky, Background, Object, Text and Face masks are found again through Argentum's own selections, the open photo first and the others one at a time with a count; a photo where one is not found keeps that mask empty and the rest of the preset. Brushed, gradient and other hand-made masks are carried as before. The idea is RapidRAW 1.6.7's (`07ef9211`, `a693d967`: `src/utils/maskUtils.ts` `stripAiMaskResults`, `PresetsPanel.tsx` `resolvePresetAiMasks`); the code is ours (`src-tauri/src/mods/selection_again.rs`, `src/argentum/selection/foundAgain.ts`, `findAgain.ts`).

### Changed

- FlashRaw and the tethering bindings (`gphoto2`) now build from forks kept with Argentum, `akhater/flashraw` and `akhater/libgphoto2-rs`, at the same commits as before, so a build no longer depends on the original repositories staying online. `gphoto2` is now pinned to its commit instead of following a branch. FlashRaw's new releases are still watched upstream.
- **Highlight Recovery rebuilds clipped highlights the way Camera Raw does, in new edits.** After demosaic, each colour channel near or past the sensor's white is pulled towards the mean of the other two, by a weight that rises with its own level: a clipped channel takes the others' level, a blown area comes out neutral, and bright skies, lamps and sunsets lose the pink cast and the hard edge where one channel stopped. On test photos clipped one and two stops on purpose, so the true colour was known, the error on the pixels that lost a channel fell in seven of nine cases and stayed within 0.2 in the other two. Bright colours just below clipping are desaturated slightly, as in Camera Raw. Edits saved before keep their look exactly: the photo's sidecar records which rule it renders with. From RAWmakase `crates/rawmakase-engine/src/develop/quality/highlights.rs` @ `8665ebda` (unchanged to v0.7.1), run through a new step in the rawler fork before white balance (`akhater/RapidRAW-DngLab` @ `7211eb37`). Thumbnail pipeline 15.
- AI features keep working if a model's original host goes away: every model RapidRAW publishes, both Real-ESRGAN models (Super Resolution) and the DirectML package (graphics card support on Windows) are downloaded from Argentum's own copies (releases `models-mirror-v1` and `onnxruntime-1.22.0` of `akhater/argentum-models`) first, and from their original addresses when those cannot be reached. Each is checked against the same pinned SHA-256 either way, so files already downloaded are kept.
- Building Argentum no longer depends on one server for ONNX Runtime 1.22.0: each platform's library is downloaded from Argentum's own copy (release `onnxruntime-1.22.0` of `akhater/argentum-models`), and from RapidRAW's, where it was first published, when ours cannot be reached. Both are checked against the same pinned SHA-256.
- Building Argentum no longer downloads a prebuilt ONNX Runtime from `cdn.pyke.io` that it never used: `ort` is now built without its default features, which also drops 16 crates from `Cargo.lock`. The app still loads the ONNX Runtime it ships with, unchanged.

### Fixed

- Albums, XMP files and edit files no longer lose an update when two changes meet: album changes, XMP writes (a RAW and its JPEG share one XMP) and each photo's edit file are written one change at a time. Albums follow the photos that did move when a move stops halfway. Renaming a photo only by its case (`img_1.jpg` to `IMG_1.jpg`) is allowed. From RapidRAW `ad1dc9b9` (`src-tauri/src/library/albums.rs`, `metadata/xmp.rs`, `library/file_ops.rs`) and `922fb901` (`src-tauri/src/exif_processing.rs`, per-file locks).
- **Exports get the right edits and names.** A virtual copy exported in the same batch as its open
  original was written with the original's live edits, and an open copy lost its unsaved ones; each
  now gets its own, in the export and in the size estimate (RapidRAW `06ffd3ca`,
  `src-tauri/src/export_processing.rs`). Virtual copies are numbered `_VC01`, `_VC02` per photo in
  batch order, instead of from the digits of the copy's id, and a file with `_vc` in its name no
  longer gets a suffix (RapidRAW `5e0a4b7a`, `src-tauri/src/export/mod.rs`). A file name template
  with folders, such as `{YYYY}/{MM}/{original_filename}`, creates them (RapidRAW `7d94545a`,
  `src-tauri/src/export_processing.rs`). The size estimate waits for the photo being opened instead
  of showing the previous one's (RapidRAW `f01c328c`). An invalid border or padding value disables
  Export instead of hiding the whole panel (RapidRAW `76ab6bb2`), Enter confirms the DPI, padding
  and border fields (RapidRAW `384f86f8`, `src/components/panel/right/ExportPanel.tsx`), and
  templates take `{ss}`, the seconds (RapidRAW `642c8f21`, `src-tauri/src/file_management.rs`).
  The new rules live in `src-tauri/src/mods/export_batch.rs`.
- Argentum builds again from a fresh checkout: FlashRaw 0.1.1 is taken from its source commit (`ybouane/flashraw` `ee9d8b5e`, "Release 0.1.1"), since crates.io no longer has that version. The code is the same as the crates.io package, file for file.
- Edits, settings, presets and XMP files save again on disks that refuse a full flush to disk, such as macOS SMB and NFS shares and some USB or exFAT drives. The save now goes ahead without the flush there (after a plain `fsync` on macOS) and notes it once in the log; any other flush error still fails the save. From RapidRAW 1.7.0 (`file_management.rs` @ `526d0f38`, `9be11cd8`).
- **Merged and converted images keep the camera's EXIF, and TIFFs carry the sRGB profile.** An
  HDR, panorama, focus stack, denoised, positive, restored or enlarged image now has its source
  photo's camera, lens, date and GPS inside the file, as an export of that photo does, so other
  apps sort and read it right (before, only Argentum's own edits file held them). HDR and panorama
  TIFFs stay 32-bit float. Every TIFF export and generated TIFF is tagged with the sRGB ICC
  profile JPEG and PNG exports already carry, so colour-managed apps show it as intended. From
  RapidRAW's `save_converted_image` (`src-tauri/src/exif_processing.rs` @ 36bb789a) and its TIFF
  profile tag (`src-tauri/src/tiff_metadata.rs` @ 31d77012), now `src-tauri/src/mods/generated_image.rs`
  and `encode_tiff` in `src-tauri/src/mods/export_precision.rs`.
- **Heal matches the surrounding tone, on spots of every size.** Heal relaxed its tone correction with 400 fixed sweeps, which never reached the middle of a spot wider than about 80 px, and it left the edge pixels on each side of the spot's box out of the correction. On five test RAWs, a heal kept a median 19% of the tone difference between source and destination at 50 px, 17% at 100 px and 36% at 200 px (60% at its centre). It now solves on a pyramid of the spot until it settles: 1 to 2% left at every size, and a mean ΔE00 to the exact solution of 0.27 to 0.36, against 3.4 to 7.6. Only new heals change; heals already in an edit are stored as pixels and look the same. From RapidRAW `19427777`: `src-tauri/src/clone_heal.rs` (`heal_patch`, `build_level`, `relax`), now `mods/clone_heal.rs`.
- **JPEG XL export no longer runs out of memory, and keeps its metadata.** Lossless JPEG XL is
  encoded without tree learning: on five 5-32 MP RAWs the encoder's peak fell from 9.08 GB to
  2.71 GB and the time from 46 minutes to under 3, for files 13% larger. A batch now counts the
  encoder's memory before choosing how many photos to export at once (RapidRAW `892bfa30`,
  `src-tauri/src/export_processing.rs`). Keep metadata now writes EXIF and XMP (rating, label,
  keywords) into JPEG XL files, and the Export panel shows the metadata options for it (RapidRAW
  `898e4775`, `src-tauri/src/metadata/export_metadata.rs`; `9e03d499`,
  `src/components/panel/right/ExportPanel.tsx`). The rules live in
  `src-tauri/src/mods/jxl_export.rs`.
- **Lens correction now follows a photo shot in another aspect ratio.** A Micro Four Thirds body
  that records a 16:9, 3:2 or 1:1 frame uses a smaller part of its 4:3 sensor, and Lensfun lists
  the Panasonic LX1 and LX3 once per aspect-ratio mode, each with its own crop factor. The raw's
  frame is now read when its EXIF is (rawler's default crop, without decoding the pixels): the
  Lensfun entry for its mode is chosen, and the profile is put on that frame. A fixed-lens camera
  keeps its entry's crop factor, since some have multi-aspect sensors. A 35 mm equivalent focal
  length that describes the whole sensor no longer counts as a crop mode. Photos opened before
  keep their cached EXIF and are corrected as before. The rules are RAWmakase's
  (`crates/rawmakase-model/src/lens/lensfun/matching.rs`: `camera`, `frame_crop`,
  `native_aspect`, `photo_crop`, v0.7.1 @ 26267b16, MIT). Argentum's correction is now checked
  against Lensfun's own output on RAWmakase's six reference calibrations
  (`tests/data/lensfun/reference.json`, same commit).
- A virtual copy's rating, colour label and tags stay its own: rating or tagging it no longer overwrites the photo's XMP, and listing a folder no longer gives the copy the photo's XMP rating, label and tags. Undo right after a click or a typed value undoes that change instead of the step before it, and a photo's first change can be undone at once. Deleting a mask or AI patch with Delete is a History step. Cull lists blurry photos when "group similar" is on and analyses virtual copies; HDR merge accepts virtual copies. Deleting or renaming a folder inside the one on show refreshes the recursive view. LUT files with `..` in their name (`Teal..Orange.cube`) load. From RapidRAW `5720d633` (`src-tauri/src/file_management.rs`, `tagging.rs`, `culling.rs`, `lib.rs`, `lut_processing.rs`; `src/store/useEditorStore.ts`, `src/hooks/useKeyboardShortcuts.ts`, `useAppContextMenus.ts`, `useFileOperations.ts`).
- **Lightroom 3 and 4 presets keep their tone settings on import.** A preset from before process
  version 2012 (2003 or 2010) lost Exposure, Contrast, Brightness, Fill Light, Recovery, Shadows,
  Clarity and its tone curve, because only the 2012 controls and curve were read. They now
  convert into the 2012 controls the way Lightroom 5's "Update to Current Process (2012)" writes
  them, the 2012 keys Lightroom 5 stores at 0 in these presets are ignored, and the preset's own
  tone curve is used. Presets from process version 2012 on import exactly as before. From
  RAWmakase (MIT): `crates/rawmakase-interop/src/lr_develop.rs` (`legacy_tone`, `eb8a3356`;
  `72eec1bf`) and `crates/rawmakase-interop/src/xmp/mod.rs` (`point_curve_keys`, `c83741ea`),
  in `src-tauri/src/mods/lr_legacy.rs`.
- Argentum no longer leaves ONNX Runtime's telemetry on: every AI feature now runs in one ONNX Runtime environment built with Microsoft's usage telemetry switched off, so nothing about the models or their runs is reported. Taken from RAWmakase (`crates/rawmakase-inference/src/runtime.rs` @ `4b8d6d04`, MIT).
- **A Lightroom preset with negative Shadows now imports in range.** Lightroom's Shadows is scaled
  by 1.5 on import and was capped only at +100, so Shadows -100 came in as -150. It is now held to
  -100..100 on both ends (RapidRAW `61960fc5`, `src-tauri/src/library/preset_converter.rs`).
- **Liquify and skin smoothing land where you brush on a straightened, rotated, flipped or lens-corrected photo.** Their strokes were read as raw pixels, but the canvas records them on the photo as shown, so on any photo with geometry they worked somewhere else: a 10° straighten put a dab near a corner more than 400 px away. Every stroke point now goes back through the photo's geometry, as Heal's source point already did, with the brush size following the local scale and twirl following a mirrored photo. Liquify strokes now build on each other: a stroke over an area already pushed moves what is now visible there. Skin smoothing now uses frequency separation, smoothing tone while keeping most of the skin's texture, instead of a bilateral blur. Only new strokes change; strokes already in an edit are stored as pixels and look the same. From RapidRAW `f3c68838`: `src-tauri/src/touch_up.rs` (now `mods/touch_up.rs`) and the liquify and retouch commands in `src-tauri/src/inpainting.rs`.
- **A new HDR, panorama, focus stack, collage, denoised, positive, restored or enlarged image no
  longer replaces an earlier one.** Each gets the first free name (`IMG_Hdr.tiff`, then
  `IMG_Hdr_1.tiff`, ...), and a name whose edits (`.agdata`, a virtual copy's included) or EXIF
  cache (`.agexif`) are still beside it is skipped, so a new result never opens with an old one's
  edits. The file is written whole before it gets its name, and two saves at once each keep
  theirs. From RapidRAW's `write_unique_output` (`src-tauri/src/output_files.rs` @ ea319a90,
  moved into `file_management.rs` by ec3ad01a; the save fixes of 5720d633), now
  `src-tauri/src/mods/file_ops.rs`.

## 26.47.1 — 2026-11-17

### Fixed

- 100% zoom on a cropped photo is now one photo pixel per screen pixel. The zoom worked its percent out against the uncropped photo while fitting the crop to the window, so a crop was drawn larger by the ratio of the full size to the crop's (a 6960 px photo cropped to 3330 px showed 2.1x too large at "100%"), and the zoom shortcuts and the navigator read that as 100%. The zoom setter, the shortcuts, the navigator and the view's zoom limits now share one definition of the photo as shown: the crop, or the photo turned by its orientation. The readout on a photo turned a quarter turn is right too, so the step shortcuts start from the true zoom there. Fit now always fills the window; before, a photo or crop smaller than half the window stopped at 200%, and a very large one at 10%. Otherwise uncropped photos zoom exactly as before. RapidRAW still works it out against the uncropped photo (`src/hooks/useEditorActions.ts`, `4b6b45ff`).
- A command-line export run while the app is open no longer empties the app's log or clears its temporary files: it logs to `headless-export.log` beside `app.log`.

## 26.46.1 — 2026-11-14

### Changed

- Linux: one AppImage per architecture, built on Ubuntu 22.04, which runs on older and newer distributions alike. The Ubuntu 24.04 builds now ship only `.deb` and `.rpm`; their AppImage needed glibc 2.39 and did not start on older systems.

### Fixed

- The EXIF list shows Aperture Value and Max Aperture Value as f-numbers, the way exiftool does. EXIF stores both in APEX units and they were printed as stored, so f/5.6 appeared as "f/4.97" or "f/5" and a lens's widest aperture as a bare "4". The list Argentum already stored for a photo it has opened keeps its old text. Exported files keep the values exactly as the camera wrote them.
- When the graphics driver refuses to give Argentum a GPU device, Argentum now tries the next graphics backend in the same launch (on Windows DirectX 12, then Vulkan, then OpenGL) instead of giving up on the GPU. Each failed backend and its error are logged, and the final error names them all. Computers whose first backend works take exactly the same path as before. The order and the idea come from RAWmakase (`crates/rawmakase-engine/src/develop/gpu/mod.rs`, `02c5335d`, MIT).
- Saving an edit, a setting or any other file Argentum writes whole no longer fails at once on Windows when a virus scanner briefly holds the new file it has just seen written ("being used by another process"). The save now waits that moment out, as it already did when something held the file being replaced: up to about a second, then it gives up as before. The retry covers the same errors as npm's file rename (graceful-fs 4.2.11, `polyfills.js`, ISC).
- **Lens correction now follows a camera's crop mode.** A full-frame Canon in its 1.6x (APS-C) or
  1.3x (APS-H) mode, a full-frame Sony in its APS-C mode, a Nikon in DX mode, or a 1:1 readout
  records a smaller frame than the body's. Such a photo is now corrected for that frame, and a lens
  calibrated on APS-C counts as covering it. Canon's crop mode is read from its maker note
  (AspectInfo); others from the 35 mm equivalent focal length where it differs from the body's
  crop by more than rounding (10%). The rule is RAWmakase's (`photo_crop`,
  `crates/rawmakase-model/src/lens/lensfun/matching.rs`, and `vendor/canon.rs::crop_mode`, @
  `1b2687c4`, MIT). A camera Lensfun does not know takes the 35 mm equivalent's crop factor, as
  darktable does, unless it is the lens profile's own within rounding. Fixed-lens cameras keep
  Lensfun's, since some write a 35 mm equivalent of the processed picture. Photos read before this
  version keep the EXIF they were read with, so a Canon crop-mode photo already in the library is
  only recognised once its metadata is read again.
- **Lens distortion and vignetting were corrected too strongly on crop bodies using a lens profile
  measured on full frame.** A Lensfun profile is measured on one camera, and Argentum applied it to
  every photo as if the photo's frame were that camera's: a full-frame profile on a 1.6x body
  treated the APS-C corner as the full-frame corner, about 2.6 times too much distortion
  correction there. The profile is now put on the photo's frame as Lensfun does (darktable's
  `src/iop/lens.cc` gives Lensfun the camera's crop factor): distortion through Lensfun's own
  radius, vignetting terms scaled by the profile's crop factor over the camera's, to their power
  in the radius. A photo from a camera of the profile's own crop factor is corrected exactly as
  before. On raw.pixls.us's files, 73 of 313 automatically matched camera and lens cases change;
  of the 70 with a distortion profile, 18 come closer to Lensfun's correction, 52 move by less than
  0.1% of the radius, none moves away, and all now match Lensfun's.
- **Between a zoom's calibrated focal lengths, lens correction now follows Lensfun's curve.** A
  Lensfun profile is measured at a few focal lengths, and Argentum drew a straight line between the
  two nearest; Lensfun runs a smooth curve through the four nearest, on each term times its focal
  length. Between calibrations the distortion correction was up to 9% of the radius away from
  Lensfun's at the corner (0.27% for one case in twenty), and lateral CA up to 0.8 px on a 24 MP
  frame. Both now interpolate as Lensfun does (`libs/lensfun/lens.cpp`, `InterpolateDistortion`
  and `InterpolateTCA`, and `auxfun.cpp`, `_lf_interpolate`, @ `52cf1a7b`), and a profile that
  mixes distortion models uses the first, as Lensfun does. At a calibrated focal length nothing
  changes.
- **Automatic lens correction now takes the photo's focal length into account.** A lens is no
  longer chosen for a photo taken at a focal length it does not have. Lensfun lists a lens with an
  extender or converter as its own entry, while the camera writes the bare lens's name, so these
  are now told apart: an EF 70-200mm f/2.8L IS USM at 280 mm gets the "+ EF 1.4x extender"
  calibration, and at 70 mm the lens's own. Of 58 such cases in the database, 44 are now right
  against 26 before. Photos that already matched keep their lens: on the database's own lens names
  and on raw.pixls.us's files, no answer changes. A lens's focal range is its Lensfun `<focal>`,
  else the range its name states, else the focal lengths it was calibrated at. The rule is
  RAWmakase's (`crates/rawmakase-model/src/lens/lensfun/matching.rs` and `lensfun/mod.rs` @
  `1b2687c4`, and `names.rs::stated_millimetres` @ `704ab207`, MIT).
- **Automatic lens correction no longer picks a lens that cannot be on the camera.** Where the
  strict matcher is not sure, the older matcher answers, and it could take a lens of any maker or
  mount by name alone: an RF 24-70mm on an EF-mount 5D Mark IV, a Pentax lens on a Sony A57, a
  Micro Four Thirds lens on a Sony NEX-6. Its answer now counts only when the lens can be on the
  camera: of its mount or one Lensfun lists as fitting it; or a lens an adapter can mount, whose
  flange focal distance is longer than the body's by at least the thinnest adapter (1.4 mm), as an
  EF lens on a Sony E body; and on a fixed-lens camera only that camera's own lens. An EF-S lens
  never goes on a full-frame EF body. A camera Lensfun does not know is matched as before.
- **Lateral chromatic aberration is now corrected with every term of the Lensfun profile.** Most
  Lensfun profiles describe red's and blue's offset from green as a curve over the radius
  (`v + c·r + b·r²`). Argentum read only the constant `v`, so the corners kept colour fringing the
  profile corrects: up to 13 pixels on a 24 MP frame, and over 1.8 px for one calibration in
  twenty. The `c` and `b` terms are now read and applied as Lensfun applies them
  (`libs/lensfun/mod-subpix.cpp`, `ModifyCoord_TCA_Poly3` @ `52cf1a7b`), and so are the five
  profiles in Lensfun's older linear form, which were not read at all. Of the database's 3,707
  lateral CA calibrations, all now match Lensfun's at the corner.
- **Lens distortion is now corrected by the amount and shape Lensfun gives.** Lensfun's distortion
  terms read the radius over half the short edge of the frame the lens was measured on. The
  renderer read them over the photo's half-diagonal, about 1.8 times further out on a 3:2 frame,
  with one gain of 2.5 for every term, so each power of the radius was off by a different factor.
  poly3 profiles measured on a 3:2 frame were corrected about a quarter too little. ptlens profiles,
  whose terms often have both signs, came out a different shape: an EF 24-105mm f/3.5-5.6 IS STM at
  70 mm bent the corner by 0.15% where Lensfun bends it by 1.71%. The terms are now put in the
  renderer's units as Lensfun rescales them (`libs/lensfun/mod-coord.cpp`,
  `rescale_polynomial_coefficients`, and `modifier.cpp` @ `52cf1a7b`). Of the database's 6,393
  distortion calibrations (a lens at a focal length), all but 2 now match Lensfun's correction;
  those 2 are a second calibration at a focal length the lens already has. Every photo corrected
  with a Lensfun distortion profile changes.
- **Lens vignetting is now corrected by the whole of the Lensfun profile.** Lensfun's vignetting
  profiles are flat-field measurements, and Argentum applied only 0.8 of their correction at the
  Vignetting slider's 100%, a factor inherited without a stated reason beside the distortion gain
  that the renderer's units fix replaced. The corners were left up to a third of a stop darker
  than the profile measures (0.08 EV for half of the database's calibrations). The slider's 100% is
  now Lensfun's full correction, and 0% none; photos corrected with a Lensfun profile get brighter
  corners.
- **Lens vignetting between calibrated apertures, focal lengths and distances now follows
  Lensfun.** Argentum took the profile row at the nearest aperture and distance and drew a straight
  line between focal lengths; Lensfun weights every row by its distance from the photo over focal
  length, 4/f-number and 0.1/distance, and corrects nothing when no row is near. Over the
  database's 76,443 test points the corner gain was 0.011 EV off Lensfun's typically, 0.33 EV for
  one point in twenty and up to 11.8 EV; it now matches to 0.002 EV (`libs/lensfun/lens.cpp`,
  `InterpolateVignetting` and `GuessParameters`, @ `52cf1a7b`). A photo with no subject distance
  is read at 1000 m, as darktable does. At a calibrated focal length, aperture and distance nothing changes.

## 26.45.6 — 2026-11-07

### Added

- **HEIC and HEIF photos open.** iPhone photos (`.heic`, `.heif`, `.hif`) are listed, get
  thumbnails, open in the editor and export like a JPEG, upright and with their EXIF. Their
  Display P3 colour is converted to sRGB rather than shown as sRGB. Argentum ships no HEVC
  decoder: it uses the system's own, so on Windows they need Microsoft's HEIF Image Extensions
  and HEVC Video Extensions from the Microsoft Store, and on Linux libheif with its libde265
  plugin; without them a HEIC photo is still listed, and opening it says what to install. HDR
  HEIF photos are not opened yet; only the primary image of a file is shown (no depth map, Live
  Photo video or burst). Adapted from RAWmakase v0.4.12 (`704ab207`):
  `crates/rawmakase-decode/src/raster/heic.rs`, `raster/heif.rs`, `raster/heic/wic.rs`,
  `raster/heic/imageio.rs`, `raster/heic/libheif.rs` and `crates/rawmakase-interop/src/isobmff.rs`.

### Changed

- **Noise Reduction now runs before sharpening.** Details > Noise Reduction used to smooth the
  picture after capture sharpening and Sharpen had already made its noise stronger. Its global
  sliders now run first, as in darktable, so a high-ISO photo comes out cleaner at the same
  sharpness: on an ISO 8000 RAW at 100%, Luma 60 leaves about 17% less noise than before with
  edges as steep. Its neighbourhood is also sized from the full-resolution photo, so it means the
  same at every zoom and in export. Photos with Noise Reduction at 0 render exactly as before;
  existing edits with it above 0 will look cleaner. While its slider is dragged at 100% the
  preview stays as fast as before and shows the old order; letting go renders the new one, which
  sharpens the photo again, as letting go of Sharpen does. A mask's own Noise Reduction still
  runs after sharpening, as before.

### Fixed

- **Fit-to-window no longer looks noisier after zooming in and back out.** Zooming to 100% (or
  50%) rendered the photo at full size, and zooming back out kept that frame on screen, scaled
  down by the display, with sharpening sized for 100%, until another photo was opened. On a
  high-ISO RAW that showed about three times the noise of a fit render. Zooming out now renders
  again at the size the new zoom needs, the same render a fresh open of the photo makes.

## 26.45.5 — 2026-11-06

### Fixed

- **Clear sidecars and Clear tags work on the open folder only, and cleared sidecars go to the
  Recycle Bin or Trash.** Since the folder column lists whole disks, these buttons in Settings
  walked every disk and permanently deleted every `.agdata` file (all edits) on them. They now
  take the folder open in the library and its subfolders, which the description shows, and are
  greyed out while no folder is open. Clear sidecars moves the files to the Recycle Bin or Trash;
  a file the bin refuses is left in place and counted, never deleted. The app also refuses a
  disk's root (`C:\`, `/`, a network share) for these clears (`mods/clear_scope.rs`).
- **Opening a folder on a drive that stopped answering no longer freezes the window.** A sleeping
  NAS, a dropped network share or a USB disk that hung could leave the whole window frozen while
  its folder was listed, because the listing ran on the window's own thread. Folders are now listed
  on a worker thread (the pattern of Shoebox's `src-tauri/src/commands.rs` @ `5a60d6f`), so the
  window keeps answering, and the folder opened last is the one shown: a slow folder that answers
  after another was opened is set aside, along with its error. Listings return exactly what they
  did before.
- **"Find one" for a camera profile no longer depends on GitHub's API, and checks what it
  downloads.** Which RawTherapee profiles exist is now built into the app
  (`mods/rt_profiles.tsv`, 161 profiles at RawTherapee commit `911b0b8e`, generated by
  `scripts/rawtherapee-profiles.mjs`), so the search works offline and no longer fails once GitHub's
  60 calls an hour per network run out. The file is downloaded from that commit and refused unless
  its size and git hash are the ones listed. RawTherapee's other names for a body are read too
  (`camera_model_aliases.json`): a Kiss X7 or Rebel SL1 now finds and uses the EOS 100D profile,
  and 26 more such names their body's. A body with a profile of its own keeps it.
  `npm run check:sources` warns when RawTherapee changes its profiles after that commit.
- **Linear DNGs from phones such as the Galaxy S23 Ultra no longer open completely white.** These
  files give a black level for each colour of a repeating 2 x 2 pattern (12 values) but one white
  level per colour (3 values). rawler only scaled the picture when the two counts matched, so it
  skipped the scaling and every pixel came out far above white, past what Exposure can bring back.
  The black level pattern is now applied and 1.0 is the white level, in Argentum's rawler fork
  (`akhater/RapidRAW-DngLab` @ `f90d2acc`), following dnglab's black level model
  (`rawler/src/imgop/blacklevel.rs` @ `0f645aa6`). JPEG XL compressed DNGs with 9 to 15 bits per
  sample no longer stop the decode either, with dnglab's fix
  (`rawler/src/decompressors/jpegxl.rs` @ `49445353`, fork @ `dc8b144a`). Thumbnails are made again once.

## 26.45.4 — 2026-11-05

### Changed

- **Headless export with `--long-edge` is faster, looks the same, and reports each photo as it is
  written.** The photo is developed at twice the size it is written instead of at full size, then
  shrunk with the same Lanczos3 filter as before, now on every core; one GPU processor serves the
  whole batch, landscape or portrait; and each photo's JSON line is printed the moment its file is
  written rather than when the batch ends. Against the full-size export, ΔE2000 per pixel mean 0.73
  and p95 2.13 at worst on five test RAWs, and photos under twice the written size come out
  identical. The export dialog is unchanged.
- **Headless export picks its own GPU backend: Vulkan, then Metal, then DirectX 12, then OpenGL,**
  the first one the computer has, whatever the editor's processing backend setting says (the editor
  itself is unchanged). On DirectX 12 every launch spent seconds compiling shaders on the CPU before
  the first photo, on any graphics card. Five 2048 px exports on one test machine, saved setting
  DirectX 12: 21.0 s -> 4.9 s; saved setting OpenGL: 8.1 s -> 5.0 s.
- **The camera table, B&W's chart, Color Grading's curves, the Adobe camera names and the golden
  photos' lens baselines name RAWmakase v0.4.12** (`704ab207`, MIT), regenerated by their five
  scripts. No value the tables take changed from v0.4.10 to v0.4.12 (only a comment in
  `data/cameras.toml` and records of other files in `tests/corpus/dataset/pixls-decode.json`), so
  only each table's Source line moves.

### Fixed

- **JPEG exports from photos with more than about 64 KB of EXIF are no longer corrupt.** A JPEG's
  EXIF must fit one segment, and little_exif wrote a longer one with a length that wraps, so
  readers lost the rest of the file while the export reported success. The EXIF is now trimmed to
  fit before it is written, dropping the largest values first, the EXIF directory's before the main
  one's, and keeping the camera, lens, capture time, exposure, artist, copyright and GPS
  (`mods/jpeg_exif_fit.rs`). The rule is RAWmakase's
  (`crates/rawmakase-export/src/export/metadata.rs` @ `23504b93`, MIT).
- **Automatic lens correction picks the right lens more often, and never a different one where it
  was right.** A strict matcher now decides first, and only when exactly one lens fits: the camera
  is found by the make and model the file writes; a lens counts when one of its mounts is the
  camera's (or one Lensfun says fits it) and its calibration covers the camera's frame; and every
  word of the photo's lens name must be in the lens's, with the same generation, focal lengths and
  aperture, and no other maker's name. Anywhere it is not sure, the matcher used until now answers
  as before. On the 899 camera and lens pairs of raw.pixls.us's files, 876 answer as before and the
  23 that change are corrected (an "EF-S18-55mm f/3.5-5.6 III" no longer taken for the "IS II", an
  XF16-55mm no longer for its "II", an RF 70-200mm or a Tamron 17-70mm found where none was).
  On the database's own lens names, 2,229 of 2,252 are found against 2,167 before, and none found
  before is lost. Mount names in every language are read too (`slr-pentax.xml`). The matcher is
  RAWmakase's (`crates/rawmakase-model/src/lens/lensfun/matching.rs` and `names.rs` @ `704ab207`,
  MIT), in `mods/lens_match.rs` and `mods/lens_names.rs`.
- **Select Sky keeps the sky under leaves along the top of the frame.** When leaves, a branch or
  an eave covered the top rows, the whole column's sky was dropped. Sky starting lower is now kept
  when it starts above an estimated horizon (the lower quartile of where the sky reaching the top
  ends, or the middle of the frame), so a lake under a tree that hides the sky stays out. Skies
  that reach the top are cut as before, and saved masks are unchanged. From RAWmakase
  `crates/rawmakase-inference/src/auto.rs` @ `cf9a50dd` (MIT), in `src-tauri/rm_selection`.

## 26.45.3 — 2026-11-04

### Added

- **Headless export can size and pick its photos, and reports each one.** `argentum export`
  takes `--long-edge <px>` to write each photo at that long edge (never enlarged) instead of full
  size; `--edited-only` to export only a folder's photos that carry an edit, the ones the thumbnails
  mark as edited; and `--files <list.txt>` in place of a source, one path per line, where a virtual
  copy is given as `<photo path>?vc=<copy id>`. Every photo asked for gets one JSON line on stdout
  (`source`, `copy`, `output` and `ok`, or `error`), and the progress messages moved to stderr. The
  exit code is non-zero when any photo failed; a folder with no edited photo exits without an error.

### Changed

- **Photos edited before 26.44.1 now use the same camera colour as new ones.** 26.44.1 built a
  RAW's camera colour the DNG way only for new edits and kept older edits on the previous colour;
  every RAW now takes it, so an older edit's colours can shift slightly. Measured on five test
  RAWs, older edit before and after, CIEDE2000 mean 0.02 to 0.27 (p95 up to 0.62) on three
  R6 Mark III photos and 0.84 to 1.31 (p95 up to 3.47) on two 5D Mark II photos. A chosen camera
  profile still replaces the colour as before. The hidden `agDngColour` mark that new edits
  carried is no longer read and is dropped the next time an edit is saved, and a photo reset to
  its starting values still has its sidecar removed whether or not its edit carried the mark.
  Thumbnails are redrawn once (`mods/dng_colour.rs`, `mods/profile_correction.rs`).

### Fixed

- **The macOS DMG opens again.** Since 26.45.2 the DMG carried the same self-signed signature as
  the app, and macOS refused to open it ("Apple could not verify ... is free of malware"). The app
  keeps its signature, so privacy answers still carry over between updates; the DMG is unsigned
  as before 26.45.2, and the release build fails if one is left signed (`scripts/tauri-macos.mjs`).

## 26.45.2 — 2026-11-03

### Added

- **Focus points: see where the camera focused.** A new icon in the photo view's top bar, after RGB
  (or Shift+F), draws the camera's autofocus points over the photo: red where the camera confirmed
  focus, white where a point was chosen, the camera's other points faint and a zone dashed. It stays
  on from photo to photo and after a restart, follows zoom, pan, rotation, flips, straightening and
  the crop, and is hidden while Transform changes the perspective or the crop tool is open. A photo
  focused by hand, or whose file records no point, says so. Read from Canon, Nikon, Sony, Fujifilm,
  Olympus / OM System, Panasonic / Leica and Pentax / Ricoh maker notes and a phone's SubjectArea,
  by Shoebox's `focus-points` crate (`src-tauri/focus-points`, commit `580c5a6d`, MIT), with Shoebox's
  maker-note finder (`src-tauri/src/imaging.rs`), adapter (`src-tauri/src/focus.rs`) and drawing
  (`src/components/FocusPoints.tsx`, `src/styles.css`) copied at the same commit. Formats researched
  from ExifTool by Phil Harvey; no ExifTool code.

### Changed

- **A Mac remembers your folder permissions across updates.** The macOS builds are now signed with
  one self-signed certificate, so an update is no longer a new app to macOS. The first signed
  release asks once more. The prompts for Desktop, Documents, Downloads, external drives and
  network drives now say why Argentum asks (`src-tauri/Info.plist`, merged by Tauri). Installing
  still needs the one-time `xattr` step, because the builds are not notarized.

### Fixed

- **The folder column reads a folder when you open it.** It used to look inside every folder it
  listed, and at start one level below each folder left unfolded, for the arrows and photo counts.
  On a Mac that raised Desktop, Apple Music and Photo Library permission prompts with nothing
  opened. Now a folded disk is read only when it is opened or the column is searched, on every
  system, and folders in a Mac home folder, online-only folders and mounted disks show an arrow and
  no count until they are opened. Photos, Music and TV libraries and apps are no longer listed as
  folders on a Mac, and a recursive listing skips them. Arrows and counts elsewhere are unchanged. The rule is `src-tauri/src/mods/folder_walk.rs`; RapidRAW's
  `has_subdirs` it narrows is at 79c2a46b.
- **A Mac's system disk is listed at `/`.** The folder column showed it as
  `/Volumes/Macintosh HD` with a removable disk's icon, so a folder chosen by its
  real path, such as `/Users/you/Pictures`, was never found in the column. A
  folder saved through the old path opens at its real one. On macOS and Linux
  the list of disks now comes from a folder's listing and never touches a mount,
  so a share that has gone cannot hold up the start.
- **A photo opened from another app shows its own folder.** Opened from Shoebox
  or with "Open with", a photo appeared under the folder last open: the path
  over it named that folder, and the filmstrip and the arrows went through its
  photos. The library now goes to the photo's folder, at start and in a running
  window, and the photo stays open.
- **The thumbnail bar's arrows show with nothing selected.** With a folder of
  photos open and no photo picked yet, both arrows were missing. They now show:
  next and the Right key select the first photo, and previous stays greyed out.
- **Opening a folder on Windows no longer downloads its online-only photos.** The check for files
  that are not on this computer existed only for macOS, so on Windows a OneDrive folder fetched every
  photo for its thumbnails and metadata. Online-only photos now show a cloud icon instead of a
  thumbnail until they are downloaded, and opening one fetches it as before. Culling and AI tagging
  skip them. The read-ahead on hard disks, the embedded XMP scan and AI tagging now leave online-only
  photos unread on macOS too. Small sidecar files that are online-only are still fetched, in the
  background, for ratings and edits. The tooltip says "the cloud" rather than iCloud.

## 26.45.1 — 2026-11-02

### Fixed

- If graphics setup does not finish at start-up, Argentum no longer moves you to OpenGL for good without saying so. The next launch uses OpenGL once and tells you, and your Processing Backend setting stays as it was. The setting changes to OpenGL only if setup fails twice in a row on the same backend, and you are told when it does. Each case is kept in `gpu-fallback.log` in the log folder.
- Force-stopping the app while it recovers from a lost GPU no longer switches the processing backend to OpenGL at the next launch.
- The app no longer freezes for good when moving between photos, zooming or panning while look previews are drawing. On Windows, the window could stop responding and had to be closed, most often when going from a landscape photo to a portrait one. Look previews are now drawn away from the window's own thread, so it keeps responding while they render.
- The app no longer freezes for good when its window is resized while it recovers from a graphics driver reset. On Windows, the window could stop responding and had to be closed. The window now keeps responding during the recovery, and the picture fits the window's final size once it is done.
- The app no longer slows down the more its window is resized. Each resize could leave a background listener behind, and each one made more work for the next resize. After a few long drags, the window could stop responding for many seconds and the photo stopped following it.
- The photo no longer stays at the wrong size after resizing the window. If the viewer was drawing at the moment of the last resize, that resize was lost, and the picture did not match the window until the next one. The viewer now fits the window's final size as soon as the drawing is done.

## 26.44.5 — 2026-11-01

### Added

- Previous and next arrows on the thumbnail bar, at each end of the strip. They step through the photos in the grid and in the editor, and stop at the first and last photo.
- A button in the top bar switches between the open photo and the thumbnail grid, so two clicks go there and back. Esc and Enter still do the same.

### Changed

- Apple Silicon Mac builds now run on macOS 15, because GitHub is retiring its macOS 14 runners, so those installers are named `macos-15` instead of `macos-14`. The app still supports macOS 13 and later.

### Removed

- The `_tethering` downloads for macOS and Linux are gone. Shooting from a USB camera now needs a build from source with `--features tethering`; the README has the steps.

## 26.44.4 — 2026-10-31

### Changed

- **The camera table, B&W's chart, Color Grading's curves, the Adobe camera names and the golden
  photos' lens baselines name RAWmakase v0.4.10** (`4c91c7d8`, MIT), regenerated by their five
  scripts. The sources (`data/cameras.toml`, `black_white_chart.bin`, `color_grade_curves.bin`,
  `data/adobe-camera-names.toml`, `tests/corpus/dataset/pixls-decode.json`) did not change from
  v0.4.6 to v0.4.10, so only each table's Source line moves; no value does.

### Fixed

- Left and Right no longer stop working when the photo on show has left the filtered list, for example once an edit takes it out of Unedited only, or when a filter hides the photo selected in the grid. They go to the nearest photo still in the list, either side of where it stood. From RAWmakase `src/app/library/metadata.rs` @ `49755bc4`.

### Removed

- **The Import Images feature.** Shoebox does the importing, so "Import Images" leaves the folder
  and library right-click menus, with its settings dialog, the copy-rename-organize command behind
  it and its strings in every language. Copy, move, paste, duplicate, rename, delete and importing
  presets, LUTs and camera profiles are unchanged. Edits on photos imported earlier keep working. A
  `settings.json` that still holds `lastImportSettings` keeps working; the key is dropped at the
  next save.

## 26.44.3 — 2026-10-31

### Added

- An active library filter now shows: the View button names it, and when it leaves the grid empty the grid says "No photos match" with a Show all action that clears it.

### Changed

- A `.lut.png` file named after a photo (`IMG.CR2.<camera>.<look>.lut.png`) is treated as that photo's companion: it is no longer listed or counted as a photo, and it follows the photo on move, copy, duplicate, rename and delete.

### Fixed

- Very high ISO photos from Bayer sensors show less of a red and blue cast in their deepest shadows. Noise below black was clipped on each sensor sample before demosaicing, which lifted dark areas and let white balance tint the lift; it is now clipped once, after demosaicing, in Argentum's rawler fork. Thumbnails are made again once. X-Trans sensors are unchanged. From RAWmakase `crates/rawmakase-decode/src/demosaic.rs` @ `4d3f6f8c`.
- Lens correction now uses the aperture and subject distance the photo was actually shot at. Auto was reading the aperture as 0, so a stopped-down photo got the lens's wide-open vignette profile and brighter corners, then changed when saved and reopened. Photos already saved in Auto pick up the right profile the next time they are saved.
- A photo whose LUT file is missing no longer renders black: it shows without the look. LUTs kept in memory are now limited to 32, about 100 MB.

### Removed

- Old panel arrangement data left by the removed Classic layout is cleared from saved settings; the two column widths are kept.

## 26.44.2 — 2026-10-29

### Added

- **A release checks its installers' size.** North star 7 calls installer size the smoke alarm:
  a release that grows it noticeably says why. Nothing checked it. Once every installer is
  attached, the release workflow compares each one (`.exe`, `.msi`, `.dmg`, `.deb`, `.rpm`,
  `.AppImage`) with the same file of the previous release and fails when one grew by more than
  3%, unless the release's notes have a line starting `Installer size:` saying why
  (`scripts/installer-size.mjs`). On real releases, 26.44.1 is within it (+2.4% at most) and
  26.43.1 would have been stopped (+3.8%).
- **An eye on Crop > Lens Correction.** Closed, the photo shows with no lens correction at
  all, the camera's own or a lens profile's: no distortion, colour fringe or vignetting fix.
  The pane's settings stay as they were, greyed out, and come back when the eye opens. It is
  saved with the photo like the Edit panel's eyes, so export and masks follow it; resetting
  the pane opens it again, and resetting the Edit panel leaves it as it is.

### Changed

- **Start-up no longer parses the RapidRAW Cloud sign-in SDK.** `tauri-plugin-clerk` (and the
  1.5 MB `@clerk/clerk-js` it brings) is now imported only inside `initAuth`, which returns before
  reaching it since Cloud is switched off (`src/argentum/noCloud.ts`), so it sits in its own chunk
  that never loads. The main script goes from 4.52 MB to 2.92 MB. `@clerk/react`, which nothing
  imported, is gone.

- **A release's notes open with the Download table on their own.** Once every installer is
  attached, the release workflow's last job writes the table from the files themselves: the file to
  pick for Windows, Windows on ARM and each Mac, which Linux file to pick, and the SmartScreen,
  macOS and `_tethering` lines (`scripts/release-downloads.mjs`, `.github/workflows/release.yml`).
  A missing installer stops it rather than linking nothing. Its test writes 26.43.4's table, as
  written by hand, from 26.43.4's files.
- **The `ag` commands are typed end to end.** `mods/dispatch.rs` lists every JSON command once,
  in a `commands!` table: its name, its argument struct, its answer type and its body. The table
  makes the match that routes each call, and a test (`mods/ag_contract.rs`) writes
  `src/argentum/ag.generated.ts` from the same table with ts-rs, as the engine's contract is
  written, so `ag('name', args)` in the interface is checked by name, argument and answer. A
  command renamed, an argument changed or an answer read as the wrong type no longer compiles.
  The 40 TypeScript types that restated Rust structs by hand are gone, along with 58 explicit
  `ag<T>` type arguments and the per-command JSON conversion in `dispatch.rs`. ts-rs is a
  development dependency only; nothing shipped compiles it, and no command's behaviour changed.
- **An `ag` command calls its module directly.** 28 functions in `mods/commands.rs` only passed
  their arguments on to another module (`highlights::save`, `editor_layout::theme`,
  `profiles::cameras`, ...); each `commands!` table line in `mods/dispatch.rs` now makes that call
  itself, and the forwarders are gone. `commands.rs` keeps the 14 commands with logic of their
  own. The profile library's "not ready yet" check moved beside the library, as
  `profiles::library_ready`. No command's behaviour changed.
- **Release builds: a matrix key nothing read is gone.** The Windows rows of `ci.yml`, `pr-ci.yml`
  and `release.yml` set `builds-args: '--bundles nsis'`, but the build passes `matrix.args`, so
  Windows has always built both installers, `.exe` and `.msi`, as the README lists. The rows now
  say what happens.
- **A pull request no longer re-runs CI because another one merged.** Changelog entries are now
  one file per change in `changelog.d/`, folded into `CHANGELOG.md` at release by
  `scripts/changelog.mjs` (towncrier's shape: the section in the file name), so open PRs stop
  conflicting with each other at the top of `CHANGELOG.md`. And a new push to a PR now cancels
  the run it replaces (`concurrency` in `app.yml`, `engine.yml`, `lint.yml`, `upstream.yml`,
  `dx12.yml`); runs on `main` always finish.
- **Release builds install the interface's packages from the lock file.** `build.yml` ran
  `npm install`, which may pick newer versions than `package-lock.json` and rewrite it, so a
  release could ship packages no check had seen. It now runs `npm ci`, as the lint job already
  does: exactly the locked versions, or the build stops.
- **Release builds check out one commit, not the whole history.** `build.yml` fetched every commit
  (`fetch-depth: 0`) for each of its twelve builds, and nothing in a build reads git: `build.rs`
  does not, and the one dependency that can (`built`, through `rav1e`) is built without git.
- **Colour constants are defined once.** The sRGB curve, the Rec. 709 luminance weights, the
  sRGB-to-XYZ (D65) matrix and both Bradford matrices now live only in the engine's `colour`
  module, and the app imports them; the 3x3 matrix helpers live only in `mods/profile_matrix.rs`.
  Twenty-odd pasted copies are gone. Every copy removed held the same numbers, clamping and linear
  segment as the definition it now uses, so no pixel changes. Two sRGB encoders that are not
  copies stay: `apply_linear_to_srgb` keeps light above white for HDR merges, and the raw tone
  analysis encodes without clipping first.
- **The engine's GPU tests run in CI.** `engine.yml` installed its software GPU (lavapipe) after
  `cargo test`, so every GPU test there, the parity tests that hold the engine's copies of the
  app's shaders to the app's among them, said it skipped and passed. The software GPU now comes
  first, and with `AG_REQUIRE_GPU` set a test that finds no GPU fails instead of skipping
  (`src-tauri/engine/tests/common/mod.rs`). The memory budget, which had a step of its own for
  this, runs with the rest.
- **Unused variables and untranslated text in the interface now fail the frontend check.** Two
  ESLint rules, `@typescript-eslint/no-unused-vars` and `i18next/no-literal-string`, were set to
  warn, and `scripts/check-frontend.mjs` counts errors only, so 35 unused locals and 11 literal
  strings got through unseen. Both are errors now, and `scripts/frontend-baseline.json` holds
  today's count per file: a new one fails, a removed one asks for `--update`.
- **The geometry part of every cache key is built in one place.** `hash_geometry`
  (`cache_utils.rs`) hashes the warp keys and the camera's built-in lens correction; the seven
  pasted copies of that loop and the nine places that folded the lens keys in afterwards are
  gone. The geometry and transform hashes now include the built-in lens correction themselves,
  so a mask that reads the warped picture is no longer reused from the other setting when the
  built-in correction is switched, and the export size
  estimate can reuse the preview's transformed picture again (it compared a hash without the
  lens keys against one with them, so it never matched). These keys live only in memory:
  nothing stored on disk changes.
- **The golden photos can fail a pull request.** The ten CC0 RAWs CI renders and holds to their
  references (`src-tauri/src/mods/look_check.rs`) ran with `continue-on-error`, so a photo whose look
  changed was reported and nothing stopped. Since the references were re-blessed on
  2026-10-26 they passed 26 runs in a row on CI's software GPU, 14 of them on main, so the step
  is now part of the required `App unit tests` check. A change meant to move a photo blesses it
  in the same pull request (`AG_LOOK_BLESS`, a row in `src-tauri/tests/look/LEDGER.tsv`). A sample
  that cannot be downloaded still skips the step rather than failing it.
- **The translation check can fail.** CI's `i18n:check` was advisory (`continue-on-error`), and
  on CI it never got as far as checking: i18next-cli needs Node 22 and the lint job ran Node 20.
  Run by hand, it failed on main for two reasons. Its extractor read every
  `t = useAgTranslation()` call as a key missing from these files (279 of them, Argentum's own
  strings, which TypeScript already checks against `src/argentum/locales/en.json`); it now leaves
  the `ag` namespace out. What remains is real: 330 missing keys or plural forms (Catalan, French,
  Spanish, Italian and Portuguese lack `_many`, Czech, Polish and Russian `_few` and `_many` on a
  few keys, every language but English `adjustments.basic.toneGroup`) and 207 plural resolutions
  that fall back to English. They are held in `scripts/i18n-baseline.json` by
  `scripts/check-i18n.mjs`: a new gap fails, and so does a fix until the baseline is rewritten
  (`--update`), the same rule as `scripts/frontend-baseline.json`. The lint job moves to Node 22,
  the release builds' version. `i18next.config.ts` becomes `.mjs` so the check can import it on
  any Node.
- **Only the interface language in use is loaded.** All fifteen translations were built into the
  main script, so every start parsed about 1.1 MB of text for the one language shown. English
  stays built in; each other language is its own file of the build, read when it is the language
  in Settings (`src/argentum/locales/languages.ts`, Vite's `import.meta.glob`, the dynamic-import
  pattern i18next documents). The main script goes from 2.92 MB to 1.80 MB. Argentum's renames
  (Subject shown as Object, `renames.ts`) are applied to each language as it loads, and a first
  start still picks the system's language from every translation, not only the loaded ones.
- **The lens makers are asked for once.** Every time Settings opened, its panel asked Rust for the
  lensfun maker list into a list nothing read; My Gear asked again when its section showed, and the
  Crop tab on every visit. The list never changes while the app runs. My Gear and the Crop tab now
  share the first answer (`src/argentum/lensfunMakers.ts`; a failed ask, the database still
  loading, is asked again), and the Settings panel's unread copy is gone.
- **No call to Google at start.** `index.html` linked Poppins from Google Fonts, so every launch
  asked fonts.googleapis.com for a stylesheet, and offline it failed. Nothing drew in Poppins: the
  Modern look sets the interface font to Segoe UI or the system font (`modern.css`), and a walk of
  the whole interface with every Poppins face declared requested none. The links are gone, so the
  window looks exactly as before. The UI walk no longer strips them (`scripts/ui-walk/server.mjs`).
- **The twelve desktop builds are defined once.** `ci.yml` and `pr-ci.yml` were the same
  manual-only workflow, and `release.yml` held a third copy of their 12-row matrix, so a new
  platform had to be added three times. The two manual copies are gone; `release.yml` also runs
  by hand from the Actions tab, which builds every installer without a release and keeps each
  build's files as an artifact for 7 days. The Download table job runs only for a release.
- **RapidRAW's AI models download through the shared model downloader.** Subject selection,
  Foreground, Sky, Depth, Relight, Inpainting, AI noise reduction and Photo tagging no longer keep
  their own copy of the model addresses and checksums, their own models-folder lookup, downloader
  and SHA-256 check (`ai_processing.rs`, about 280 lines): each asks `mods/model_catalog.rs` and
  `mods/model_download.rs`. Same folder, same file names, same checksums, so nothing already
  downloaded is fetched again; the sky model saved under its old name (`skyseg-u2net.onnx`) is
  still renamed rather than fetched, now also by Settings > AI models' Download. A download is
  streamed to a `.part` file and kept only once its checksum matches, instead of being held in
  memory, and its progress shows in Settings > AI models. The test that read `ai_processing.rs`
  to catch drifting copies is gone with the copies.
- **Super Resolution and Restore download through the shared model downloader.** Their models
  (`realesrgan_x2plus.onnx`, `realesrgan_x4plus.onnx`, `omnilens_swinir_aodlib_256.onnx`) are now
  defined once, in `mods/model_catalog.rs`, and fetched by `mods/model_download.rs` like the Text,
  Face and selection masks: streamed to a `.part` file and moved into place once its SHA-256
  matches. Same folder, same file names, same checksums, so nothing already downloaded is fetched
  again; a test now holds the catalogue to every file an earlier version saved. Their own copy of
  the addresses, the folder lookup and the checksum code is gone. A download started this way now
  also shows its progress in Settings > AI models.
- **One place names the models folder.** The selection masks and the graphics card runtime found
  `models` inside the app's data folder each in their own way; they now ask
  `mods/model_manager.rs` like every other AI feature (same folder as before). The catalogue's
  unused copy of the graphics card runtime's download address is gone, and the test that read
  `gpu_runtime.rs` to compare it is replaced by one that fails if any other file names the
  models folder itself.
- **A photo's sidecar name, virtual-copy path and file name are each defined once.** In Rust,
  `file_management.rs` holds `sidecar_for` (`IMG.CR2.agdata`, `IMG.CR2.a1b2c3.agdata`),
  `split_virtual_path` and the `VIRTUAL_COPY` and `SIDECAR_EXTENSION` constants; every place
  that built a sidecar name or split `?vc=` by hand uses them, `get_primary_sidecar_path` is gone,
  and the thumbnail folder has one resolver instead of two. In the interface, `argentum/paths.ts`
  holds `fileNameOf`, `physicalPathOf`, `isVirtualCopyPath` and `VIRTUAL_COPY`, which replace 24
  hand-written `?vc=` splits and 18 copies of "the text after the last slash" across 22 files.
  The filmstrip now shows the name of a photo whose file name contains `?` in full; it cut the
  name at the first `?`.
- **Argentum's own preferences share one shape.** Each one in `argentum-processing.json` is now a
  `Setting<T>` (`mods/ag_settings.rs`): its key and stored type, declared once by the module that
  owns it, read with `load` and written with `save`. The nine modules that paired a key string
  with their own JSON conversion (highlight recovery, raw decoder, TIFF depth, the Modern
  layout's panels, palette and text size, starred looks, recent folders, and two one-time
  markers) use it, and the compact slider gap moved from `commands.rs` beside the other layout
  preferences in `editor_layout.rs`. The file and every stored value read as before.
- **The engine's slider-tick budget no longer passes without timing anything.** Without a RAW it
  returned early and reported `ok`, which is what it did on every CI run. It is now `#[ignore]`d,
  so CI reports it as not run, and run by hand it fails when no RAW is set. It joins the app's
  speed check in the release steps (`docs/RELEASING.md`): CI's software GPU cannot hold a budget
  set on a real one.

### Fixed

- **Settings > My Gear says when a camera change fails.** Removing a camera profile, choosing a
  camera's default profile or forgetting a camera ignored a failure, so it looked like nothing
  happened; the error now shows under that camera, as a failed profile import already did
  (`src/argentum/MyCameras.tsx`). The profile and lens chosen for a newly opened photo log a
  failed question instead of treating it as "none found" silently (`newPhotoDefaults.ts`).
- **Import with "delete after import" no longer loses an XMP it could not copy.** The XMP beside
  an imported photo (which may hold another app's edits) was copied with its error ignored, and
  the source XMP was then deleted with the photo. A failed copy now stops that photo's import
  with an error before anything at the source is removed. The import's last step moved into
  `finish_import` (`src-tauri/src/file_management.rs`) so it is tested on its own.
- **A crash while saving can no longer cut a file short.** A photo's edit (`.agdata`), the
  settings, Argentum's own preferences, albums, presets, the window position and a photo's XMP
  were written in place, so a crash, a full disk or a killed process mid-write could leave a
  short or empty file: the whole edit or every setting gone. They are now written to a temporary
  file beside the target and swapped in with one rename once complete; until then the old file is
  untouched (`src-tauri/src/mods/atomic_write.rs`, on `tempfile`'s `persist`, already a
  dependency). A file a virus scanner or viewer holds for a moment is retried for about a second.
  Saves that failed silently (an XMP rewrite, a sidecar after an XMP sync or a heal, the settings
  migration) now log a warning.
- **The Export tab shows the estimated file size again, and the watermark preview takes the
  photo's shape.** Both waited for the Export panel to be open in the Classic layout's panel
  slots, which the Modern window never fills, so the estimate never appeared and the watermark
  preview kept a default 16:9 frame.
- **The Light palette now has light notifications and a light curve histogram.** Both still
  followed the old Classic theme, which Settings can no longer change, so on Light the
  notifications' close button and timer bar stayed dark and the histogram behind Curves stayed
  as faint as on a dark background. They now follow the palette chosen in Settings > General >
  Theme.
- **Starred looks and a photo's snapshots are no longer wiped after a failed read.** When the
  starred looks could not be read they showed as none, and the next star wrote that one star over
  the whole list; a photo's snapshots that could not be read (or had not been read yet) were
  replaced by the next snapshot taken. Both now write only after a successful read
  (`src/argentum/looks/looksStore.ts`, `src/argentum/snapshots/snapshotsStore.ts`, with tests).
- **Focus stacking and panoramas no longer crash the app on an odd frame.** A frame with a NaN
  pixel (blank or broken) made focus stacking panic while sorting (`focus_stacking.rs`, two
  sorts now use `total_cmp`), and two panorama photos whose match could not be inverted
  (degenerate points) panicked instead of saying so: the panorama now stops with "Photos 1 and 2
  could not be placed against each other." (`panorama_stitching.rs`). Same pixels otherwise.
- **E (Export) and I (Info) open the right panel again when it is hidden.** They opened the left
  column instead, by the Classic layout's panel places, and left the tab they chose out of
  sight; Export from a thumbnail's menu did the same. The folders key no longer switches the
  right panel back to Edit. Where each panel shows is now one list
  (`src/argentum/modern/panels.ts`), which the tab strip and every key and menu read.
- **A thumbnail no longer shows an edited photo as unedited.** The grid read a photo's sidecar on
  its own: if one key did not read (snapshots in an older shape, say), it took the whole photo as
  unedited with no rating, while the editor kept the edit. Thumbnails and their cache key now read
  the sidecar the way the editor does, key by key, and only look: nothing is copied or rewritten
  while browsing (`peek_sidecar` in `src-tauri/src/exif_processing.rs`, on `salvage::readable`).
  Affected photos redraw their thumbnail once.
- **Settings > Reset Layout no longer hides the Camera section.** It reset the layout as if the
  machine could not tether a camera, so the left column's Camera section went until the next
  start. The left column now shows it wherever tethering is supported, whatever an older saved
  layout says.
- **The UI walk's stub answers Auto Adjust as the app's backend does.** It answered null, a value
  the real command never returns, so pressing Auto Adjust Image in the walk showed an error
  message that users never see.
- **The UI walk (`npm run check:ui`) gives the same verdict on a busy machine as on an idle one.**
  A step now waits for the work the app puts off a moment (the History written 600 ms after a
  change, a photo's EXIF read 500 ms after it shows) before the next begins, so each backend call
  is listed under the shortcut that made it rather than one or more steps later. The app's
  messages are recorded and closed where they show; the walk looked for a class the app's toasts
  no longer carry and never saw one. A slow start fails the walk in CI only, where the machine runs
  nothing else; elsewhere it is printed with the limit CI holds it to.
- **The UI walk reports every command its stub does not answer.** Each page load started the list
  anew and the walk read it once per chapter, so 14 of 21 such commands went unreported. The stub
  now answers all 21 as the app's backend does: null for the 17 that return nothing or None, and a
  path, a size or a log file's location for the other four.

### Removed

- **The interface's Android branches.** The Android back-button handler, the library's floating
  import button, the Android defaults (small thumbnails, recursive library), the Android file
  pickers (no type filter, content-URI names) and export (no save dialog), the internal library
  root, and the "Disabled on Android" renderer note are gone, with three strings that only Android
  showed. Windows, macOS and Linux behave as before.
- **The Android project inherited from RapidRAW.** No Argentum build has ever targeted Android,
  and nothing compiled it since the fork. `src-tauri/gen/android` (42 files), the Android-only
  crates in `src-tauri/Cargo.toml` (`ndk-context`, `jni`, `rustls-platform-verifier`,
  `include_dir`) and `build.rs`'s download of ONNX Runtime for Android are gone. Desktop builds are
  unchanged. The tag `android-last` marks the last commit that still has all of it.
- **The app's Android code.** `src-tauri/src/android_integration.rs` (644 lines of JNI for content
  URIs, MediaStore and the Android context) and every `cfg(target_os = "android")` branch it fed:
  Android settings defaults, gallery and Downloads export, embedded lens database, content-URI
  import of photos and LUTs and their LUT cache, the internal library root, and the mobile entry
  point. Two commands only Android called are gone with it: `resolve_android_content_uri_name` and
  `get_or_create_internal_library_root`. Windows, macOS and Linux run the same code as before.
- **The Android steps of the release build.** No row of the build matrix sets `mobile`, so
  `build.yml`'s Android steps (JDK, SDK, NDK, signing, the APK build and its uploads, about 100
  lines) never ran. They are gone, with the `mobile` input. The Android app itself
  (`src-tauri/gen/android`, `android_integration.rs`) is untouched until its own decision.
- Window state the Classic layout used and nothing reads any more: the panel drag flag and the
  folder tree's handling of it, `renderedPanel`, `slideDirection`, the library export panel's
  visibility, the compact editor height override, `isPanelVisible`, and an unused copy of
  `formatBytes`. The Export panel's "library" mode is now an explicit prop instead of being
  inferred from a close callback. Nothing changes on screen.
- **RapidRAW's old Presets panel and LUT picker** (`PresetsPanel.tsx`, 1,395 lines;
  `LUTControl.tsx`, 512 lines). Nothing could open either: the Looks tab shows Looks, and the LUT
  block left Effects when Looks arrived. Presets, LUTs and their files are untouched; Looks reads
  them as before. The interface bundle is 21.7 KB smaller.
- **Four unused pieces of code.** darktable's sigmoid tone curve (`mods/sigmoid.rs`), ported
  and then reverted, which nothing called; the hand-run survey of clipped highlights in
  `mods/highlights.rs`, which measured photos before highlight recovery was built and has no
  other use; the internal command `list_camera_profiles`, which the interface never called; and
  `src/i18n/update_translations.py`, a script for strings of the removed cloud features that
  nothing runs. No change in the app.
- **Interface code nothing could show.** The Classic Settings page's own header, category tabs,
  theme list and folder-count switch (the Settings window lists its own sections and palettes);
  the hidden chart button and waveform copy inside the Adjustments and Masks panels (the
  Histogram above them is the one copy); two `renderPanel` cases the right column answers
  first; and the per-tool show/hide eye, whose context nothing ever provided. No change in the
  app.
- **RapidRAW's live AI denoise base (`ai_denoise.rs`, 516 lines).** It was not taken at the 1.6.6
  release review: nothing generated its denoised base or set its cache folder, so it had nothing
  to blend and every photo loaded as it was, even an edit carrying its `aiDenoiseEnabled` flag
  (from a RapidRAW 1.6.6 preset). The image loader, export and thumbnails no longer ask it; their
  `prepare_base_image` was only `composite_patches_on_image` and is gone too. Denoise Image (the
  dialog) and its model are unchanged.
- **Two leftovers of RapidRAW's tree.** ESLint and Prettier no longer skip `src-tauri/rawler`, a
  folder that has not existed since rawler became a Cargo dependency. The Linux `.rpm` no longer
  declares `Provides: rapid-raw`, RapidRAW's own package name, so a package manager cannot take
  Argentum for RapidRAW (`src-tauri/tauri.linux.conf.json`).
- **`simple-icons` (23 MB installed) for one glyph.** The Community page's GitHub link drew the
  package's GitHub mark; that one path is now inline in `CommunityPage.tsx`, with its source (CC0),
  and drawn the same way. One npm package fewer.
- **Five settings no control could change, and the code that read them.** "Require matching EXIF"
  and "Group edited files" for RAW+JPEG grouping (grouping now always works as their defaults did:
  same name, edited files included), and RapidRAW's three baseline exposure settings, whose only
  reader always answered 0 EV, so its whole chain (the auto-adjust and thumbnail calls included)
  did nothing. A `settings.json` that still holds any of the five keeps working; the keys are
  dropped at the next save. Also nine store fields and actions nothing used. No change in the app.
- **2.4 MB of images nothing showed.** The three theme splash photos (`public/splash-*.jpg`, 2.36
  MB in every installer) and the `splashImage` field nothing read since the start screen went;
  `public/tauri.svg`; `public/vite.svg`, the template favicon (the icon link is now an empty
  `data:` URL, so the window asks for no file); `src/assets/react.svg`; and in `src-tauri/icons`,
  the Android and iOS icon sets (the Android project keeps its own in `gen/android`) and three
  unused preview PNGs. 44 files, 3.37 MB of the repository; the built frontend goes from 7.31 MB
  to 4.95 MB.

## 26.44.1 — 2026-10-27

### Added

- **Face mask: pick the parts of every face.** Masks > AI Selections > Face (after Text, as in
  RapidRAW 1.6.7) finds every face in the photo and masks the parts picked under a drawn face:
  face skin, body skin, eyebrows, eye whites, iris and pupil, lips, teeth, nose and hair. It
  starts with face skin; the mask follows half a second after the last pick, and changing parts
  on the same photo only redraws. From RapidRAW 1.6.7 (`face_masking.rs` @ `07ef9211`, smoother
  edges `49beb431`, the picker `FacePartsIllustration.tsx` @ `d3f1f4f1`): EfficientSAM3 with
  their stored "face" prompt finds the faces, MediaPipe's face landmarks and selfie multiclass
  segmenter (Google, Apache 2.0) draw the parts, and the colour guided filter fits them to the
  photo. In `src-tauri/src/mods/face_mask.rs` and `src/argentum/selection/FaceParts.tsx`; stored
  as the Subject mask stores its own (`agSelection: "face"`, the parts as `agParts`). Its five
  files download the first time, after asking, and are listed in Settings > General > AI Models
  as "Face masks": 226 MB, of which 205 MB is EfficientSAM3's image encoder and decoder, shared
  with the Text mask and now loaded once for both (`esam3.rs`). The selection, Text and Face
  models now share one file check (`model_download::status` and `verify`).

- **Text mask: type what to select.** Masks > AI Selections > Text (after Depth, as in RapidRAW
  1.6.7) opens a box: type "car", "water" or "person", press Enter or Generate Mask, and the mask
  covers it, named after the words. Nothing found says so. From RapidRAW 1.6.7 (`ai_processing.rs`
  @ `211ef559` text masks, `ebe1d4a2` edges and detection; the cursor starts in the box as
  `59024136` has it): EfficientSAM3 EV-M finds the words, a colour guided filter fits the mask to
  the photo's edges, and something small in the photo gets a second, closer look. Engine
  `src-tauri/src/mods/esam3.rs` (their encoder, decoder, zoom and filter), the mask
  `src-tauri/src/mods/text_mask.rs` (the words, one encoded photo kept, unloaded when idle like
  the selection models) and `src/argentum/selection/TextWords.tsx`; stored as the Subject mask
  stores its own (`agSelection: "text"`, the words as `agWords`), so it renders through their
  Foreground code. Its four files (387 MB: image encoder, decoder, text encoder, CLIP's word
  list) download the first time, after asking, and are listed in Settings > General > AI Models as
  "Text masks". CLIP's word list is Photo tagging's too: deleting either entry now keeps a file the
  other still has whole (`model_manager`). Measured on three 32 MP photos, on the processor: 2 to
  3 s per word when nothing is found, 4 to 11 s when something is (the first word on a photo
  also encodes it).

- **RAW decoder: rawler or FlashRaw.** Settings > Processing > RAW decoder picks the program that
  reads RAW files, and a photo can use its own, first in Edit > Profile (saved in its edit as
  `rawDecoder`; a virtual copy follows its original, whose decode it shares). rawler stays the
  default. FlashRaw (`flashraw` 0.1.1, crates.io, MIT or Apache-2.0) unpacks the sensor data
  faster, inside rawler's reading of the file, so the levels, white balance, colour matrices and
  crop stay rawler's: on Canon CR3 and CR2, Fujifilm compressed RAF, Olympus ORF, Panasonic RW2
  (v8) and Pentax PEF its pixels are identical to rawler's and the app's develop of them is
  identical too (dE2000 0.000 on 10 files from eight bodies), with the decode 1.5 to 3.4 times
  faster. Every other file opens with rawler, and the photo's row says so: DNG (rawler
  reads a DNG's pixels even for its metadata, so FlashRaw on top is slower), Sony (no gain on
  lossless, slower and not identical on compressed), Canon sRAW (converted differently), Nikon (one
  count off, which tips photosites across the clipping point) and any format not measured yet.
  Engine `src/flashraw.rs` (the format list and the decode, pinned to 0.1.1), app
  `src-tauri/src/mods/raw_decoder.rs` (the choice, the setting in `argentum-processing.json`) and
  `src/argentum/RawDecoder.tsx` (both rows). Switching decodes the open photo again, as highlight
  recovery does (`src/argentum/redecode.ts`, now shared by both). A test compares FlashRaw's image
  with rawler's, every field and every sample, on the RAWs given to it; CI runs it on the golden
  photos.
- **Canon EOS R8 Mark II photos open.** Its RAW files carry a version of Canon's colour data
  (ColorData 67) that the RAW decoder did not know, and the decoder had no entry for the body,
  so they most likely failed to open. Version 67 keeps the white balance where version 64 has it
  and the black and white levels where versions 64 to 66 do, as RAWmakase measured against
  Adobe DNG Converter 18.7, and the body takes the EOS R8's colour matrices, as Adobe gives it.
  From RAWmakase `crates/rawmakase-raw/src/vendor/canon_cr3.rs` and `data/raw-matrices.toml` @
  `3c54413` (MIT), in our rawler fork as `e865df57` (`akhater/RapidRAW-DngLab`, branch
  `feat/canon-r8-mark-ii`, on `930e6ce2`), with a test on a version 67 record. Not checked on a
  real file: none is public yet.
- **Undo when a rated, flagged or colour-labelled photo leaves the library's filter.** With the
  library showing only some photos (three stars and up, picks only, a colour), changing the active
  photo so it no longer matches still hides it at once, and now a pop-up says so with an Undo
  button. Undo puts back the previous rating, flag and colour label of every photo changed, on
  disk too, and they reappear; the filter stays as it is. Tag changes do not offer it. From RapidRAW
  `src/components/ui/FilterExitToast.tsx` and `src/hooks/useLibraryActions.ts` @ `4eb6b2da`, with
  `18ebf030` (undoing a rating on a rated and rejected photo sends the reject flag again, since
  setting a rating clears it on disk), in `src/argentum/filterExitUndo.ts` and
  `src/argentum/FilterExitToast.tsx`; their strings in all 15 languages.

### Changed

- **Two more checks before anything merges.** A compatibility corpus (#217) holds synthetic
  `settings.json` and `.agdata` files from each release to a strict parse that keeps every key,
  and pins what the GPU is given for a synthetic image. A UI walk (#218, `npm run check:ui`)
  clicks every menu, tab, Settings section, context menu and default shortcut in a headless
  browser, fails on console errors or raw translation keys, and commits what it reached
  (`scripts/ui-walk/`), so a deletion shows exactly what went. The two issues it first allowed
  are fixed (#219): the metadata panel's Refresh button no longer mounts into a heading that has
  text of its own, and the RGB readout's tooltip has its own string.
- **The camera's own lens correction turns about the lens's optical centre and is framed as
  Lightroom frames it, from the next time it is switched on.** As RAWmakase 0.4.6 reads it
  (`52da1bf`, MIT), each correction is measured from where the camera's data or Adobe's own
  output places the optical centre: a Nikon Z body's NEFInfo record 8, a DNG's opcodes their own
  centre with the radius as the DNG SDK normalizes it, Olympus, Panasonic and Samsung the default
  crop's centre, the rest the image centre (RAWmakase's record of the golden photos: 12 px right
  of the centre on a Z 9, 21 px left on a Pixel 6 Pro). It zooms only as far as green's samples
  for the photo's edge need to stay inside, as Adobe's warps do, so neither a distortion ratio
  above 1 inside the frame nor red and blue reaching past the corner zoom in (RAWmakase: a Z5 II
  photo in DX crop from 33 px off Camera Raw to 0.15 px). The camera's lateral CA turns about the
  same centre in the warp. Fujifilm's, Sony's and Canon's tables stay centred on the developed
  image as before: RAWmakase centres them on its decoded image, which the RAW decoder here
  frames differently for those bodies. An edit that already applies the correction keeps the
  tables it was saved with, and with them its centre and framing, so no saved photo moves.
  Engine `rm_lens_builtin.rs` (`centre`, `reach`, `fill_scale`, `LensMap`),
  `rm_lens_builtin/nikon.rs` and `dng.rs`, `develop.rs` (`developed_frame_px`), app
  `image_processing.rs`. The golden photos' check against RAWmakase's record compares in pixels
  now (`look_check/lens_baseline.rs`, with the record's decoded image and default crop in
  `rm_lens_baselines.tsv`): the Olympus, Nikon Z 9, Pixel 6 Pro and DJI photos match it, and the
  Sony, Fujifilm and Canon ones are held to what they measure apart today (0.7 to 6.1 px at the
  centre).
- **Basic inpainting and the Quick Eraser keep the texture around what they remove.** The fill
  model works on at most 768 by 768 pixels; on a larger area it used to be scaled back up from
  there, so a removed wire or person left a soft, smeared patch on a sharp photo. Each filled
  pixel now also takes the fine texture of the spot the fill matches nearby, at full size, and
  the model sees areas that are not square at more of their resolution. On five test RAWs, three
  removals each, the fine texture inside the 11 removals the model had to shrink went from a
  median of 45% of the texture around them to 88% (the lowest from 8% to 53%), and the step adds
  at most 0.2 s to a fill that takes 5 to 20 s. Small removals, which already ran at full size,
  keep the same texture, though not the same pixels. Removals already made keep their pixels;
  nothing outside a removal changes.
  From RapidRAW `src-tauri/src/ai_processing.rs` @ `b407d348` (`lama_patch_match`,
  `catmull_rom_sample`, the texture transfer in `run_lama_inpainting`).
- **A new Quick Eraser grows its selection further by default.** It starts at Grow 150 instead
  of 75, as RapidRAW 1.6.7's does, and the Grow slider goes up to 200.
  Feather stays at 75. Erasers already in an edit keep their own values. From RapidRAW
  `src/components/panel/right/AIPanel.tsx` and `src/utils/maskUtils.ts` @ `b407d348`, the part
  of that commit left out of the inpainting change above.
- **Fog, Lens blur and Relight read their depth and surface maps unshaded when the camera's own
  lens correction is on.** The maps are warped with the photo so they stay aligned, and the
  lens database's vignetting and colour fringing were already left out of that warp. The
  camera's own correction (Crop > Lens Correction) still brightened the maps towards the corners
  by its vignetting gain and sampled their channels apart by its lateral CA, so Fog and Lens blur
  read the corners at the wrong distance, and Relight's surfaces faced the wrong way there. Now
  only its distortion moves the maps, as with the lens database. This changes
  Fog, Lens blur and Relight on photos whose camera correction has vignetting or CA tables,
  edits already made included. Measured on the golden photos with the correction on, at 1600 px
  (the depth model's map is 518 px wide; the corners are the four boxes 15% of the width and
  height): the depth map moved by a mean of 3.8 to 29 levels of 255 on the Fujifilm X-T30 III,
  Nikon Z 9, Canon R5 Mark II and R6 Mark III and the DJI DNG (10 to 37 in the corners), 0.5
  on the Sony A7 IV (up to 205 on 1.6% of the corner pixels), 0.007 on the Olympus E-M10 IV
  (CA only) and 0 on the Pixel 6 Pro (distortion only). On those six, Fog 50 moved by a mean
  dE2000 of 0.10 to 0.98 (0.095 to 0.69 in the corners), Lens blur 50 by 0.001 to 0.13 (a few
  pixels up to 18), and Relight with one light, on a surface map made from the depth
  map's slope, by 0.10 to 1.25 (0.21 to 4.1 in the corners, the most on the DJI DNG).
  `effect_maps.rs` (`effect_map_geometry_params`), where `local_warp_rotations` already did
  this for the normals' turn.
- **Paste, Reset and Auto lens correction on a selection redraw its thumbnails sooner.** Each
  photo's thumbnail now starts as soon as its edit is written, not after the whole selection's,
  and a thumbnail whose photo and edit are unchanged (the same settings pasted again, a photo
  reset twice) is reused instead of drawn again, as browsing a folder already does.
  Paste now finishes writing every photo's edit before it reports back, so the lens settings the
  editor reads after a paste are the pasted ones; before, it could read them first. Auto adjust
  and Auto straighten on a selection map each file instead of copying it into memory. From
  RapidRAW `src-tauri/src/file_management.rs` @ `cabc73a4` (`update_sidecars_and_thumbnails`,
  `run_batch_workers`), adapted: the thumbnails are drawn on the app's shared pool, so batches
  running at once (with Auto-sync on, every pause of a slider starts one) never decode more
  photos at a time than before. Its worker count limited by memory, from an earlier RapidRAW
  commit, is not taken.
- **Copy settings works with several photos selected.** Right-click one photo of a selection and
  Copy settings takes that photo's settings; it used to be greyed out. With one photo selected
  nothing changes. From RapidRAW `src/hooks/useAppContextMenus.ts` @ `2ce74721` (its bottom-bar
  half went with the Classic layout).
- **Right-click menus are as wide as their longest label,** 256 to 320 px (submenus 224 to 288),
  instead of a fixed 256 (224) px that wrapped or cut long labels and translations. From
  RapidRAW `src/context/ContextMenuContext.tsx` @ `a6664bd2` (its menu sizing only; that
  commit's Denoise and Negative toggles are not taken).
- **The translation check also flags a translation that drops a `{{placeholder}}`** its English
  has. None does today; the check stays advisory in CI. From RapidRAW `src/i18n/check-runtime.mjs`
  @ `1c97bfd2`.
- **A DNG's white balance, levels and size are read without decoding its pixels.** Opening a DNG
  reads its as-shot white balance, and DNG Standard and the decode scale read its levels and size,
  each through rawler's metadata-only pass, which for a DNG decoded the whole sensor anyway. It
  now stops at the metadata, as it already did for every other format; the values read are the
  same. From RapidRAW's rawler fork, `rawler/src/decoders/dng.rs` @ `9dbcc565`, in ours as
  `930e6ce2` (branch `fix/rapidraw-167-em1x-dng-dummy` of `akhater/RapidRAW-DngLab`).
- **A RAW's colours come out as the DNG spec builds them, for edits made from now on.** rawler
  turned a RAW into colour with its daylight matrix, scaled so the shot's white came out white,
  which is exact only in daylight. A new edit now inverts the camera's matrix, takes the shot's
  white and adapts it to D65 with Bradford, and for a camera that has both an incandescent and a
  daylight matrix mixes the two for the shot's light, so tungsten and stage light lose the
  magenta the daylight matrix gave them. Against the camera's own JPEG, measured on five test
  RAWs as the app renders a new edit: the hue error in clearly coloured areas falls from 4.9 to
  2.8 degrees on a 5D Mark II sRAW portrait, 8.2 to 3.6 on a 5D Mark II hedge and 3.0 to 1.3 on
  an R6 Mark III beach, and stays within 0.2 on two other R6 Mark III photos; saturation is
  unchanged. The colour moves by CIEDE2000 mean 0.02 to 0.27 on the R6 Mark III and 0.8 to 1.3
  on the 5D Mark II. **An edit saved before keeps exactly the colour it had**: the change is a
  3x3 correction in the same place a camera profile's is, the identity for an edit without the
  new `agDngColour` mark, which new edits, Reset and photos with no edit get, as RapidRAW 1.6.6
  marked `baselineExposure`. Copy settings and presets do not carry it. A chosen camera profile
  replaces the matrix as before; a monochrome or four-colour sensor, and a linear DNG whose
  calibration Linear RAW Processing skips, keep rawler's colour. Thumbnails are redrawn once.
  From RapidRAW `src-tauri/src/white_balance.rs` and `src-tauri/src/raw_processing.rs` @
  `3f5345a5` (`camera_to_srgb`, the dual-illuminant matrix); applied after the decode in ours,
  `mods/dng_colour.rs`, through `mods/profile_correction.rs`.
- **The golden photos check the camera's own lens correction against RAWmakase's record of
  it.** Argentum's readers of the distortion, colour fringing and vignetting tables each make
  stores in its RAW files are copied from RAWmakase's, and RAWmakase records what its decoder
  reads from each raw.pixls.us file. On the ten golden photos (eight carry a correction) the run
  now compares our reading with that record part by part, within 1e-6 (RAWmakase's two records,
  the correction applied from the file and the stand-in for a lens profile, taken together; the
  name shown for the source is not compared), and reports any part that differs. `src-tauri/tests/look/rm_lens_baselines.tsv` is generated from RAWmakase
  `tests/corpus/dataset/pixls-decode.json` @ `151fdf86` (v0.4.6, MIT) by `node
  scripts/rawmakase-lens-baselines.mjs <release>`, held to its source by
  `scripts/test-rawmakase-lens-baselines.mjs` and watched by check:sources. Two fields Argentum's
  reader does not carry are left out by name: the optical centre (until the framing copy adds it)
  and a DNG's gain maps (applied in the decode). The comparison is
  `src-tauri/src/mods/look_check/lens_baseline.rs`.
- **Settings says what is true today.** About no longer says Argentum keeps taking RapidRAW's
  releases (merging stopped at 1.6.6; later releases are harvested by hand) and says where its
  tools come from. Known issues drops click-to-select masking, which more clicks refine since
  26.43.1, and says colour is measured on two cameras, not one. My Cameras points to
  Edit > Profile for a photo's profile. Controls names the tabs the keys open (D Edit, R Crop,
  P Looks, M Masks, K Retouch, E Export, I Photo info) instead of the panels of the old window,
  and Reset Layout says what it resets. English only; other languages keep their wording.
  The Roadmap lists what shipped since 26.43.1 (masks in one click, B&W, Looks and Snapshots,
  History that stays, the camera's lens correction, FlashRaw). Credits gains the libraries and
  models that came with RapidRAW (rawler, lensfun, LaMa and the rest), which the app had not
  shown since 26.37.11, and the presets' source; CREDITS.md gains the groups only the app had.
  `src/argentum/locales/`, `knownIssues.ts`, `roadmap.ts`, `credits.ts`.
- **The camera table, B&W's chart and Color Grading's curves name RAWmakase v0.4.6**
  (`151fdf86`), regenerated by the same three scripts. The camera table gains one body, the
  Canon EOS R8 Mark II (exposure offset +0.25 EV, levels 512 / 16384 / 16383), 280 bodies now;
  no other row moves. The chart's and the curves' sources did not change, so only their Source
  lines move. The tests that pin the table's size follow it (280 bodies, 59 with Canon levels).
- **check:sources watches FlashRaw's releases.** The engine pins FlashRaw to one version
  (`src-tauri/engine/Cargo.toml`, 0.1.1 today) because a new one is measured against rawler's
  image before it is used. `npm run check:sources` now warns when a release newer than the pin is
  tagged at github.com/ybouane/flashraw, as it does for RapidRAW and RAWmakase.
  `scripts/check-sources.mjs`, tested in `scripts/test-check-sources.mjs`.

### Fixed

- **Fog, Lens blur and Relight follow the camera's lens correction when it is switched.** Their
  depth and normal maps are warped with the photo and kept in memory, keyed by the edit's
  geometry. That key left out the switch in Crop > Lens Correction for the camera's own
  correction and its tables, so after toggling it the effects kept the map warped the old way
  until the app restarted. The key now folds them in, as the preview's geometry caches already
  do (`effect_maps.rs`, `effect_map_key`).
- **A camera Adobe profiles under another body's name is offered those profiles.** The Lumix
  G97 and G95D have the G99's sensor, and Camera Raw installs only "Panasonic DC-G99" profiles
  for them, so an Adobe profile imported into the library was not listed in Edit > Profile for
  those bodies, and one carried over by Copy settings or a preset was dropped at render. The same
  for the Olympus E-M10 Mark III S (profiled as the Mark III), Samsung's SM-G965F (the Galaxy
  S9+) and Huawei's VOG-L29 (the P30 Pro). The table also holds the G99D, the G99 II and an "OM
  Digital" make, which the RAW decoder does not name that way today. The names are RAWmakase's
  (`data/adobe-camera-names.toml` @ `151fdf86`, v0.4.6, MIT), each checked there against what
  Camera Raw installs, kept as `src-tauri/src/mods/adobe_camera_names.tsv` and regenerated from
  each RAWmakase release by `node scripts/rawmakase-camera-names.mjs <release>`; `check:sources`
  warns when one is out. A name still has to match in full, with the maker known: the G97 does
  not take the G9's profile.
- **Settings > AI and models no longer offers RapidRAW's Cloud.** Its tile was hidden from the
  General page only, so once the Modern window gave the AI card a section of its own (26.43.1) it
  showed again, with a sign-in for a service Argentum switched off in 26.41.6. The tile, its
  sign-in panel and the hiding workaround (`NoCloudTile.tsx`) are gone, and a provider saved as
  Cloud reads as the built-in AI when settings load (`app_settings.rs`).
- **Relight lights a rotated or warped photo from the right side.** Relight reads which way each
  surface faces from a map made on the photo as it came from the camera. Crop > Transform
  (rotate, perspective, distortion) and lens correction moved that map's pixels with the photo
  but never turned the directions stored in them, so on a photo turned 30 degrees in Transform a
  lamp lit surfaces as if it stood 30 degrees away from where it was placed. The directions now
  turn with the picture at each pixel. A photo with no Transform and no lens correction gets
  exactly the same map as before. From RapidRAW `src-tauri/src/effect_maps.rs` @ `f3e9fe4f`
  (`local_warp_rotations`, `rotate_normal`); ours adds that the camera's own lens correction
  turns the map by its distortion only, not its colour fringing or shading. Thumbnails are
  redrawn once.
- **A photo rewritten under the same name opens as it is now, not as it was.** The app keeps the
  last few photos it decoded (Settings > Processing > Decoded Image Cache) and served them by file
  name alone. A tethered camera that reuses names such as `capt0000.nef`, a file replaced from
  outside the app, or a change to Linear RAW Processing kept showing the old pixels until the
  photo dropped out of the cache or the app restarted. Each kept photo now remembers the file's
  size and modification time and the settings it was decoded with (highlight compression, colour
  noise reduction and sharpening while loading and whether they apply to non-RAWs, Linear RAW
  Processing, Apple RAW 9, highlight recovery), and is reused only while all of them match. The
  settings that already emptied the cache when changed still do; now a photo still decoding at
  that moment cannot slip back in with the old setting either. Any other setting leaves the cache
  alone, so reopening an unchanged photo is as instant as before. From RapidRAW
  `src-tauri/src/cache_utils.rs` and `src-tauri/src/image_loader.rs` @ `e11750e7`
  (`DecodeFingerprint`); highlight recovery is ours. Not taken from the same commit: one decode
  shared by two callers, and RapidRAW `9be01048` (full-size previews reusing the cache). Our
  cache has no memory limit yet, and they would keep more full-size photos in it.
- **Searching for a tag such as "summer" or "family" finds it.** A search tag that started with
  an EXIF field's name was read as a query on that field, so "summer" searched for a shutter
  speed of "ummer" and found nothing. A field now counts only with a colon, an operator or a
  space after it: `iso:>800`, `f:<=2.8` and `camera sony` work as before. From RapidRAW
  `src/hooks/useSortedLibrary.ts` @ `1c2f1d64`, adapted: theirs drops the space form.
- **Opening a folder expands the folder tree under its own root.** With `D:\Photos` and
  `D:\Photos2` both added, a folder in `D:\Photos2` was expanded under `D:\Photos`. A root now
  matches on whole folder names, and the deepest one holding the folder wins. From RapidRAW
  `src/hooks/useAppNavigation.ts` @ `d6d90783`.
- **The red mask overlay goes away once the pointer is on the photo.** Hovering a control in the
  Masks panel shows its mask in red, and a control scrolled away or removed from under the
  pointer could leave it on. From RapidRAW `src/components/panel/Editor.tsx` @ `2fa31148` (its
  mask half).
- **A tooltip whose text changes while it shows follows the change,** instead of keeping the old
  text until the pointer leaves. From RapidRAW `src/components/ui/GlobalTooltip.tsx` @
  `d2b3ff42` (its tooltip half).
- **Olympus E-M1X photos have their right colours.** Its RAWs were decoded with the colour
  filters' layout reversed (BGGR instead of RGGB), so red and blue came out of the wrong
  photosites. RapidRAW 1.6.6 already had this fix; our rawler fork was branched before it. Now
  corrected with rawler's FlashRaw decode too, which takes the layout from rawler. From
  RapidRAW's rawler fork, `rawler/data/cameras/olympus/e-m1x.toml` @ `a32bc1ff` (upstream
  dnglab has RGGB too), in ours as `46c6e55a`; rawler is now pinned to `930e6ce2`.

### Removed

- **Render code that could never run:** the old CPU preview encode's 22 lines after the `return`
  to ours (`apply_cpu_default_raw_processing`, the crate's only `allow(unreachable_code)`), and
  two tone maps nothing calls in `shader.wgsl` (`legacy_tonemap`, `no_tonemap`). No pixel
  changes.
- **Tauri's HTTP plugin** (`tauri-plugin-http`), which only RapidRAW Cloud's store would call, and
  that store never starts. 19 crates fewer in `Cargo.lock` (846 to 827), among them a second copy
  of `reqwest`. Downloads (AI models, camera profiles) use the app's own `reqwest` and the update
  check the window's `fetch`; both are unchanged.

## 26.43.4 — 2026-10-25

### Added

- **Correct new photos, per lens.** Settings > My Gear > My Lenses has a "Correct new photos"
  switch on each lens. Every photo opened now adds its lens to the list (before, only Auto did),
  switched off. Switched on, a RAW photo from that lens with no saved edit opens as if Auto had
  been pressed in Crop > Lens Correction: the lens database's profile when it knows the lens, and
  the camera's own correction when the file has one. Off is the app as before, and a photo with an
  edit is never touched. `src/argentum/newPhotoDefaults.ts`; the backend's `lens_builtin` now says
  whether the photo has a saved edit (`fresh`), and `MyLens` keeps the switch (`correctNew`).
- **A camera profile for new photos, per camera.** Settings > My Gear > My Cameras has "New photos
  open with" on each camera that has profiles: Built-in, or one of its profiles. A RAW photo from
  that camera with no saved edit opens with it; a photo with an edit keeps its own, so choosing
  one never changes a photo already worked on. Removing the profile sets the camera back to
  Built-in. Kept in the camera list (`cameras.json`, `defaultProfile`); matched to a photo's EXIF
  model the way profiles are (`src-tauri/src/mods/profiles.rs`), applied in
  `src/argentum/newPhotoDefaults.ts`, with a test.
- **The version beside the Settings gear, and a new release when there is one.** A quiet
  "v26.43.4" sits by the gear; when a newer release is published, "Argentum 26.43.5 is out" shows
  there in the accent colour and opens its release page, and Settings > About says the same.
  GitHub is asked at start and every six hours; nothing is downloaded. Classic's library header
  did this until it was deleted with the Classic layout (#117). The comparison and timing are
  Shoebox's (`src-tauri/src/updates.rs`), in `src/argentum/updates.ts`.
- **The golden photos: ten public RAWs through the app's real render, in CI.** A change to how a
  photo looks now either fails or is logged with its reason. Ten CC0 RAWs from raw.pixls.us, each
  picked for something the decode or the render does with it (Canon Highlight Tone Priority,
  sRAW, Nikon Active D-Lighting, an X-Trans mosaic with built-in lens correction, Sony lossy, a
  phone DNG's gain maps, a drone DNG's opcodes, Pentax and Olympus modes;
  `src-tauri/tests/look/samples.tsv`), are decoded and rendered with the app's own calls in four
  states: as they open, Exposure -2, Highlights -100 with Whites +50, and the K-Portra 400 film
  look. First, with no GPU and exactly: each photo's exposure offset and where it came from, what
  the camera held back, the highlight ceilings, the photosites recovery and the blown-highlight
  step rewrote, the gain maps applied and the lens correction found. The renders are held to
  small text references (`src-tauri/tests/look/`) by robust statistics - colour difference over
  a 32-cell thumbnail, the mid-tones' exposure, clipping, the top three stops, the blown area's
  colour - never by single pixels; a one-level shift of the highlights and a change the size of
  #171's Whites both fail. Every blessing of a new reference is a row of
  `src-tauri/tests/look/LEDGER.tsv` with its reason, and is refused when a case moved that the
  row does not name, or when the pixels moved without `cache_version::PIPELINE`. The samples are
  downloaded by CI and never committed. It runs in the App job on a software GPU, advisory for
  now. `src-tauri/src/mods/look_check.rs`; the colour difference (`lab`, `delta_e2000`, from
  RAWmakase `half_check.rs` @ `183e09fd`) is now defined once, in the engine's `colour.rs`.
- **Sony photos get the lens correction Lightroom applies from the camera, on by default.** An
  ARW stores the lens's distortion, colour fringing (lateral chromatic aberration) and corner
  shading for the shot. Lightroom always applies the colour fringing from it, on every Sony body
  that stores these tables, and the distortion too on the fixed-lens compacts (RX100, RX10, RX0,
  HX95 and HX99, ZV-1; not the RX1 series), but never the shading. So the camera's switch in
  Crop > Lens Correction now starts on for a Sony photo with no edit yet and corrects those parts
  from the camera; the other parts come from the lensfun profile, or from the camera's own tables
  on Auto when lensfun has none. Before, Sony's correction started off and, switched on, replaced
  lensfun for all three parts. Sony's distortion is now drawn as a smooth curve through its stored
  points (a natural cubic spline) rather than straight lines between them, closer to Adobe's. An
  edited photo keeps its switch where it was. From RAWmakase `44b21d5` (MIT):
  `crates/rawmakase-model/src/lens/embedded.rs` (the Sony reader, `sony_applies_distortion` and
  `spline`), in `src-tauri/engine/src/rm_lens_builtin/sony.rs` and `fit.rs`.
- **Nikon Z photos get the camera's own lens correction.** A Nikon Z body stores its lens's
  distortion, colour fringing and corner shading for the shot in the NEF (NEFInfo, tag 0xC7D5).
  For a lens that needs the correction, Lightroom always applies it (Adobe DNG Converter writes it
  as opcodes), so the camera's switch in Crop > Lens Correction starts on for such a photo with no
  edit yet and corrects every part the camera stores. For a lens whose correction is optional,
  Adobe uses it only as the "Camera Settings" profile, so the switch starts off and, switched on,
  corrects all of it. Nothing is read when the camera's Auto Distortion Control was off. A photo
  edited before keeps its look until the switch is turned on. From RAWmakase `ae29938` (MIT):
  `crates/rawmakase-model/src/lens/embedded.rs` (the Nikon reader and its tests), in
  `src-tauri/engine/src/rm_lens_builtin/nikon.rs`; the photo's size, which places the radius, is
  read with rawler.
- **Nikon Coolpix P950, P1000 and P1100 photos get the camera's own lens correction, on by
  default.** These cameras store distortion and colour-fringing tables in the NRW (records 2 and 3
  of its NEFInfo), which Adobe DNG Converter writes as opcodes and Lightroom always applies. The
  camera's switch in Crop > Lens Correction starts on for such a photo with no edit yet and
  corrects those two parts from the camera; corner shading comes from the lensfun profile when it
  has one. The distortion is drawn as a smooth curve through the stored points and scaled to
  Adobe's framing. The A1000 stores another layout, which is not read. A photo edited before keeps
  its look until the switch is turned on. From RAWmakase `d37942f` (MIT):
  `crates/rawmakase-model/src/lens/embedded.rs` (`coolpix_tables` and its test), in
  `src-tauri/engine/src/rm_lens_builtin/nikon.rs`.
- **Olympus and OM System photos get the camera's own lens correction.** Every ORF carries the
  distortion model of the lens, and its colour fringing (lateral chromatic aberration) where the
  lens has some, in the maker note (ImageProcessing 0x150A and 0x150C). Lightroom applies it
  whatever its profile setting, so the switch in Crop > Lens Correction starts on for an ORF with
  no edit yet, and the camera's data corrects the distortion and fringing it stores; the
  vignetting, which the file does not store, stays with the lensfun profile. Against the warp
  Adobe DNG Converter 18.7 writes for an E-M10 Mark III photo, the correction is within 0.1 px
  (the test). From RAWmakase @ `af35e25` (MIT): the Olympus reader in
  `crates/rawmakase-model/src/lens/embedded.rs`, in `src-tauri/engine/src/rm_lens_builtin/olympus.rs`,
  with the model sampling shared by the makers' readers in `rm_lens_builtin/fit.rs`.
- **Panasonic (and Leica RWL) photos get the camera's own lens correction.** Every RW2 carries
  the camera's distortion correction (IFD0 0x0119) and, for lenses that have the data, its
  colour fringing (0x011B, applied as Adobe's smooth fit of it). Lightroom applies both whatever
  its profile setting, so the switch in Crop > Lens Correction starts on for an RW2 with no edit
  yet, and the camera's data corrects what it stores; the fringing is corrected even where the
  distortion correction is off, as Adobe does; vignetting stays with the lensfun profile.
  Against Adobe DNG Converter 18.7's warps of raw.pixls.us photos (GX9, GM5, G80, TZ202, GH7)
  the correction is within 0.1 px (the tests). From RAWmakase @ `af35e25` and `d04ef4f` (MIT):
  the Panasonic reader in `crates/rawmakase-model/src/lens/embedded.rs`, in
  `src-tauri/engine/src/rm_lens_builtin/panasonic.rs`.
- **Samsung photos get the camera's own lens correction.** The NX200 and later NX bodies, the NX
  mini, the Galaxy NX and the EX2F store the camera's distortion and colour fringing models in
  the SRW's maker note (0xA050 and 0xA051, offset by its EncryptionKey). Adobe writes them into
  its DNGs as a warp that always applies, so the switch in Crop > Lens Correction starts on for
  an SRW with no edit yet, and the camera's data corrects what it stores; vignetting stays with
  the lensfun profile. As Adobe does, the data is not used for the lenses and compacts Adobe has
  its own profiles for (NX 30mm F2, 18-55mm and 50-200mm; EX1, WB2000) nor on the first bodies
  (NX5, NX10, NX100, NX11): there the lensfun profile corrects everything, as before. Against
  Adobe DNG Converter 18.7's warps of NX200, EX2F and NX mini photos the correction is within
  0.1 px (the tests). From RAWmakase @ `0b7d217` (MIT): the Samsung reader in
  `crates/rawmakase-model/src/lens/embedded.rs`, in
  `src-tauri/engine/src/rm_lens_builtin/samsung.rs`.
- **Canon EOS R5 Mark II and R6 Mark III photos can use the camera's own lens correction.**
  Their CR3s carry the lens's vignetting, colour fringing and distortion tables in record 14 of
  the timed metadata, which Adobe turns into a "Camera Settings" lens profile that Lightroom
  applies only with profile corrections on, and for these two bodies alone. So the switch in
  Crop > Lens Correction is there and starts off; switched on, it corrects all three, the
  distortion as Adobe fits it. Other Canon bodies, including the R50 V, which stores the same
  record, get nothing from it, as in Lightroom. Against the profiles and warps Adobe DNG Converter
  18.7 writes for an R6 Mark III and an R5 Mark II photo, the correction is within 0.2 px and
  the light kept within 0.001 (the tests). From RAWmakase @ `37ea972` (MIT): the Canon reader in
  `crates/rawmakase-model/src/lens/embedded.rs`, in `src-tauri/engine/src/rm_lens_builtin/canon.rs`,
  the CR3's boxes read with rawler's.

### Changed

- **Faster slider moves with Glow, Halation, masks or a LUT, same pixels.** What a render leaves on
  the GPU is kept for the next one when it still holds: the Glow and Halation blurs while the
  photo, the region and sharpening are unchanged (sharpening rewrites the texture the blurs read,
  so its writes are part of the key), the mask bitmaps while their pixels are the same, and the
  LUT while it is the same one. Each tile reads back only its own part, not its overlap; the two
  full-size display textures are made by the first render that draws to the screen, so a
  processor that never does (an export, the JPEG preview path) no longer holds them; and a GPU
  device lost to the driver is replaced on the next render instead of failing every render after
  it. A slider tick at the default 1920 px preview with Glow, Halation, a mask and a LUT went from
  16.9 to 8.0 ms on the reference laptop; renders are byte-identical on five RAWs
  (`src-tauri/src/mods/render_check.rs`). From RapidRAW `src-tauri/src/gpu_processing.rs` @
  `7d6dd5c0`, `c756671d`, `707a78d6` and `cc480a4e`. Not taken: their tiled blur shader
  (`shaders/blur.wgsl` @ `cc8200a9`), which measured slower here (a 3200 px tick 59 to 76 ms).
- **The histogram and waveform keep up with a slider.** They are counted straight from the GPU's
  readback buffer, which is reused from a small pool, on one thread that drops a frame a newer one
  has overtaken; the waveform is counted in bands of rows on every core. Before, each frame was
  copied into an image on a thread of its own, and the editor asked for them at most 30 times a
  second while dragging; it now asks on every frame. The same histogram and waveform, checked on
  five RAWs. From RapidRAW `src-tauri/src/gpu_processing.rs`, `image_processing.rs` and `lib.rs`
  @ `cc8200a9` and `c756671d`, and `src/hooks/useImageProcessing.ts` @ `e1a86bc1` and
  `c756671d`. Not taken: their move of the analytics to a Channel with ImageBitmap waveforms
  (`707a78d6`), which changes the waveform panel as well.
- **A quarter less memory per open RAW.** The develop now hands the photo on as RGB instead of
  RGBA, whose fourth channel was always 1 (on a 24-megapixel photo, 288 MB instead of 384 MB), and
  moves its pixels rather than copying them; the lens warp and the artifact removal read it in
  place. The pixels are the same: every step that needs four channels already adds the fourth.
  From RapidRAW `346a49ea`: `src-tauri/src/raw_processing.rs` and `image_processing.rs`.
- **RapidRAW is no longer merged; its releases are harvested by hand.** Argentum was forked at
  RapidRAW 1.6.6 and takes later releases' changes one at a time, each credited with its source
  commit, as it does darktable's. The merge checks (`check:merge`: the line ratchet, the registry,
  the anchors and the release register, about 7,500 lines of scripts) are replaced by `npm run
  check:sources` (`scripts/check-sources.mjs`): it fails only when a call a feature depends on is
  gone (13 of them, kept from the anchors), and warns when RapidRAW or RAWmakase has a release to
  review. The required CI job keeps its name and no longer needs the full history.
- **Crop guides show on bright photos.** Every composition overlay (thirds, spiral, armature and
  the others, and the grid while rotating) is a white line on a thin dark edge, so it reads on a
  white sky as well as in shadow; before, it was white at 49% and vanished on high-key photos.
  No setting: a single colour disappears on some photo, white on a dark edge does not. The pair
  is the white-balance sample outline's, now defined once in
  `src/argentum/guideStroke.ts`; darktable (`src/gui/guides.c`) and
  RAWmakase v0.4.3's straighten ruler draw their guides the same way. Tethering's live view uses
  the same guides instead of its fainter copy.
- **DNG Standard knows 49 more cameras' exposure offset.** The camera table follows RAWmakase
  v0.4.3: `src-tauri/src/mods/dng_baseline.tsv` is regenerated by `node
  scripts/rawmakase-cameras.mjs v0.4.3` from RAWmakase's `data/cameras.toml` @ `290858a4`, where
  the rows came in with v0.4.1 (`696f8f0`). 279 bodies, up from 230: 21 Nikon (D60 to D810, D3000
  to D5500, D4, COOLPIX B700 and P1000), 15 Panasonic, 9 Sony (RX100, RX100 II, V and VII A, RX0
  and RX0 II, RX10 III, HX95, SLT-A33), Olympus TG-5 and TG-6, Pentax K-1 and Leica C-Lux. Their
  photos took their make's median until now and take their own value: from 1 EV darker (Pentax
  K-1, +0.5 to -0.5) to 0.3 EV brighter (Nikon D300 and D700, +0.2 to +0.5). A DNG still takes
  its own offset. Some existing rows gain other names of the same body (Panasonic
  G91, G95D, G97, G100D, G110, GX7 Mark III, TZ200D, ZS200D; Sony ILCE-6400A, ILCE-7RM4A); no
  existing value changes. Bodies still not listed move with their make's median: Panasonic from
  +0.125 to 0 EV, Leica from +0.125 to +0.1; makes not in the table from +0.2 to +0.15 (the
  table's median). Canon, Fujifilm, Hasselblad, Nikon, Olympus, OM Digital, Pentax and Sony
  medians are unchanged. An edit keeps the curve it was made with, so only photos not edited yet,
  and new edits, take the new values. The tests that pin the table's size and median follow, in
  the app and the engine, with the engine's contract fixtures.
- **B&W's chart and Color Grading's curves name RAWmakase v0.4.3** (`290858a4`), regenerated by
  `scripts/rawmakase-gray-chart.mjs` and `scripts/rawmakase-grade-curves.mjs`. Their sources,
  `crates/rawmakase-engine/src/develop/black_white_chart.bin` and `color_grade_curves.bin`, have
  not changed since v0.4.1, so only the tables' Source line moves; no value does.
- **The camera table, B&W's chart and Color Grading's curves name RAWmakase v0.4.5**
  (`ca6f2023`), regenerated by the same three scripts. Their sources (`data/cameras.toml`,
  `black_white_chart.bin`, `color_grade_curves.bin`) did not change in v0.4.4 or v0.4.5, so only each
  table's Source line moves; no value does.
- **A LUT's Strength in Looks goes to 200%,** as Lightroom's profile Amount does: past 100 the
  LUT's change is pushed further. The rendering is unchanged; a Look's Amount above 100 already
  took the LUT past 100, and the slider now shows and sets that range. 100 is still the LUT as
  made. `src/argentum/looks/LooksPanel.tsx`.
- **Up and Down move through the grid a row at a time.** They go to the photo above or below,
  the one nearest the same place across, in every thumbnail shape (justified rows of different
  lengths too) and from one folder's group to the next in the Subfolders view; the grid scrolls to
  keep it in view. On the top or bottom row they stay put. Before, Up and Down did what Left and
  Right do: the previous and next photo, wrapping round at the ends. Left and Right are unchanged,
  and nothing changes while a photo is open or while typing in a field. The grid hands its rows,
  as it laid them out, to the keys, so the column count is worked out in one place. From RapidRAW
  `src/components/panel/library/LibraryGrid.tsx` and `src/hooks/useKeyboardShortcuts.ts` @
  `ecf7730f`, in `src/argentum/modern/gridRows.ts`.
- **Highlights no longer jumps when it leaves zero, and Whites has more range,** from RapidRAW
  1.6.7. Highlights at -1 or +1 used to flatten or sharpen the fine texture of bright areas all
  at once, so the first step of the slider, and the soft edge of a mask carrying Highlights,
  showed a step; the texture now changes gradually with the slider (RapidRAW `faf039cf`). Whites
  at +100 or -100 moved the brightest tones by only 1 to 4 levels of 255; it now moves them
  about twice as far, and reaches further into the upper mid-tones (the Whites half of RapidRAW
  `9fc41e4a`: its pivot, push and ramp; that commit's Dehaze rewrite is not taken). Both are in
  `src-tauri/src/shaders/shader.wgsl`, and in the engine's `rr_basic_tone` in step. Edits that
  already use these sliders keep their values and render with the new code: on five test RAWs
  the move is below what can be seen (Highlights: CIEDE2000 mean at most 0.05, 99th percentile
  at most 0.8; Whites at ±40: mean at most 0.16, 99th percentile at most 0.9). Thumbnails are
  redrawn once.

### Fixed

- **Community preset previews no longer download cloud-only photos.** The previews were drawn on
  photos picked from the open folder, cloud-only ones (a OneDrive placeholder) included, which
  downloaded them just to make a thumbnail. Only photos on disk are used now, and the default
  image when the folder has none. From RapidRAW `9e518220`:
  `src/components/panel/CommunityPage.tsx`.
- **AI masks and Show Original follow the camera's lens correction.** On a photo whose camera's
  lens correction is on (Fujifilm and DNG by default), Subject, Sky, Foreground and Depth masks
  were computed on the photo without it, so they could sit a few pixels off the corrected photo
  toward its edges, and Show Original dropped it, so the frame moved between before and after.
  Both now take the camera's switch and tables with the rest of the photo's geometry
  (`builtinKeys` in `src/argentum/lensBuiltin.ts`), and the AI masks' cached embeddings are
  keyed on them too (`src-tauri/src/ai_commands.rs`). Masks already made keep their shape.
- **A RAW and its JPEG keep the XMP they share, and renamed photos take theirs.** `IMG.xmp` is
  the XMP of `IMG.CR2` and `IMG.jpg` alike. Deleting only the RAW trashed it and moving only the
  RAW took it away, so the JPEG lost its rating and labels for other programs; now a delete leaves
  it while one of them stays, and a move copies it. Renaming a photo left its XMP under the old
  name; now it goes with the new one, copied when a photo that kept the old name still uses it
  (`src-tauri/src/mods/file_ops.rs`).
- **Recent folders follow a renamed folder.** The Recent list in the folder column kept the old
  path of a renamed folder (and of the folders inside it) until it dropped off; now they keep their
  place under the new name (`src-tauri/src/mods/recent_folders.rs`).
- **A settings file or sidecar that does not read is no longer replaced with blanks.** One value
  of an unexpected type (a key whose type changed between versions, a hand edit, a file cut short)
  made the whole file read as defaults, and the next save wrote them over it: every setting gone,
  or a photo's whole edit at its next rating. Now the file is copied to `<name>.bak` before
  anything can write over it, the failure is logged, and every key that still reads is kept; only
  the ones that do not fall back. Covers `settings.json`, `.agdata` sidecars and
  `argentum-processing.json` (`src-tauri/src/mods/salvage.rs`).
- **Deleting, copying, moving and renaming photos touch only the files they should.** RapidRAW
  1.6.7's fixes (`src-tauri/src/file_management.rs` @ `fefb6a1b`, `4f64511a`, `f9899ca9`;
  `src/hooks/useFileOperations.ts` @ `3c0a0082`), with the rules in
  `src-tauri/src/mods/file_ops.rs` and `src/argentum/fileOps.ts`:
  - Delete with associated files, on photos from two folders, also trashed other photos with the
    same names in those folders (`IMG_2` in the first when it was picked in the second). Each
    folder now loses only its own.
  - Two photos with the same name from different folders, copied or moved into one folder, overwrote
    each other. The copy or move now stops before writing anything, as it already did when a file
    of that name was there. A RAW and its JPEG sharing one `.xmp` move and copy together instead of
    failing halfway.
  - `IMG.CR2.jpg`'s edits went with `IMG.CR2` when that photo was deleted, copied, moved or renamed.
  - Duplicating a photo in its own folder copied its `.xmp` onto itself (emptying it on macOS and
    Linux) and could write over a leftover sidecar. The copy gets its own `IMG_copy_1.xmp`, at the
    first number where none of its files is taken.
  - A tag or colour label with `&` or `<` made the `.xmp` invalid, and a `$1` in a tag was replaced
    by nothing. They are written escaped and read back as typed.
  - Renaming a photo with its virtual copy skipped a number in the sequence and could select the
    wrong photos afterwards. A photo another program held open kept its name while its edits took
    the new one; its edits now stay with it.
  - After a delete, the next photo shown could be a virtual copy of the deleted one, gone with it.
  - Renaming a folder while in another whose name starts the same (`trip` while in `trip2`) moved
    the view to a folder that does not exist; pinned and library folders inside the renamed one
    kept the old path. Renaming the photo shown in the grid opened the editor.
  - Where files cannot be locked (the Flatpak document portal), every photo was treated as locked:
    thumbnails decoded the whole RAW and white balance started from the wrong point.
- **Photos hidden by a filter nothing can clear show again.** A rating, flag or colour-label
  filter saved by the old Classic layout was restored at every start, and the window has no
  control for those filters, so it hid photos with no visible reason. Only the filters the view
  menu shows (Show and Types) are restored now, and the others are saved back as "all".
  `src/argentum/modern/shownFilters.ts`.
- **Canon's Auto Lighting Optimizer is read on the EOS R6 Mark III.** Its maker note holds a value
  above the 32-bit signed range beside the Lighting Optimizer setting, and rawler's `get_i32`
  panicked on it (`todo!()`): the reader caught the panic, logged a PANIC line and counted the
  optimizer as off. Only the value used is read now, with `get_i64`, in
  `mods/highlight_protection.rs`; a test covers a maker note with `u32::MAX` beside it.
- **Highlight Tone Priority is given back on the Canon EOS R6 Mark III, R50, R10 and R50 V.** The
  same maker-note value (4294967295 at index 13 of LightingOpt) made the highlight-preservation
  reader in `src-tauri/src/baseline_exposure.rs` panic, since it read every LightingOpt value with
  `get_i32`; the panic was caught and the camera counted as holding nothing back, so DNG Standard
  rendered those photos a stop dark and the Profile note did not name the mode. It now reads only
  the values it uses, with `get_i64`, for every maker (Canon, Fujifilm, Nikon, Olympus);
  `mods/highlight_protection.rs` reads through the same function instead of a copy of it. RapidRAW
  1.6.7 still reads with `get_i32`. Tests cover a maker note with 4294967295 at index 13 and the
  stop given back with Highlight Tone Priority on.
- **Community presets, opened from the Looks tab, gives the photo back.** Picking a look while the
  page is up returns to the photo with the look on it, as one History step; before, the page
  stayed, and the look was written to the photo's file behind the open editor, which never showed
  it. The page's back arrow returns to the photo it was opened over (to the grid when opened from
  there, as before).
- **A Community preset saved from that page shows in Looks, and stays.** It goes into My presets >
  Community, and the Looks tab now reads its list again. Before, the tab kept its old list: the
  new preset did not show, and the tab's next preset change (a new folder, a rename, a saved
  preset) wrote the old list back and deleted it. `src/argentum/looks/community.ts`.
- **Holding an arrow key in the grid ends on the photo it stopped on.** A photo opened earlier in
  the session is checked with the app's backend before it is selected; when a later key press
  finished first, that earlier answer selected its photo again. The latest choice wins now. From
  RapidRAW `src/hooks/useAppNavigation.ts` @ `ecf7730f`.
- **Copy settings (Ctrl+C) in the grid copies the active photo,** the one whose settings the Edit
  tab shows. Before, it copied the photo last clicked or arrowed to, even after that photo was
  Ctrl-clicked out of the selection. From RapidRAW `src/hooks/useEditorActions.ts` @ `d14e19da`.
- **Automatic sharpening measures each photo itself.** Capture sharpening's automatic contrast
  threshold was remembered by the photo's size and where its pixels sat in memory. The next photo
  of the same size could be given that same memory, and was then sharpened with the previous
  photo's threshold: in the editor, in a 16-bit TIFF export and before an enlargement, with the
  Detail panel showing the previous photo's Auto value. On one R6 Mark III photo that meant 0.12
  instead of 0.34, and 9.6% of its pixels moved by more than CIEDE2000 2. The threshold is now
  remembered by a sample of the photo's own pixels as well, the key the sharpened picture already
  used, now defined once (`picture_key` in `src-tauri/src/mods/sharpen.rs`), with a test.
  Thumbnails and 8-bit exports were not affected: their key already named the photo.
- **A photo corrected with its camera's lens tables keeps the tables it was saved with.** Opening
  it read the file again and, when a newer reader read the tables differently, replaced them in
  the edit: the photo moved on screen while an export of the saved edit did not. An edit whose
  switch is on now keeps its tables; one that is off takes the file's, so turning it on uses them.
  `filled` in `src/argentum/lensBuiltin.ts`, with its tests. Tests also pin what today's readers
  return for a Fujifilm, a DJI DNG and a Sony file, and today's warp and its inverse with the
  camera's tables, with lensfun's and with both, so a later change that moves any of them fails.

## 26.43.3 — 2026-10-23

### Added

- **Looks: LUTs suggested for each photo.** At the top of the Looks tab, "Suggested for this photo"
  shows the three LUTs most likely to be put on the open photo, each with why ("You picked it for 4
  similar lamp-lit photos"). It learns from every LUT put on a photo in the editor: the pick is kept
  with the photo's light, lamp-lit or daylight, and eight numbers about its colours. Lamp light is
  told from the camera's As Shot white balance, how bright the scene was (its exposure) and whether
  the photo stays warm after that white balance: no one of them alone tells lamps from daylight on
  leaves or a bright downlight, and together they sorted 210 5D Mark II RAWs (35 under lamps) with
  no mistake. The colours: how warm, how bright, how colourful, and how much green, sky, pink, warm
  tones and near-grey (OkLab hues). A photo's suggestions are the LUTs its eight nearest picks in
  the same light chose, most votes first. No model and nothing downloaded; suggestions
  start after three photos. One pick per photo, the last LUT put on; taking it off forgets it, and
  a photo's own pick never counts for it, so the list stays put while LUTs are tried. Nothing is
  read from photos edited before: it learns from picks made from now on. The picks are one small
  file beside Argentum's settings (`look-picks.json`); the group's ⋯ menu stops or resumes the
  learning, forgets every pick, and says how often the pick was one of the suggestions. The LUT
  folders below keep their A to Z order. `mods/look_picks.rs`, `src/argentum/looks/suggestions.ts`.
- **Each photo keeps its History.** Open another photo and come back, or restart Argentum, and a
  photo's History is as it was left, at the step it was at: undo and redo carry on, and steps undone
  before leaving can still be redone. It is kept in the photo's sidecar beside the edit, as
  `agHistory`, the way darktable keeps its history stack and `history_end` in its XMP
  (`src/common/exif.cc` @ `f973fb0f`); RAWmakase keeps one in its catalog
  (`crates/rawmakase-catalog/src/catalog/develop_history.rs` @ `bf5346d`). Each step keeps its
  name and only what it changed, so a 50-step edit adds about 11 kB, half of it a mask added along
  the way (the edit itself is about 10 kB). A History is used only with the edit it was saved
  beside: after a paste, a reset or a change made elsewhere the photo starts a fresh one. A photo
  opened and left unedited still gets no sidecar, and Copy settings, presets and sync carry the
  edit, never its History. `mods/history.rs`, `src/argentum/history/`.
- **Looks: move or delete several at once.** In the Looks tab, Ctrl-click adds one of your own
  LUTs or presets to a selection and Shift-click takes the run from the last one clicked, as in
  the photo grid; a plain click still puts a look on the photo. A right-click on the selection
  offers "Move 4 LUTs to" a folder and "Delete 4 LUTs" (after a confirmation); Esc clears it.
  LUTs and presets are never selected together, since they live in different folders. Looks that
  come with the app cannot be selected.
- **Linear RAW rendering, the base film-simulation LUTs are made for.** Profile > Rendering gets
  "Linear (for film LUTs)": DNG Standard's per-camera exposure offset without Adobe's tone curve,
  so the photo keeps the camera's linear contrast. A film-simulation LUT carries its film's own
  tone curve and is made to be applied to exactly that (abpy's FujifilmCameraProfiles ask for a
  linear camera profile, Stuart Sowerby's Fuji HaldCLUTs for a neutral RAW with no curve); on DNG
  Standard the two curves stack, and skies and skin blow out to white. Linear brings DNG Standard's
  sharpening. A preset can pick it, so one preset can hold the rendering and the LUT together.
  `mods/dng_standard.rs` (`LINEAR_MODE`, `linear_points`), mode 4 in `mods/raw_tone.rs`, drawn by
  DNG Standard's path in `modules.wgsl`.
- **A preset that brings a LUT fades it in with its Amount.** The LUT's strength used to start from
  the photo's own (full), so the Amount slider did nothing to a preset's LUT below 100%.

### Changed

- **Looks folders are listed A to Z**, in every section and in the Move to menus.

### Fixed

- **Ctrl + Whites or Blacks shows what a look hides.** Holding Ctrl while dragging Whites or
  Blacks shows only what is blown or crushed, and it judged the final picture alone. A faded look
  never prints black or white (one fitted to a faded film stock prints black as 17% grey and
  nothing above 98%), so with one on the view stayed empty at every setting. It now also lights a
  channel where the photo is blown or crushed on its way into the look. For a LUT imported into
  Looks, that is the picture it is handed after the Curves; for a film look that comes with the
  app, its input in ProPhoto where it is capped at white, taken before the camera's exposure
  offset, which the look keeps. The final picture is still judged as well, so a curve after a
  film look that crushes black still shows. Without a look, with one at 0%, or with a film look
  put on before looks were fed their declared input, the view is as before, and the Clipping
  button is unchanged. On a RAW under a faded imported look, the view went from nothing lit to
  7.7% (Blacks, at Exposure -2) and 7.8% (Whites), the areas that are black or white before the
  look. Lightroom's Alt view shows nothing under a faded profile, and darktable, RawTherapee and
  RAWmakase judge only the final picture; this goes further on purpose, because the point being
  set is the photo's, not the look's. `ag_point_view` and `ag_look_entry` in `modules.wgsl`.
- **Object selects what is inside a box again.** A box dragged on the photo with no click before it
  failed with *Invalid dimension #3*; a click worked. SAM 2.1's decoder is told "no points" with an
  empty points tensor, and ort 2.0.0-rc.10, the app's version, refuses to build a zero-sized tensor
  from data. The port of RAWmakase's selection code (`crates/rawmakase-inference/src/runtime.rs`
  @ `7c3c81a`) already allocated the empty tensor for "no box"; now the points and their labels
  get the same, in `rm_selection/src/runtime.rs`.
- **Blown highlights are found where a Canon file states its white too high.** rawler takes a
  Canon file's white level from its SpecularWhiteLevel. On some 5D Mark II frames that is above the
  point the sensor stopped (16383 and 16235, where every clipped photosite reads 16033), so no
  photosite reached the clipping threshold: highlight recovery and `highlights::settle_blown`
  never ran, and a blown sun or a white wall kept the magenta white balance gives clipped data.
  The renderings hid it by capping at white; at -2 EV it showed. A hard clip leaves its mark in
  the file, every clipped photosite on one value (278,198 on 16033 and 136,085 on 16032 on one
  frame, against at most 43 on any value below), and where the file proves a white below the
  threshold, that white now decides what is clipped (`highlights::proven_white`). Only that
  judgement moves: the white level that scales the picture is untouched, so nothing outside a
  clipped area changes. Of 4,513 Canon RAWs measured (5D Mark II CR2 and sRAW, R6 Mark III CR3),
  two change; on those, every changed pixel lies within 8 px of a clipped photosite, and six
  other RAWs render bit for bit as before in every rendering, with and without a film look. The
  idea is RawTherapee's (`rtengine/hilite_recon.cc` @ `1a3fce8c`, which judges clipping against
  the maxima an image reached), held to a spike so a photo with nothing clipped never moves. It
  costs 1 to 4 ms per decode.

- **Film looks get the colours they are made for.** The film looks that come with the app are
  spektrafilm LUTs, made for V-Log over V-Gamut primaries: the input their headers name, and what
  spektrafilm's LUT creator means by it (`spektrafilm_lut_creator/color_spaces.py` @ `3bb2c2d2`,
  the 0.3.4 the LUTs were made with). RapidRAW hands them the V-Log curve over the working RGB,
  linear sRGB, so every colour reached the film as a stronger one: 1.4 to 1.6 times the chroma
  (OkLab) for skin, sky and foliage, skin turned 11° toward red and blues 15° toward cyan. A film
  look put on from now on gets the picture converted to V-Gamut first (`ag_film_lut_input` in
  `modules.wgsl`, `mods/film_lut.rs`). An edit that put one on before keeps its look: a LUT is
  given the declared input only when its edit carries `agLutDeclaredInput`, which the Looks tab
  now writes whenever it puts a LUT on or previews one, and Copy settings and presets carry with
  the LUT (`src/argentum/looks/filmLookInput.ts`). RapidRAW's own code (main @ `211ef559`) still
  feeds sRGB.

- **Film looks take a RAW at the camera's exposure offset.** DNG Standard and Linear brighten each
  RAW by its camera's exposure offset (+0.2 EV at the table's median), but the offset rides in the
  rendering's curve, which a film look replaces whole, so every RAW reached the film darker than it
  shows without one, and switching the rendering did nothing to a film look. spektrafilm takes
  linear 0.18 as middle grey for a V-Log input (its commit `3bb2c2d2`, "fix: vlog midgray
  exposure"), which is where the offset puts a RAW's. A film look put on from now on takes a RAW in
  DNG Standard or Linear at the offset its rendering carries, read back from the edit's own curve
  (`dng_standard::offset_of`), so a later change to the camera table cannot move it; the
  rendering's tone curve still stays out, since the film's own curve is the rendering. An
  enlargement carries its RAW's offset as `agLutExposureEv`. Edits from before keep their look, as
  above.

- **Film looks print blown highlights white, as the rendering shows them.** On some 5D Mark II
  frames a sun or a white shirt came out pink under a film look and white without one. Canon's
  SpecularWhiteLevel sits above the point where red saturates there (16383 and 16235 against
  16034), so `highlights::settle_blown` never sees the area as blown and it keeps the magenta white
  balance gives it; DNG Standard hides that by capping each channel at the sensor's white in
  ProPhoto before its curve. A film look now starts from the same cap (`ag_prophoto_to_white` in
  `modules.wgsl`, shared with DNG Standard). Film looks put on from now on; edits from before keep
  their look.

- **Looks: hovering from one look to the next no longer flashes the photo between them.** Leaving
  a look put the photo back at once, and the next look showed only after its delay and render, so
  every move along the list blinked to the original. The look on screen now stays until the next
  one replaces it, and the photo comes back when the pointer leaves the list or a look is clicked.

- **One History step per slider drag, recorded on release.** History recorded a step 500 ms after
  the last change even with the mouse still down, so a drag that paused now and then left a step
  at every pause (eight "LUT Intensity" steps for one drag). While a slider, curve point, colour
  wheel or the crop's pan is held, the step now waits, and letting go records it at once; Undo
  takes the whole drag off. A click, a typed value or a reset keeps the 500 ms.
  `src/argentum/historyOnRelease.ts` replaces the store's `pushHistory` at import; no RapidRAW
  file changes.

## 26.43.2 — 2026-10-21

### Added

- **AI Models: Download and Clear.** Settings > AI and models gets a Download button, with its size,
  on every model that is not (or only partly) on this computer, a progress bar and Stop while it
  downloads, and a Clear button on the "other files" line that first lists what it would delete
  and how much. A download fetches the same files from the same addresses as the feature that uses
  them and keeps each only once its SHA-256 matches, so the feature finds it there and fetches
  nothing. Clear deletes only what no listed model claims (unfinished downloads, temporary files, a
  retired model, an old copy of a renamed one) and only what it showed; it never follows a link and
  never runs during a download. Adapted from Shoebox `src-tauri/src/models.rs` @ `3c82753`
  (`download`, `fetch`, the `.part` file kept only when its checksum matches) and its
  `src/components/ModelsTab.tsx` (the row's button and progress line); one downloader,
  `mods/model_download.rs`, now serves this page and the selection masks' first use. The tagging
  model's tokenizer, which RapidRAW's code never checks, is pinned to the file Hugging Face serves
  today (SHA-256 `b556ac8c`).

### Changed

- **A photo's first sharpen is about four times faster on Vulkan.** Capture sharpening's
  iteration check read each block's stop flag with an atomic load in every pixel of every
  iteration. On Intel's Vulkan driver that made the pass ten times slower than the three blurs
  around it, and it was most of a first sharpen. The pass that starts each iteration (`tick` in
  `shaders/sharpen.wgsl`) now copies the flags to plain memory once, and every pixel reads the
  copy. A flag set during an iteration never skipped anything in that iteration, so blocks stop
  where they did: renders match the old ones bit for bit on Vulkan, DirectX 12 and OpenGL, on a
  textured photo and on hard edges where the check stops blocks. On an Intel Arc 140V, a first
  render with sharpening went from 787 ms to 182 ms at 3328x2219 and from 2.7 s to 0.6 s at
  6960x4640 on Vulkan, what Processing Backend = Auto picks. DirectX 12 and OpenGL are unchanged.

### Fixed

- **DirectX 12 renders again.** In 26.43.1 the main shader failed to build on DirectX 12, on a
  graphics card and on WARP alike, so photos did not render with DirectX 12 chosen in Settings:
  FXC, the HLSL compiler DirectX 12 uses on every Windows PC, stopped with *unable to unroll
  loop*. Lightroom's colour grading (`rm_grade` in `shaders/modules.wgsl`, from RAWmakase
  `crates/rawmakase-engine/src/develop/gpu/develop.wgsl` @ `5a2414b4`) wrote each channel of its
  result through a loop index, a write FXC cannot address; it unrolled that loop and then could
  not unroll the per-mask loop around it. Each channel is now its own call, with RAWmakase's
  arithmetic in the same order: on Vulkan a graded photo, with the photo's own block and two
  masks' blocks, renders bit-identical to before. Vulkan and OpenGL were not affected.
  `shader_check` now fails any shader that writes a vector or matrix variable through an index
  known only when it runs.
- **AI Models counted the selection models as "other files".** The Subject, Object, Sky and
  Background masks' models (SAM 2.1 and DETR, 258 MB in `rawmakase-selection/`) now have their own
  row, Selection masks. The rows for RapidRAW's Subject selection and Sky detection say what uses
  them now: Quick Erase and Inpainting's Subject for the first; for the second, Foreground and
  Depth, which load it with their own models. Both are still in use, and Clear treats them so.

## 26.43.1 — 2026-10-21

### Added

- **B&W.** A Color | B&W switch at the top of Edit > Basic, as Lightroom's Treatment (V switches
  too). In B&W the photo turns grey after Saturation and before Color Grading, so grading tints
  the grey, and Edit > Color's Color Mixer gives way to the B&W Mix: eight sliders for how light
  each colour turns. The Color Mixer, Hue, Saturation and Vibrance are kept in the edit and left
  out while B&W is on. The grey is RAWmakase's measured mix: Camera Raw 18.7's own renders of a
  colour chart at a zero mix and with each band at four positions, kept as text in
  `src-tauri/engine/src/rm_black_white_chart.tsv`, generated from RAWmakase v0.4.1 by
  `scripts/rawmakase-gray-chart.mjs` (check:merge warns when a newer release is out). Through the
  shader, each colour comes out within 0.3/255 of the chart's grey. Looks ships RAWmakase's six B&W
  presets (Green Filter, High Contrast, Neutral, Red Filter, Sepia, Soft) in a B&W group, and Copy
  settings carries B&W in the Camera Profile group. From RAWmakase @ `a8c5d6d7` (v0.4.0, MIT):
  `crates/rawmakase-engine/src/develop/black_white.rs` (`gray_grid`, `gray`, the chart test) and
  its `black_white_chart.bin`, `crates/rawmakase-engine/src/develop/gpu/develop.wgsl` (`mixer`,
  `adjust`), `crates/rawmakase-interop/src/xmp/apply.rs` (`ConvertToGrayscale`, `GrayMixer`) and
  `assets/presets/BandW`. Unlike RAWmakase, which grades before its grey step and so renders Sepia
  untinted, Color Grading tints the grey, with Lightroom's measured grading for the Looks (see
  "Color Grading renders as Lightroom's" under Changed).
- **B&W Auto mix.** The first time a photo whose B&W Mix is all zero turns B&W (the switch or V),
  its sliders start at the photo's Auto mix, as Lightroom's "Apply auto mix when first converting
  to black and white" does, in the same History step; an **Auto** button beside the B&W Mix's
  Reset sets it again and is greyed while the mix is already Auto's. A mix set by hand or by a
  look is kept. The mix is RAWmakase's measured copy of Camera Raw 18.7's Auto: a fixed linear
  function of the direction in which the photo's colours spread most, in linear ProPhoto with the
  edit's white balance and camera profile, so a cooler white balance brightens Blue. From
  RAWmakase @ `5a2414b4` (v0.4.1, MIT): `crates/rawmakase-engine/src/develop/black_white.rs`
  (`ColorSpread`, `principal_axis`, `AutoMix`'s fit and its test), in
  `src-tauri/engine/src/rm_black_white.rs`; the open photo is measured in `mods/black_white.rs`.
- **DNGs get the lens correction they carry.** A DNG records the corrections Lightroom applies
  as opcodes: FixVignetteRadial (corner shading) and WarpRectilinear (distortion, and colour
  fringing when it has a plane per colour). Leica, DJI's drones, phones and Lightroom's own DNGs
  write them. The same switch in Crop > Lens Correction applies them, on by default as Lightroom
  does. FixVignetteRadial is read from OpcodeList2 and, when that has none, from OpcodeList3,
  where DJI writes it. Against each file's own camera preview, the edges of three raw.pixls.us
  files (Leica Q, DJI Mini 2, DJI Phantom 4 Pro) correlate at 0.61 / 0.58 / 0.73 corrected,
  against 0.34 / 0.41 / 0.29 uncorrected. A GainMap in OpcodeList3 (DJI's colour shading: red
  +16% at the corners) is still not applied. The opcode lists are read by one new module,
  `dng_opcodes.rs`, which the phone gain maps now share. From RAWmakase @ `a8c5d6d7` (v0.4.0,
  MIT): `vignette` and `warp` in `crates/rawmakase-model/src/dng.rs`.
- **Sony photos can use the camera's own lens correction too.** An ARW stores the lens's
  distortion, colour fringing and corner shading for the shot in its raw SubIFD (0x7032,
  0x7035, 0x7037). The same switch in Crop > Lens Correction applies it; it starts off, as
  Lightroom is not known to apply Sony's tables by default. Sony's tables carry the camera's own
  framing (a ZV-1's distortion is 1.077 at the centre), so the correction zooms only as far as the
  photo's edge needs, not to the whole frame's corners: against the camera's own JPEG in three
  raw.pixls.us files (ZV-1, RX100 VII, A6400) the edges correlate at 0.83 / 0.82 / 0.68 this way,
  0.15 / 0.60 / 0.54 with the whole-frame zoom, and 0.29 / 0.71 / 0.24 uncorrected. From RAWmakase
  @ `a8c5d6d7` (v0.4.0, MIT): the Sony reader in `crates/rawmakase-model/src/lens/embedded.rs`,
  `fill_scale_within` in `crates/rawmakase-model/src/optics/mod.rs`, and which fill each source
  takes in `crates/rawmakase-engine/src/develop/image_space.rs` (RAWmakase #533).
- **Fujifilm photos get the camera's own lens correction.** Every RAF carries the lens's
  distortion, colour fringing (lateral chromatic aberration) and corner shading for the focal
  length and aperture of the shot, and Lightroom applies them by default; Argentum read none of
  it. A new switch at the top of Crop > Lens Correction, "Camera's built-in correction", applies
  it in the lens warp, in place of the lensfun profile while it is on, with the Distortion,
  Chromatic Aberration and Vignetting switches and amounts acting on it. It starts on for a
  Fujifilm photo with no edit yet; an edit saved earlier keeps its look until the switch is
  turned on. The vignetting gain is raised to the power 0.85, which RAWmakase measured as
  matching Lightroom's corners. Distortion that pushes the corners outward zooms in just enough
  to keep them inside the sensor (5% on an X-S10 zoom sample). One module in the engine
  (`rm_lens_builtin.rs`), `mods/lens_builtin.rs` and `argentum/lensBuiltin.ts`. From RAWmakase
  @ `a8c5d6d7` (v0.4.0, MIT): `crates/rawmakase-model/src/optics/mod.rs` (the correction model
  and its fill scale), `crates/rawmakase-model/src/lens/embedded.rs` (the Fujifilm reader) and
  `crates/rawmakase-engine/src/develop/image_space.rs` (the position map and its inverse).
- **Relight and Fog, from RapidRAW 1.6.6.** Edit > Effects has two new parts after Lens blur.
  Relight places Lamp, Spot or Sun lights on the photo, dragged and aimed on the photo, lit
  along each surface's direction, with cast shadows. Fog thickens with distance and lies low
  on the ground. Relight's surface-direction model (MoGe-2 ViT-S, 141 MB) is fetched only
  after asking; Fog uses the depth model Lens blur already uses. `relight.rs`, `fog.rs` and
  `effect_maps.rs` are RapidRAW's as of `52138689`; the panel and handles are ported into
  Argentum's Effects panel and canvas.
- **Auto straighten.** Crop > Rotation has an Auto button beside Level, also Shift+S in the
  photo view and the right-click menus, for one photo or a selection. It levels the photo from
  its straight lines and refits the crop, as one undo step. RapidRAW's `auto_straighten.rs`
  (`52138689`), with the `lsdetect` crate.
- **Movable centre for Vignette and Centre.** Touch one of their sliders and a pin appears on
  the photo; drag it to move the effect's centre, double-click to put it back.
- **Print resolution in Export > Size**, for JPEG, PNG and TIFF, with the print size it gives.
  Argentum's TIFF writer stores it (`mods/export_precision.rs`).
- **Exports carry the rating, colour label and keywords** as XMP in JPEG, PNG and WebP when
  Keep metadata is on, with complete EXIF and the capture time zone for RAW sources (RapidRAW
  `44f77264`, `f090c3f9`, `0baaae42`).
- **Highlight-protecting camera modes are given back in DNG Standard.** Photos shot with
  Fujifilm DR200/DR400, Canon Highlight Tone Priority, Nikon Active D-Lighting or HLG, Olympus
  gradation or Pentax D-Range were recorded darker on purpose; DNG Standard now adds those stops
  back on top of its per-camera offset, and a note under Rendering says which mode and how
  much. Canon's Auto Lighting Optimizer is not counted, as Adobe does not count it. The reading
  is RapidRAW's (`baseline_exposure.rs` @ `bc7791a4`); `mods/highlight_protection.rs`.
- **{original_filename_number}** in file names: the camera's frame number (DSC08408 gives
  08408). A name pattern that could repeat now warns instead of silently adding a number.

- **Subject, Sky and Background masks, from RAWmakase.** One click: Subject finds the photo's
  people and animals, Background is everything else, and Sky finds the sky and stops where it
  ends, leaving white-washed and blurred backgrounds alone. They take the old Sky's place in
  the add-mask menus; Foreground stays, and masks made before keep drawing as they did.
- **Object selects by clicking, on the same model.** Click what you want; click again to add a
  part, Alt-click to leave one out, or drag a box round it. Green and red dots show the clicks,
  and Start over clears them. It answers from the same analysis as Subject and Sky, about a
  second and a half a click on a 24 MP photo. The old Object (SAM 1, one box) leaves the menu;
  masks made with it keep working. The code is RAWmakase's selection crate, taken whole
  (`crates/rawmakase-inference` @ `7c3c81a`, MIT, in `src-tauri/rm_selection`), running SAM 2.1
  Hiera small (Meta AI) and DETR ResNet-50 panoptic (Facebook AI Research), both Apache-2.0, on
  the app's own ONNX Runtime. The models (271 MB) are fetched only after asking and saying the
  size, from pinned commits, each checked against its SHA-256; files already in the model
  folder's `rawmakase-selection` are used as they are. They are let go after five idle minutes,
  like the other mask models. `mods/selection.rs`, `mods/selection_models.rs`,
  `argentum/selection/`.
- **The Modern window**, now the only arrangement: the whole app in one window built from
  today's panels, in Lightroom Classic's neutral greys (Grey, Deep or Light, in Settings >
  General > Theme). One bar per edge:
  - The top bar is also the title bar: folder back and forward, the path (click it or press
    Alt+D to type or paste one), the grid's sort, size and View options or the photo's undo,
    Before, Clipping, RGB and zoom, the panel toggles, a Settings gear that never hides, and
    the window controls.
  - The left column holds the Navigator while a photo is open, the folders (Favourites,
    Recent, and This computer with every disk and its free space), each with the number of
    photos directly in it, and the history, with a line above it that drags. The Navigator
    can float over the photo instead, staying wherever it is dragged. The folder tree works
    from the keyboard: Up and Down move and open, Right opens a folder, Left closes it or goes
    up, Enter opens a disk.
  - The centre shows the folder's grid or the open photo; opening a photo changes nothing
    else. The filmstrip runs under it in both, with the status line in its header.
  - One right panel holds the histogram, an Info line and six tabs over today's tools:
    Edit, Crop, Looks, Masks, Retouch and Export. The Info line shows the photo's ISO,
    aperture, shutter and focal length; clicking it, or I, shows the photo's whole metadata
    at the panel's full height, and any tab goes back. In the grid, Edit shows the selected photo's
    settings read-only; Enter opens it. The Crop tab's panes (Aspect Ratio, Rotation,
    Orientation, Transform, Lens Correction) fold by their headings and stay folded; the
    Transform and Lens Correction cards inside them no longer fold a second time.
  - There is no start screen: the window opens on the folder last open. Settings opens in
    the centre with its own sections, including AI and models, My Gear and About; Esc closes
    it and Ctrl+, opens it.
  - Settings > General > Panels sets the text size (Small, Normal or Large) and the row
    spacing. The panels are always compact; the Layout choice and the Compact panels switch
    are gone.

  `src/argentum/modern/`, `mods/drives.rs`, `mods/recent_folders.rs`,
  `mods/modern_start.rs`.
  - The disk list is adapted from Shoebox `src-tauri/src/volumes.rs` @ `c34c8bc` (`mounted`,
    `query`, `quiet_errors`). Network drives are left out; on macOS and Linux it lists
    `/Volumes`, or `/` and the usual mount folders, without free space for now.
  - A folder's number is the photos directly in it, read from its own listing
    (`mods/folder_counts.rs`), never by walking the folders below as the library's count
    does, so no disk is scanned and no file kept in the cloud is downloaded. Classic's
    photo-count setting does not apply.
  - The folder tree's keys are adapted from Shoebox `src/components/Sidebar.tsx` @
    `bccfd70` (`nav`, `onFocus`, `onKey`); moving onto a folder with the arrows also opens
    it, as Explorer's tree does.
- **Snapshots**, in the left column above History: + (or Ctrl+N) keeps the open photo as it
  is now under a name you type; a click puts it back as a History step, so Undo takes it off
  again; a double-click renames it; a right-click renames, updates or deletes it. Newest
  first, with when each was made. They are kept in the photo's sidecar beside the edit
  (`agSnapshots`), so undoing never removes one. In the grid the selected photo's show
  read-only. The line above it drags to make the list taller or shorter, as History's does,
  and the height is remembered. The behaviour is RAWmakase's (`src/app/snapshots.rs` @
  `7c3c81a`), which keeps them in its catalog. `argentum/snapshots/`, `mods/snapshots.rs`.
- **The Looks tab: presets, LUTs and film looks in one place.** Search, Import for every
  format (.rrpreset, .xmp, .lrtemplate, .cube, .3dl, .png, .jpg, .tiff), and chips for
  All, Favourites, Presets and LUTs. The groups are Presets · RAWmakase (20 that come with
  Argentum, in Color, Creative, Curve, Grain and Vignetting), My presets with their
  folders, and LUTs, whose first folder is Film · spektrafilm, the six film LUTs by Andrea
  Volpato (CC BY-SA 4.0) that RapidRAW ships; the names say where each comes from. Pointing at a look shows it on the photo; a
  click puts it on and a click on the one on takes it off; the star keeps it in
  Favourites. On this photo lists what is on, with a LUT's Strength and a preset's
  Amount (0 to 200%). Amount now starts from the photo as it was and moves only what
  the preset changes: dragging it to 0 used to put every default back, crop and masks
  included. The LUT block left Effects, whose eye, reset, copy and paste no longer touch
  the LUT. Community presets are in the tab's ⋯ menu, with New preset folder. Save makes a
  preset of the photo's settings, or a LUT file of them through the Export tab set to CUBE.
  A preset of yours has its whole menu on a right-click: Configure, Update with the current
  settings, Duplicate, Move to a folder, Export and Delete; a folder Rename, Export and
  Delete. A LUT folder renames and deletes the same way, a LUT moves to another folder, and
  New LUT folder is in the ⋯ menu. Renaming Imported moves its LUTs into a folder with the
  new name, and the next import starts Imported again. What comes with the app (Film and
  the preset groups) says so on a right-click, and a preset or a whole group copies into My
  presets, where it can be renamed and changed. LUTs are listed by name with numbers in
  order (Portrait2 before Portrait10). In the grid, a click puts a look on every selected photo, and the note that says
  so has an Undo. `argentum/looks/`,
  `mods/looks.rs`, `resources/presets/rawmakase` (MIT, `assets/presets` @ `7c3c81a`).
- **DNG Standard, a RAW rendering in the style of Lightroom's default** (RAW >
  Rendering). The default picture of a DNG renderer: the camera's exposure offset
  and Adobe's default tone curve, applied in linear ProPhoto RGB to each pixel's
  largest and smallest channel with the middle one kept between them, so a hue
  holds as the curve brightens it. RapidRAW's own RAW rendering - the sRGB curve, a
  1.1 gamma lift and a gentle S - is about a stop darker in the mid-tones and flat
  next to Camera Raw, and the decoder is not why. `mods/dng_standard.rs`.
  - The exposure offset is a DNG's own BaselineExposure, else the body's row in a
    table of 230 bodies across 10 makes from RAWmakase `data/cameras.toml` @
    `7c3c81ab` (MIT, `mods/dng_baseline.tsv`). A body not listed takes its make's
    median, then the table's. Below a Sony body's lowest native ISO a stop comes
    off, as in Camera Raw. Not read yet: Canon Highlight Tone Priority and
    Fujifilm DR modes; and the values were measured against LibRaw's white level,
    not rawler's (updated to RAWmakase 0.4.0's, see Changed).
  - The tone curve is the DNG SDK's ACR3 default curve as RawTherapee ships it,
    `rtengine/dcp.cc` @ `ca9234b1` (Adobe DNG SDK licence, `docs/licenses/`).
    RGBTone is ported from RawTherapee `rtengine/curves.h` @ `46b92d8e`
    (`rt_rgb_tone`).
  - The photo's curve travels as its 16-point RAW tone curve, within 0.45/255 of
    the exact one; on the GPU the whole render is within 0.77/255 of a CPU
    reference.
  - Enlargements carry it in the luma curve, per channel, so saturated colours
    land a little stronger there.
- **A tone stage in the shader** (`ag_stage_tone`): one call after RapidRAW's
  tone-mapper chain replaces the two RAW tone blocks that were inside their
  `main()`, so their chain is upstream's again, line for line. shader.wgsl hooks:
  2 to 3.

### Changed

- **Color Grading renders as Lightroom's, for new edits and Looks.** Today's Color Grading
  (RapidRAW's) adds a fixed tint, cut to a tenth in the shadows, so it showed only in the darkest
  tones: Lightroom's split toning at Saturation 25 left a mid-grey untinted. A new grading, the
  photo's or a mask's, and every Look now render with RAWmakase's measured copy of Lightroom's:
  Camera Raw 18.7's own renders of a colour chart under about 740 grading settings, fitted as a
  curve per channel of linear ProPhoto RGB, kept as text in
  `src-tauri/engine/src/rm_color_grade_curves.tsv` and generated from RAWmakase v0.4.1 by
  `scripts/rawmakase-grade-curves.mjs` (check:merge warns when a newer release is out). It runs
  where Lightroom grades, after the tone curve, the Curves panel and a LUT, with the same wheels and
  sliders in the same units. A grading saved before this keeps its look: the panel marks a Color
  Grading block (`agLightroom: 1` inside `colorGrading`) the first time one that grades nothing is
  changed, the Looks are marked as they are read, and an unmarked block that grades something
  renders with RapidRAW's grading as before. On an 18% grey, Sepia's warmth (red minus blue) goes
  from 0.0002 to 0.057. Through the shader, each test colour is within 0.001/255 of the engine's
  grading, and the engine's copy gives RAWmakase's own gains bit for bit on 4,000 random gradings.
  Looks it changes: Color > Cool, Matte and Warm, Creative > Faded Gold and B&W > Sepia;
  Creative > Concrete Haze has no grading. From RAWmakase @ `5a2414b4` (v0.4.1, MIT;
  these files are unchanged since v0.4.0): `crates/rawmakase-engine/src/develop/color_grade_curves.rs`
  and its `color_grade_curves.bin`, a test from `color_grade.rs`, `bracket` from `parametric.rs`,
  and `grade` from `gpu/develop.wgsl`.

- **The editor renders 20-45x faster on Vulkan and DirectX 12, so Processing Backend = Auto is
  fast again.** The main shader passed the tone curves (the RGB curves and the RAW tone curve of
  DNG Standard and Base Curve) and the eight HSL bands to its functions as arrays. wgpu copies
  such an array to the stack for every pixel, and on Intel's Vulkan and DirectX 12 drivers that
  copy was most of the render: on an Intel Arc 140T a 3328x2219 slider move took about 690 ms on
  Vulkan (what Auto picks) and 160 ms on OpenGL; it now takes 16 ms on Vulkan, 17 on DirectX 12
  and 24 on OpenGL, and 64 ms instead of 3.1 s at 6960x4640. The curves are now read point by point
  from the adjustments buffer, from RapidRAW `src-tauri/src/shaders/shader.wgsl` @ `cc8200a9`
  (after 1.6.6), with its unrolled noise-reduction taps from the same commit; the HSL bands travel
  as vectors (ours). A straight-line curve is now recognised once per render instead of on every
  pixel, and the curve passes share one call site, which DirectX 12's software renderer (WARP)
  needs to compile the shader. Renders match the old ones: bit for bit on OpenGL and DirectX 12
  for an untouched edit, and otherwise within one level in 8 bits, on a few hundred of 7.4
  million pixels with curves and HSL in use. A test now refuses any shader function that takes an array.
- **A photo you open and leave unedited no longer gets a sidecar file**, and one reset back to
  its starting values loses it, unless it holds Snapshots, a rating, a label or tags (RapidRAW
  `8f41c5ec`).
- **The crop starts locked to the photo's own shape** as a value of its own, so an untouched
  photo matches the defaults (RapidRAW `2fb1ce0d`, `a39f3302`).
- **Batch Auto adjust runs on RapidRAW's new batch code** and still turns on automatic lens
  correction.
- **Copying a section never carries a photo's depth or surface maps** (Lens blur, Relight, Fog):
  another photo works out its own.
- **Faster RAW opening**: post-processing and pixel conversions run in parallel (RapidRAW
  `61169527`).
- **Shortcuts follow the keyboard layout**, and newly dropped masks land on their target row
  (RapidRAW `bb98416d`, `5ccc9dab`).
- **Denoise Image blends its tiles seamlessly** (RapidRAW `f3dd79ae`; their live AI denoise is
  not taken).
- Lensfun database, Italian and Russian translations updated from RapidRAW 1.6.6.

- **Nikon High Efficiency and High Efficiency★ RAWs open.** These NEFs (Z 8, Z 9, Z f, Z 6III and
  other recent bodies) hold a JPEG XS codestream, which rawler refused. The rawler fork now
  decodes it with RAWmakase's decoder (`crates/rawmakase-raw/src/codec/nikon_he.rs` @ `a8c5d6d7`,
  v0.4.0, MIT), added to the fork as `decompressors/nikon_he.rs` with only its error type
  adapted; rawler is pinned to the fork commit `df7f3aec` (branch `feat/nikon-high-efficiency`,
  on `b83a9e07`). Checked on raw.pixls.us's Z 9 samples of both kinds: 8280×5520, black 1008,
  white 15892, the camera JPEG's picture.
- **Phone DNGs get their lens-shading correction.** Phones record the darkening and colour cast
  toward the corners as GainMap opcodes in the DNG and leave them to the renderer; Lightroom
  applies them, rawler did not. Argentum now applies OpcodeList2's gain maps to the decoded
  samples, around their black and clipped at white, before anything reads them. On a Pixel 6
  Pro DNG all four maps apply and the corner's four mosaic colours, from 0.39-0.48 of the
  centre's and uneven, come out within 0.06 of each other. One module in the engine
  (`dng_gain_map.rs`), called from the engine's decode and the app's (`mods/decode.rs`). From
  RAWmakase `crates/rawmakase-raw/src/container/dng/opcodes.rs` @ `a8c5d6d7` (v0.4.0, MIT):
  the list's layout, the GainMap's parameters and its bilinear gain; the other opcodes in that
  file wait for a file that needs them.
- **DNG Standard follows a Canon photo's levels, as Camera Raw does by ISO.** Adobe takes a
  Canon's white level by ISO speed and moves its exposure offset with it; RAWmakase 0.4.0
  records each body's sample levels and shifts the offset by the difference. Argentum now
  does the same with the levels the photo is actually decoded with, which also makes the
  Canon offsets hold with rawler's white level. An EOS R6 Mark III photo at ISO 640 moves
  from +0.25 to +0.26 EV. 58 Canon bodies carry levels (`mods/dng_baseline.tsv`, a fifth
  column); other makes are unchanged. Canon sRAW / mRAW keep the full-size row: Adobe's own
  sRAW offsets make up for Adobe's sRAW scale, and Argentum's sRAW measures within 0.03 EV of
  its full RAW (95 EOS 5D Mark II photos, each against its camera JPEG). The levels are read from the
  file's headers without decoding its pixels, only for a body whose row has them. The engine's
  copy (`tools/ag_dng_standard.rs`) takes them from the decoded image and gives the same
  number. From RAWmakase `white_shift` and `data/cameras.toml` @ `a8c5d6d7` (v0.4.0, MIT).
- **Colours on a Canon EOS 1000D and a Pentax K-S2 are corrected, and two Nikon white levels.**
  The rawler fork carried a dropped digit in the 1000D's colour matrix (`-0.0114` for Adobe's
  `-0.1140`) and a matrix on the wrong scale for the K-S2 (first row `5.29, -1.66, -0.75`). The Nikon
  Z 9 and Z fc had the older bodies' white levels (3880 / 15520) where Adobe's are 3972 / 15892.
  Values from RAWmakase `data/raw-matrices.toml` and `data/raw-cameras.toml` @ `a8c5d6d7`
  (v0.4.0, MIT), which carry Adobe DNG Converter 18.7's output. rawler is pinned to the fork
  commit `b83a9e07` (`fix/rawler-data-matrices-nikon-white`, one commit on the C50 data commit
  `16b9b010`, four data files).
- **DNG Standard's exposure offsets now follow RAWmakase 0.4.0.** 97 of the 230 bodies change:
  Canon 45, Nikon 27, Olympus 12, Fujifilm 9, OM Digital 2, Hasselblad 1 and the Panasonic
  GH5S. RAWmakase stopped adding a correction for LibRaw's white level when it began
  reading Adobe's levels, so its values are Adobe's own BaselineExposure. The table is now
  theirs row for row. The shifts are mostly -0.05 to -0.1 EV for Nikon, Olympus and OM,
  larger for Canon (median about -0.25 EV) and -1.1 EV for the GH5S. `mods/dng_baseline.tsv`,
  from RAWmakase `data/cameras.toml` @ `a8c5d6d7` (v0.4.0, MIT). Known limit: Adobe moves a
  Canon's offset with ISO speed and RAWmakase now follows that per photo; this table keeps
  one value per body. Not yet checked on rendered photos.
- **Copy settings, Paste and presets carry the camera profile, the RAW rendering and
  Argentum's sharpening.** They were left behind before. The Copy & Paste Settings dialog
  lists the first two as Camera Profile & RAW Rendering, and the sharpening with
  Sharpness; both are on for everyone. A profile reaching a photo from another camera
  is left out there, since a profile made for one body renders another wrong. The RAW
  rendering travels without the curve fitted to the photo it came from: each photo
  fits its own when opened, and a curve left from another rendering is no longer used.
  Auto white balance is carried too, and measured again on each photo it lands on: Auto
  measures the photo it is pressed on, so its numbers alone would give the rest that
  photo's light. Each photo pasted onto is decoded and measured in the background, a note
  counting them, and gets its own Auto; the open photo measures its own as soon as it holds
  one from elsewhere, which also covers a preset kept with Auto and any photo a paste
  missed. An Auto set before this version is taken as its photo's own; press Auto again on
  the photo to copy from. `mods/copy_keys.rs`, `mods/raw_tone.rs`,
  `mods/profile_correction.rs`, `mods/auto_wb_photo.rs`, `argentum/autoWhiteBalance.ts`.
- **The Edit panel follows the order a photo is corrected in.** A new Profile section
  comes first: the camera profile, the RAW rendering, the tone mapper (Basic or AgX)
  and highlight recovery, which were a RAW card inside Color and a switch inside
  Basic. Basic then starts with the white balance row (the preset menu, an Auto
  button and the picker) with Temperature and Tint, then Tone (Exposure to
  Brightness), then Presence (Clarity, Dehaze, Structure, Centre, Vibrance,
  Saturation). Color keeps Hue, the colour mixer, colour grading and calibration;
  Details keeps sharpening and noise reduction, with a Denoise… button under it, and
  gains Enhance with Restore & Enlarge…, which the Modern window had no way to open.
  The manual fringe sliders (Red/Cyan, Blue/Yellow) moved to Crop > Lens Correction
  as Manual fringe, where the lens reset puts them back and Details' eye no longer
  turns them off. Showing temperature in kelvin is a switch in Settings > General, no
  longer a K button on the white balance row. The panel's header gains ⋯: Copy
  settings, Paste settings, the Copy & Paste Settings dialog, Auto-sync and Customize
  Panels. Details' reset, copy and paste now take Argentum's sharpening too. Masks show
  the same arrangement. Each section's eye, reset, copy and paste follow what it
  shows: Basic's eye now turns off white balance and Presence too, so an edit saved
  with Color or Details turned off shows those sliders' effect again. Reset all also
  puts the profile, the RAW rendering and Auto white balance back. On a RAW the tone
  mapper is greyed out unless Rendering is Default, since every other rendering sets
  the tones itself.
  `argentum/editSections.ts`, `argentum/ProfileSection.tsx`, `argentum/DetailTools.tsx`,
  `components/adjustments/WhiteBalance.tsx` (their white balance code from
  `Color.tsx` @ `79c2a46b`, moved unchanged).
- **Effects > Vignette is now called Post-Crop Vignette**, in every language and
  in the edit history. Its rendering is unchanged: it was already drawn on the
  cropped photo, centred on the crop. The new name sets it apart from lens
  vignetting correction under Crop & Transform, which works on the whole frame.
- **A RAW starts in DNG Standard, with Camera Raw's default sharpening.** A RAW
  whose edit names no rendering - never edited, reset, or given settings pasted
  onto it unedited - renders in DNG Standard, and DNG Standard brings Sharpen 25 at
  radius 1 until an amount is set. On 200% crops of an R6 Mark III frame that
  matched RAWmakase 0.3.3's render of Camera Raw's defaults (Amount 40, Radius
  1.0), and added less grain than it at ISO 12800 and 32000. The editor,
  thumbnails, exports and enlargements read an edit the same way
  (`raw_tone::mode_of`, `sharpen::from_json`); thumbnails are rebuilt once
  (pipeline 7).
  - Edits that chose RapidRAW's Default keep it, and every edit saved since
    2026-09-22 names its rendering. Edits saved before then name none and now open
    in DNG Standard; Default under RAW > Rendering gives back the earlier look.

Registered as `dng-standard` and `raw-starting-look`, with 29 and 38 decisions
against the 1.6.5 review.

### Internal

- **Merged RapidRAW 1.6.6** (`79c2a46b..52138689`), the first release reviewed per release: one
  verdict per feature in `scripts/upstream-decisions.mjs`. Their files are taken as written; the
  render path and today's interface keep ours, with what was wanted copied in. Their staged
  preview pipeline replaces ours; capture sharpening keeps its full-resolution reference in
  `mods/input_stage.rs`. Argentum's starting values live in `src/argentum/defaultAdjustments.json`,
  over their `defaultAdjustments.json`.
- **The ratchet has one way up, by name** (`RAISES` in `scripts/upstream-ratchet.mjs`): the
  line in their `exif_processing.rs` that keeps a sidecar holding Snapshots.

- **The engine library, first step.** `src-tauri/engine/`, crate
  `argentum-engine`: a registry of tools, each one file in `src/tools/` and
  one line in `registry.rs`, and a pipeline that keeps every tool's result
  keyed by its input and its settings, so changing one tool re-runs it and
  the tools after it only. Its own workspace: it builds and tests from its
  folder without building the app, and the app does not use it yet. Three
  tools, copied from the app, which keeps its originals:
  - `dt_highlights`: highlight recovery and blown-highlight settling on the
    sensor data, from `mods/highlights.rs` @ `2bcb953d` - Argentum's code,
    after darktable's opposed reconstruction
    (`src/iop/hlreconstruct/opposed.c`). Bit-identical to the original.
  - `rt_capture_sharpen`: RawTherapee's capture sharpening,
    `rtengine/capturesharpening.cc` @ `c6d04960e14fed89e531cbbdf680021d131b4685`
    with the contrast mask of `rtengine/rt_algo.cc`
    @ `1c2b3f33772eaf491b7bd4d66323ac36d13aa344`, from `mods/sharpen.rs`,
    `mods/sharpen_gpu.rs` and `shaders/sharpen.wgsl` @ `2bcb953d`, on a GPU
    device of the engine's own. Automatic radius and contrast bit-identical
    to the app's; the passes within one half-float step of the app's output,
    the engine keeping f32 where the app stores half floats.
  - `ag_exposure_wb`: exposure and white balance multipliers. Ours.
  - The parity tests compile the app's own files unchanged, in a test-only
    crate (`engine/reference/`), and compare on the same input.
  - The contract the new editor interface talks to it through:
    `src/contract.rs` holds every type the interface sees (tool descriptors
    read off each tool's own settings, the edit document, edit patches,
    views, render tickets and events), and `src/shell/contract.generated.ts`
    is generated from it with ts-rs, with fixtures beside it; a test fails
    when they are stale. The engine's calls - `tools`, `open`, `apply`,
    `view` - return at once and render on a thread of their own,
    latest-wins. A slider tick at preview size is held to a measured budget
    of 25 ms by a test.
  - Then tidied against the code hygiene rules: `apply` returns the edit as
    the engine took it, errors are typed (`ErrorKind`), a patch is merged by
    one pure `Registry::merge` against the registry the render thread uses,
    `Source` and the cache have files of their own, capture sharpening is a
    folder (`radius`, `contrast`, `gpu`) with one `MAX_RADIUS_PX` and no
    second clamp, origins and the fit are each defined once, and the
    TypeScript generator builds only for the tests.
  - Then the frame's place in its view, the transport, and memory. The frame
    event says where the frame sits in the view (`placement`, in device
    pixels), so a fitted photo is not stretched to the viewport, and fixtures
    pin it. The event name, the frame block's header and the shared-memory
    markers are defined once in `contract.rs` and generated to TypeScript.
    A fitted view develops at half size - each 2 x 2 block of a Bayer mosaic
    one pixel, as LibRaw's half-size decode (RAWmakase's previews) and
    darktable's preview pipe do, with rawler's own superpixel demosaic - so a
    screen-sized result no longer takes a sensor-sized picture; highlight
    recovery still runs on the whole mosaic first. The cache counts each
    picture once for as long as any step holds it, shares the photo's
    decoded mosaic instead of copying it, and makes room for a result, and
    for the develop's working memory, before making it; capture sharpening
    keeps a band of the picture on the GPU instead of all of it; `close`
    frees a photo's data and results; the budget is set by the app, 1.5 GB
    until it does. Measured on a 32 MP CR3, held by tests: fitted, 0.57 GB at
    the peak (was 1.25 GB); at 100% with a slider dragged, 1.75 GB (was
    2.66 GB). On a 61 MP photo, 0.82 GB (was 1.83 GB) and 2.19 GB (was
    3.73 GB).
- **The engine's basic tools: white balance, DNG Standard, tone and
  presence.** Enough for the new editor to edit a photo. Each is copied from
  the app @ `c786c146`, whose RapidRAW files are RapidRAW 1.6.5 @ `79c2a46b`,
  and each is held to the app's own code by a parity test on the same input.
  In the app's order: exposure, white balance, tone, presence, DNG Standard.
  All five run on the GPU in one pass, as the app's do.
  - `rr_white_balance`: temperature in kelvin and tint, starting at the
    camera's as-shot light. RapidRAW 1.6.5's Kelvin engine: `white_balance.rs`,
    `read_as_shot_white_balance` in `raw_processing.rs` and
    `apply_white_balance` in `shaders/shader.wgsl`. The as-shot light and the
    cone gains are identical to the app's on every RAW tested.
  - `ag_dng_standard`: Argentum's default RAW look, from `mods/dng_standard.rs`
    and `rt_rgb_tone` / `ag_dng_standard` in `shaders/modules.wgsl`: the
    body's exposure offset (`mods/dng_baseline.tsv`, from RAWmakase
    `data/cameras.toml` @ `7c3c81ab`, read in place) and the DNG SDK's ACR3
    curve (RawTherapee `rtengine/dcp.cc` @ `ca9234b1`, Adobe DNG SDK
    licence) applied with RGBTone (RawTherapee `rtengine/curves.h`
    @ `46b92d8e`). The engine's pass reads the exact curve; the app's shader
    draws a 16-point spline of it. Not read yet: a DNG's own
    BaselineExposure and the stop below a body's lowest native ISO.
  - `rr_basic_tone`: contrast, highlights, shadows, whites and blacks.
    RapidRAW's `apply_tonal_adjustments` and `apply_highlights_adjustment`
    in `shaders/shader.wgsl`, with the log-space guided filter that gives
    them each pixel's detail: the app's `shaders/guided.wgsl`, used in place,
    run as `build_guided_coeffs` in `gpu_processing.rs` runs it (RapidRAW
    `66fa1600`), on the pass's input, before exposure and white balance, as
    the app measures it.
  - `rr_presence`: vibrance and saturation, RapidRAW's `apply_creative_color`.
  - `ag_exposure_wb` is now `ag_exposure`, exposure in stops; its red, green
    and blue multipliers are gone, white balance being `rr_white_balance`.
  - **The pixel pass.** A per-pixel tool declares its WGSL function
    (`Tool::PIXEL`) and packs its settings (`pixel_params`); each run of
    them is one GPU dispatch whose `main` the engine writes from the
    registry, calling them in registry order, so a new one is still one file
    and one registry line (`tests/pixel_tool.rs`). The input goes up once as
    half floats and stays, with its guided filter, as `gpu_processing.rs`
    keeps its input texture; a slider tick writes the parameters, dispatches,
    and reads back the view's frame, cut, zoomed and encoded in the same
    pass. The structure is the app's uber-shader; the calls are the
    registry's rather than a hand-written list. The engine's CPU frame cut
    and encode are gone.
  - The engine's GPU device takes memory in blocks of 8 to 64 MB (wgpu's
    `MemoryUsage` hint) rather than 128 to 256 MB. On an integrated GPU the
    blocks are the process's memory, and the pixel pass's textures and
    readback had each opened one: measured on a 32 MP CR3, the peak while a
    photo is fitted is 0.66 GB with it and 0.74 GB without, against a limit
    of 0.73 GB in `tests/memory.rs`. Closing a photo also lets go of the
    pixel pass's input on the GPU.
  - The pixel pass sends its input to the GPU a 64 MB band at a time, each
    band sent and waited for before the next. Written without a send
    between them, wgpu kept every band's staging copy until the render's
    dispatch: a second copy of the picture, 0.45 GB at 61 MP. The process's
    peak in `tests/memory.rs` for the synthetic 61 MP photo is 2.47 GB with
    it and 2.74 GB without, against a limit of 2.51 GB.
  - `tests/memory.rs` counts what the engine holds instead of reading the
    process's memory: every byte its Rust code allocates (a counting
    allocator in the test) and the GPU memory wgpu holds for its device
    (`Engine::gpu_bytes`, wgpu's allocator report, staging copies
    included). The limit is the design's arithmetic: the cache's budget,
    the mosaic (2 bytes a pixel), the pixel pass's input on the GPU (8) and
    256 MB of bands. Counted, it holds on any machine, so CI checks it on
    every pull request on a software GPU (Mesa's lavapipe). Measured: 2.12
    GB for the synthetic 61 MP photo (limit 2.31) and 1.49 GB for a 32 MP
    CR3 (limit 2.05); the whole process's peak, driver included, is printed
    beside it and no longer checked.
  - A tool can start a photo at the photo's own settings
    (`Tool::defaults_for`, after darktable's `reload_defaults`), and `null`
    in a patch puts a setting back to them.
  - The parity tests run the engine's pass and the app's shader functions as
    they are on the same GPU (`tests/common/app_shader.rs`); tone end to end,
    the app's guided filter included. Each tool has golden renders on local
    RAWs (`tests/golden.rs`). The engine's reference build compiles the
    app's `mods/raw_tone.rs`, `dng_standard.rs`, `profiles.rs` and `dcp.rs`
    as they are, in place of a stand-in for `raw_tone`.
- **Dev and test builds wait less.** Measured on Windows x64 after a one-line
  change in `mods/sharpen.rs`: `cargo build` 26-28 s → 20 s, `cargo test --lib
  sharpen::` 29 s → 26 s; a cold build into a new target directory 739 s →
  633 s. Shipped builds are unchanged.
  - The app library is built as an rlib only. Upstream's staticlib (iOS) and
    cdylib (Android) were written by every desktop build, the staticlib alone
    640 MB, and Argentum builds no mobile app. A mobile build needs them back
    in `Cargo.toml`.
  - Windows x64 dev and test builds link with rust-lld, which ships with Rust
    (`.cargo/config.toml`): the app relinks in 5.6 s instead of 7-10 s.
    Shipped Windows builds keep MSVC's linker.
  - Dependencies carry no debug info in dev builds: the app's PDB is 86 MB
    instead of 194 MB, and a full rebuild of the dependencies took 368 s
    instead of 528 s. A backtrace through a dependency keeps its function
    names but not file and line.
  - `build.rs` does not hash the ONNX Runtime library again once it has been
    checked, and a new git worktree copies it from the main checkout instead
    of downloading it.
  - `npm start` no longer runs the mergeability check, about 45 s before
    every dev window. It is still the required check in CI, and
    `npm run check:merge` runs it by hand.
  - The first build after this change rebuilds every crate once: cargo and
    sccache both key on the linker and the debug settings.
- **The new editor interface, first step.** `src/shell/`, opt-in with
  `?shell=new`; without it the app opens as before. Every tool panel is built
  from the engine's tool descriptors, a widget per setting kind, so a new
  engine tool gets its panel with no interface change (a test proves it).
  Edits are patches with their inverses for undo; renders are latest-wins.
  It reaches the engine only through `src/shell/engine/client.ts`, and until
  the engine is wired into the app that is a fake of the contract that
  paints a made-up landscape. The layout is Lightroom Classic-style. Tests
  with Vitest: `npm run test:shell`.
- **RapidRAW is reviewed once per release, and `check:merge` takes a second.**
  The checks follow Argentum's move to an architecture of its own
  (`docs/ARCHITECTURE.md`).
  - `npm run review:upstream` prints the review of their newest release since
    the last one reviewed: their shader diff first, their render-path changes
    to read, their changes to files our registry entries depend on, and one
    line per feature (from their pull requests) to give a verdict - take, copy,
    skip or decide - with the register entry to paste. Every commit of the
    release must be in a feature, a render-path change is never "take", and the
    list of their files still used when previewing, exporting or masking
    (`stillLive`) may not grow. The per-commit decisions recorded up to 1.6.5
    stay as history.
  - The render path - `gpu_processing.rs`, `lib.rs`, `image_processing.rs` - and
    today's interface - `App.tsx`, the editor and its panels, the adjustment
    sections and the views - are ours to change in place: no line budget, no
    anchor count. Their upstream changes there are read at the release review
    and copied by hand, never merged. A pull request touching any file from
    RapidRAW owes a registry entry, and no per-commit decisions.
  - A ratchet replaces the line budgets: our lines in each other file of
    theirs are recorded in `scripts/upstream-ratchet.json` and may only go
    down.
  - One git process per question instead of about 390: 45-76 s to about 1 s.
- **DNG Standard's camera table is generated.** `scripts/rawmakase-cameras.mjs
  <release>` writes `mods/dng_baseline.tsv` from RAWmakase `data/cameras.toml`
  at one release, named on the table's `# Source:` line; a value of ours that
  differs from RAWmakase's is one entry in the script's `EXCEPTIONS`, with its
  reason and what removes it (none today). A test proves the table is exactly
  what the script makes from the commit it names (v0.4.0 @ `a8c5d6d7`: all 230
  rows unchanged), and `npm run check:merge` warns when RAWmakase has a newer
  release.

## 26.41.12 — 2026-10-11

### Added

- **Restore: undo lens softness at the photo's own size.** For a lens that
  is soft wide open - a 100-400 L at 400 mm on an R6 Mark III - rather
  than missed focus. The model is OmniLens (Jiang et al., Zhejiang
  University): SwinIR pretrained on a library of simulated lens designs, so
  it corrects a lens it has never seen. Code `basicsr/archs/swinir_arch.py`
  @ `89dcbc7ff7e79edc6aea2b58f83750d575c2f4bf` of
  [zju-jiangqi/OmniLens](https://github.com/zju-jiangqi/OmniLens), weights
  `SwinIR_AODLib_EAOD.pth` @ `fb0ded25e63fc2c18f8f59e5519e3a659ea796a7`, both
  Apache-2.0. Converted to ONNX at a fixed 256 px tile and published in
  [akhater/argentum-models](https://github.com/akhater/argentum-models/releases/tag/omnilens-v1)
  (54 MB, SHA-256 `c28ec547…`), downloaded on first use; identical to the
  PyTorch original on random tiles. `mods/restore.rs`.
  - It runs through a **detail mask** (the shape of RawTherapee's contrast
    mask): trained on clean renders, it turns grain in a soft background to
    grit. Tight by default; a Mask slider loosens it, and an
    eye shows it, white where Restore applies, live as the slider moves -
    the mask comes from the photo, so it shows before Enhance. With Restore
    on its own, a new Mask re-blends the kept model output without running
    it again.
  - **Capture sharpening still applies to the restored file.** It is saved
    as a TIFF but is the RAW's light before any sharpening, so it carries
    `agRestore.captureRadius` - the radius measured on the RAW's mosaic,
    which the TIFF no longer has - and `sharpen::from_json` and the
    Sharpening card treat it as a RAW for Capture. Live and adjustable.
  - Chosen by side-by-side on real RAWs: over enlarging models shrunk back
    to size (their detail is under a pixel at 1x - no visible difference), GRL and
    Restormer defocus models (smears, or no change), and HAT (lab tests by a
    hair, 14 min on the GPU for a 700 mm crop). 2.9 s/MP on an Arc 140T with
    DirectML, about 1.5 min for 32 MP, measured through this code.

### Changed

- **Super Resolution is now Restore & Enlarge**: one ✨ window, Restore and
  Enlarge (Off, 2x, 4x) each optional, one file named for what was done -
  `_Restored`, `_Upscaled_x2`, `_Restored_Upscaled_x4` (was `_Upscaled`).
  Ticking Restore sets Enlarge to Off.
- **An enlarged RAW is capture-sharpened first, at the camera's size.** An
  enlargement is an ordinary image, which the editor never
  capture-sharpens, and it started from the RAW before Capture, so enlarged
  RAWs had none. The order was measured, not assumed: Capture after the
  enlargement doubled and outlined whiskers; Capture before Restore was
  softer on all six test photos. So Restore, then Capture, then Enlarge;
  output Sharpen stays live on the enlarged file. The editor's own engine on
  a texture of its own, 0.05 s/MP (`mods/capture_bake.rs`). Enlarge keeps
  Real-ESRGAN: a photo-trained RealPLKSR model was better on fur and
  invented texture in soft areas on 4 of 7 photos.

- **A mask's Sharpen has its own Radius, Mask and Threshold**, under More,
  and an eye that shows where it lands: inside the mask, where its Mask lets
  it. It used the main card's Sharpen radius and mask, which were hidden
  until the photo's own Sharpen Amount was raised, so a mask could not be
  sharpened differently from the photo. Each mask runs the same unsharp mask
  passes with its own settings, one after another, only in the tiles its
  pixels reach (`mods/sharpen_gpu.rs`, `LocalSharpening.tsx`). A new mask
  starts from darktable's Sharpen defaults; an existing one keeps its amount.
- The main Sharpening switch is the whole photo's: it no longer turns a
  mask's own Sharpen off.

## 26.41.11 — 2026-10-10

### Added

- **Sharpening, replacing RapidRAW's.** Theirs is a single unsharp mask with
  nothing to show or decide where it works. One card at
  the top of Details takes the place of their Sharpening section (one tag in
  `Details.tsx`; `src/argentum/sharpening.css` hides what follows it), with a
  switch for the whole thing, to compare before and after. Two stages:
  - *Capture sharpening*, RAW only: RawTherapee
    `rtengine/capturesharpening.cc` @ `c6d04960e14fed89e531cbbdf680021d131b4685`.
    Richardson-Lucy deconvolution with a gaussian PSF, a corner boost and the
    iteration check. **Auto radius** is RawTherapee's `calcRadiusBayer` /
    `calcRadiusXtrans`, read from the RAW's own photosites at decode - on the
    picture area only: the masked sensor border first gave 0.33 on every
    photo.
  - *Sharpen*: darktable `src/iop/sharpen.c` @ `39df8424e67b99c870fc346ea8f5f241a4620575`
    and `data/kernels/sharpen.cl` @ `d94025f78bea50d3499e5032aa6ea6576160b842`.
    An unsharp mask on L with a threshold, off until its Amount is raised; on
    a JPEG it is the only stage.
  - *Where it sharpens*: RawTherapee's contrast mask, `rtengine/rt_algo.cc` @
    `1c2b3f33772eaf491b7bd4d66323ac36d13aa344` (`buildBlendMask`,
    `calcContrastThreshold`), with its automatic threshold measured on the
    photo's flattest tile. Sharpen can use capture's mask or its own.
  - **An eye on each stage shows its mask**, white where it sharpens - the
    question "what is this actually sharpening". It closes when its stage or
    sharpening is switched off.
  - **A mask's own Sharpen**, -100 to 100, on the same engine
    (`src/argentum/LocalSharpening.tsx`), negative to soften.

  Radii are in full-resolution pixels, so 100% shows what the export gets;
  capture is skipped below a 0.25 px sigma, which is fit-to-screen on most
  photos. It runs on the GPU before their shader, through one new anchor in
  `gpu_processing.rs` (`mods/input_stage.rs`, `mods/sharpen_gpu.rs`,
  `shaders/sharpen.wgsl`; settings in `mods/sharpen.rs`), in 1024 px tiles.
  Exports are sharpened at full resolution; thumbnails and the LUT export
  are not.

  **What it costs**, measured on an Intel Arc 140T (`where_the_time_goes`):
  0.6-0.9 s on a 32 MP photo at 100% when a sharpening setting changes, and
  nothing otherwise - the result is kept per photo. Panning sharpens only the
  strip that comes into view, and the mask eye, their thumbnails and the
  smaller preview they draw while something moves no longer make it start
  again. It holds about 0.3 GB of graphics memory for a 32 MP photo, more
  while zoomed in or showing a mask; on a laptop without its own graphics
  memory that is RAM.

  It works on every backend RapidRAW offers - Vulkan, DirectX 12, its
  software adapter and OpenGL - and the GPU tests run on each. OpenGL needed
  two things: a texture array of at least two layers, and the work submitted
  in pieces, because wgpu panics in any thread that waits a second for the
  GL context, and the first version took the preview worker down with it. A
  failure in this stage now skips sharpening for that frame and says why in
  the log, rather than stopping the preview until a restart.

### Changed

- **RapidRAW's Base Pre-Sharpening goes to 0, once.** It sharpened every RAW
  as it loaded, at 0.35, and capture sharpening would stack on top of it. Set
  on the first start of this version (`retire_presharpening_once`);
  turn it back up and it stays.
- A photo edited with their old sharpening keeps it, and the card says so,
  with a button to remove it.
### Fixed

- **Lens auto-detection reads the lens from every kind of file**, not only CR2.
  An EF 100-400mm f/4.5-5.6L IS USM on an EOS R body said *Lens profile not
  found*, and the lens never reached My Lenses. The 26.37.6 fix read Canon's
  MakerNote through `kamadak-exif`, was tested on a folder of CR2s, and never
  ran on a CR3: kamadak cannot open ISO-BMFF. A CR3's lens came only from
  rawler's table of lens ids, which knows this lens under another id than the
  `183:0` the camera reports - *No lens definition found in database* - and
  dropped the name the camera had written in plain text beside it.
  - `mods/lens_name.rs` reads the standard EXIF `LensModel` wherever the
    format keeps its EXIF: a container kamadak opens (TIFF-based RAW, DNG,
    TIFF, JPEG, HEIF), a TIFF under a private magic number (ORF, RW2), or a
    TIFF block inside anything else (CR3, RAF). Canon's MakerNote stays as the
    last resort, now with offsets taken from the EXIF block, so it works in a
    JPEG too. It only ever fills a blank `LensModel`.
  - Their `exif_processing.rs` keeps one call into ours, moved from inside
    `extract_metadata` - which only RAWs kamadak opens reached - to around
    `read_exif_data_from_bytes` in `read_exif_data`, the point every format
    passes on a fresh read, before the result is cached.
  - EXIF cached before this fix is keyed on the photo, not the app, so it kept
    its empty lens - and their `resolve_lens_params_in_adjustments` detects the
    lens again from that cache on every save and deletes it from the edit when
    none is there (*Mount fallback ... giving up* in the log). When an opened
    photo's EXIF has no lens, `useAutoDetectOnLoad` calls `recover_lens_name`,
    which reads it from the file and writes it into the cache through their
    `update_exif_fields`, the path the metadata panel's edits take. Every other
    field, including any the user edited, is left as it was.
  - Verified on six EOS R6 Mark III CR3s through the whole chain to the lensfun
    match: `AG_LENS_DIR=... cargo test --lib mods::lens_name -- --ignored`.

## 26.41.10 — 2026-10-10

### Fixed

- **Argentum no longer holds 8-12 GB after an AI mask or an AI erase.**
  Measured on a Canon R6 Mark III raw (6960x4640): one AI erase took the
  process from 2.6 GB to 12 GB, and it settled at 8.5 GB, where it stayed after
  a change of photo. The eraser was blamed first; unloading it freed nothing.
  The AI mask models were 6.1 GB of it - SAM's encoder and decoder, U2-Net, the
  sky model and Depth Anything, which load together and which the eraser uses
  to select. ONNX Runtime's CPU memory arena keeps the most working memory a
  session has ever needed for as long as the session lives, and RapidRAW keeps
  its sessions until the app quits. Two changes:
  - Every model session is built without the arena (`mods/ai_session.rs`), so
    a run's working memory goes back when the run ends. Their
    `ai_processing.rs` imports it, on an anchor taken deliberately,
    and its eight `Session::builder()` calls became `session_builder()`, one
    line for one. The same test now settles at 3-4.5 GB with the models loaded,
    peaking at 7.2 GB for a few seconds while they run.
  - Models nothing is using are unloaded (`mods/memory.rs`, started from the
    startup anchor): the eraser, denoise and tagging after a minute, the mask
    models after five, because they are clicked again and again and take a few
    seconds to load. A model is in use while anything besides `AiState` holds
    its `Arc`; their `get_or_init_*` loads it again on the next click. With
    nothing loaded the same photo sits at 1.5-2.5 GB.
- **Freed memory goes back to Windows.** mimalloc keeps freed pages for reuse;
  `mi_collect(true)` every 20 seconds returns them, 1.3 GB at once in testing.
- **A photo no step changed is no longer copied.** `compute_patched_and_warped`
  and `compute_full_transformed_res` copied the 500 MB photo even when every
  step handed it back unchanged: no patches, lens correction or blur; no crop,
  rotation or flip. They share it now - two lines of their `lib.rs`, one for
  one. Worth sending upstream.
- **An enlarged raw opens looking like the raw.** Found on an R6 Mark III
  photo balanced to 4076 K: its 2x enlargement opened plainly blue, with
  crushed greens, without its three inpainted areas and without its masks.
  The enlargement holds the framed photo and its look travels in the sidecar,
  but the editor reopens it as an ordinary image, and none of the four
  survived that (`mods/super_resolution.rs`, no file of theirs changed):
  - *White balance* was copied as an absolute value. A raw is adapted from the
    camera's as-shot white, an ordinary image from D65, so the same number
    moved the enlargement further. It is restated as the white that adapts D65
    by the gains the raw got, relative sliders folded in.
  - *Tone was applied twice.* The enlargement held their CPU preview curve and
    the carried look ran the view transform again on top. A raw is now enlarged
    as linear light, encoded with the exact inverse of the editor's non-raw
    sRGB decode. The basic tone mapper's raw branch, or a raw tone curve, which
    ordinary images do not get, rides in the luma curve that follows it; AgX is
    the same for both. An unedited raw gets a sidecar too, for a raw's default
    look.
  - *Inpainting* was stripped with the other source-coordinate keys and never
    composited. It is composited before framing, as the editor does.
  - *Masks* were stripped the same way. Shapes move by the crop and scale with
    the enlargement, and stay editable. AI masks are re-rendered over the
    enlarged frame with the editor's own placement. Colour and luminance masks
    keep their sample point but select again from the enlarged pixels, so
    their edge can differ a little.

  What still differs: light above 1.0 clips in the 16-bit TIFF, a global
  brightness move lands slightly differently, and a scene-referred LUT keeps
  the raw's tone curve out.

### Added

- **The log says where the memory is.** A `[memory]` line whenever the total
  moves by 256 MB: the open photo's copies, the mask cache, results, which AI
  models are loaded, and the rest. It is how the mask models were found.

Registered as `memory-release`, `shared-unchanged-copies` and
`ai-sessions-without-arena`, with 35 decisions against the 1.6.5 review. The
enlargement's five new dependencies are under `ai-super-resolution`, with 27.

## 26.41.9 — 2026-10-09

### Changed

- **A RAW card at the top of the Color panel.** Camera profile, RAW tone
  rendering and highlight recovery were three cards of their own above White
  Balance, the only things in the panel without a heading. They decide how the
  file is read before any slider touches it, so they are now one section,
  "RAW", that folds like White Balance and remembers being folded. Inside it the
  rows read like slider labels, and "RAW rendering" is just "Rendering".
  `src/argentum/RawSection.tsx` uses their AdjustmentSubSection, with an id of
  ours (`argentumRaw`) in their `collapsedTools` setting. Their focus mode
  only folds tools on their own list, so the card follows it from our side:
  opening RAW folds the Color tools, and opening one of them folds RAW. No file
  of theirs changes. The dependencies are registered under `camera-profile`,
  with their 13 decisions against the 1.6.5 review.
- **The linear mask is two lines: full effect, and none.** RapidRAW draws it
  as a dotted centre line at half strength with a dashed line either side, and
  nothing says which side gets the effect; drawing one, the drag starts at the
  middle of the fade and the effect lands behind it. It is now a solid line
  where the effect is full and a dashed line where it has gone, with handles
  marked 100% and 0%. You draw it as a graduated filter: press where the
  effect should be full and let go where it should be gone. A handle moves its
  own end and the lines turn to follow, a line slides on its own (closer is a
  harder edge), and the band between them moves both. Stored exactly as
  RapidRAW stores it, so old masks open in it. `src/argentum/LinearMask.tsx`
  and `linearEdges.ts`. No line of theirs: presses on their mask stage are
  taken by a capturing listener, as the object brush did, and their stage
  canvas is hidden while a linear component is selected. The press also blurs
  whatever had focus, as a press on their stage would, or Delete is ignored
  while the last slider touched keeps it. In the masks panel and the AI panel.
- **The radial mask shows where its full effect ends.** A solid inner ellipse,
  inside their dashed outer one, that follows the Feather slider as it moves,
  and the outer ellipse while it is dragged or resized: that is read live from
  the Konva shape their Transformer holds, since the stored mask only moves on
  release. Their red mask preview is hidden while any slider is dragged, so
  Feather had nothing to show for itself. `src/argentum/RadialFeather.tsx`.
  Both are registry entry `mask-guides`, with its 42 decisions against the
  1.6.5 review.
- **Linear and radial masks fade out instead of stopping.** Both were a
  straight ramp clamped to 0..1, and the clamp leaves a corner at each end that
  the eye sees as a line. Both now fade with smoothstep, level at each end: the
  linear mask is exactly 100% and 0% on its two lines, and the radial feather
  uses the curve their brush feather already uses. darktable's gradient
  (`erf`) was tried first and dropped, because it carries on past its lines;
  its ellipse (`f * f`) keeps a corner at the inner edge. Feather 0 is still a
  hard edge. Edits that already have these masks render slightly softer.
  `src-tauri/src/mods/mask_falloff.rs`; their `mask_generation.rs` gets one
  import and two calls, its first anchor. Thumbnails are regenerated once
  (pipeline 6). Registry entry `mask-falloff`, with its 10 decisions against
  the 1.6.5 review.

### Fixed

- **The camera profile is always a dropdown.** With no profile installed it
  was the words "Built-in" under the label, and "Find one" a button beside it.
  Now Built-in is the first entry, installed profiles follow, and "Find one…"
  is the last until RawTherapee's profile for the camera is here. A profile it
  finds is selected; when none is published the dropdown stays on what it was,
  says so, and stops offering. The lookup now sends the camera's maker as My
  Gear's does, and a result that arrives after another photo has been opened
  is dropped. `src/argentum/CameraProfile.tsx`; no file of theirs changes.
- **Profile and Rendering sit on one line with their dropdowns**, as a label
  beside its value, rather than a heading above it. `CameraProfile.tsx` and
  `RawToneRendering.tsx`.

## 26.41.8 — 2026-10-09

### Added

- **White balance presets**, Lightroom's menu: As Shot, Auto, Daylight, Cloudy,
  Shade, Tungsten, Fluorescent, Flash, and Custom once a slider has moved. It
  is a Preset row at the top of the White Balance section, above Temperature,
  where Lightroom has its WB row; each entry shows its kelvin. It was first in
  the header beside K and the picker, which pushed "White Balance" onto two
  lines on a narrow panel even for Flash, the shortest name.

  The presets are Adobe Camera Raw's numbers (5500/+10, 6500/+10, 7500/+10,
  2850/0, 3800/+21, 5500/0), which carry over unchanged because RapidRAW
  1.6.5's kelvin and tint are the DNG SDK's: Robertson isotherms and a tint
  scale of -3000. A preset is written as an absolute kelvin in either slider
  mode, so Daylight is 5500 K on every photo it is pasted to.

  The label is worked out from the numbers on every render, so undo, paste and
  a slider drag keep it honest. Auto, the one entry the numbers cannot name, is
  remembered in the edit as `whiteBalanceAuto` and survives a reload because
  their loader keeps keys it does not know. JPEGs get the same menu for now.
  `src/argentum/WhiteBalanceMenu.tsx`. Their file gives Argentum one slot in
  that section, the `color-tools` marker in the header; the row is a container
  of ours put first in the section body, found from the marker by
  AdjustmentSubSection's markup, as AiModelsPlacement places its card. If that
  markup changes, the menu falls back into the slot. No file of theirs changes.
  Registry entry `white-balance-presets`, with its 37 decisions against the
  1.6.5 review.

### Changed

- **Auto white balance moved into the menu.** The wand button is gone; Auto is
  the second entry, detects exactly as before, and the button pulses "Auto"
  while it works. A result that arrives after another photo has been opened is
  now dropped rather than applied to the wrong photo.

## 26.41.7 — 2026-10-09

### Added

- **Compact panels**, in Settings > General under Font, off by default.
  Lightroom's layout, asked for by a tester who found the panels huge:
  - Sliders take one line, name, bar and value: about 20px a slider instead of
    56px, so a panel shows nearly three times as many. The bar is a thin line
    and the thumb a short upright marker centred on it, drawn in a box as wide
    as their 16px disc so their markers (as-shot white balance, other curve
    channels) stay on the value they mark. A Lightroom triangle under the line
    was tried first and hung into the row below. Long names end in "..." and
    show in full on hover; the name column is never narrower than 5.5rem.
    Colour grading sliders, half a panel wide under their wheels, keep two
    lines but get the thin bar and marker too.
  - **Row spacing**, a slider under the switch, 0-12px under each row (4 to
    start), applied live. Stored as `compactSliderGap`.
  - The tone curve's graph is 62% of the panel, centred, with smaller mode and
    channel buttons above it: about a third of its height. Their drags are
    measured against the graph's on-screen size, so points still follow the
    pointer.

  All of it is `src/argentum/compactSliders.css`, keyed on an attribute on
  `<html>`; no line of `Slider.tsx` or `Curves.tsx` changes, and drag, fine
  adjust, click-to-type and reset are theirs untouched. Stored as
  `compactSliders` in `argentum-processing.json`. Registry entry
  `compact-sliders`.

### Changed

- **The Subject mask is called Object**, Lightroom's name for a tool you draw
  a box round something with. Lightroom's Subject is one click and automatic,
  which is our Foreground. Only the label changes, in all 15 languages and in
  the Built-in AI card's list: the type is still `ai-subject`, so saved masks
  load as before, and a mask already named "Subject" keeps its name. Replaced
  in i18next at startup (`src/argentum/locales/renames.ts`), so no locale file
  of theirs is edited. Registry entry `object-label`.

## 26.41.6 — 2026-10-07

Merges RapidRAW 1.6.5 (`71a07921..79c2a46b`, 149 commits). The review is the
`79c2a46b` entry of `scripts/upstream-decisions.mjs` (818 overlaps); the
reasoning and the open ends are in `docs/UPSTREAM_CATCHUP.md`.

### Changed

- **White balance is RapidRAW 1.6.5's.** Their engine adapts with Bradford
  gains in log-LMS, reads a Kelvin value from the camera's as-shot data (A/D65
  matrix interpolation), balances per mask, and has an area picker on the
  original image, with a Kelvin/relative switch. It replaces `dt_white_balance`
  (retired from `modules.wgsl`) and our picker (`src/argentum/whiteBalance.ts`,
  `solve_white_balance_at_point`). The scene-linear anchor keeps the camera
  profile and runs just before their white balance.
- **Auto white balance stays ours** and answers in their units:
  `auto_wb::removing_illuminant` hands the detected illuminant to their
  `pick_white_balance`, and the button writes the result the way their picker
  does.
- **Old white balance edits are converted** (`mods/wb_legacy.rs`,
  `WhiteBalanceUpgrade.tsx`). An edit with no `whiteBalance` key predates the
  merge; it is converted exactly, relative to a tenth of a step where it fits
  their sliders and Kelvin where it does not, masks included. Folders are swept
  when the library lists them, the open photo is corrected once their loader
  has it, and presets are converted once at start-up with
  `presets.pre-1.6.5.json` kept.
- **AI Models moved to Settings > General**, under their Generative AI card,
  which 1.6.5 moved there from Processing. `ProcessingTabs.tsx` is gone;
  `AiModelsPlacement.tsx` places the card from the existing slot.
- **AI-Free mode hides Enlarge**, with their AI controls.
- From upstream, taken as they are: guided-filter shadows, highlights, whites,
  clarity and dehaze, and a rewritten Whites; HSL hue in a perceptual space;
  pick and reject flags (stored in `.agdata`); export border and pad to aspect
  ratio; an sRGB ICC profile in JPEG and PNG; Nikon lenses read from the
  MakerNote; embedded-preview RAW thumbnails; reorderable, collapsible
  adjustment sections and Tool Focus mode; curve fine adjust; saved crop
  ratios; Tauri 2.12; Czech and Dutch.
- Czech and Dutch say Argentum and `.agdata` where the other locales do, and
  carry our six strings.
- Thumbnail cache version 5: every rendering changed.

### Removed

- **RapidRAW Cloud.** Since the 1.6.4 merge Argentum had been starting a Clerk
  sign-in with RapidRAW's development key on every launch; 1.6.5 replaced it
  with their production key and a paid Cloud option. `noCloud.ts` marks their
  cloud store unsupported before their launch effect runs, `NoCloudTile.tsx`
  hides the tile, and the Clerk plugin, its session store, the desktop-cloud
  capability and the getrapidraw.com HTTP allow-list are out of the build.

### Fixed

- **Highlights above white survive a white balance change.** The old engine
  decoded the RAW a second time and clipped everything above white whenever
  Temperature or Tint was off zero; its correction was also weaker than its own
  maths (about three quarters in the midtones). Converted edits get what their
  sliders asked for.
- `custom_aspect_ratios` arrived without `#[serde(default)]` beside our own
  field; without it, every settings file written before this release would
  have failed to parse and the app would have started on defaults.

### Known issues

- Canon EOS-1D and 1Ds: the Kelvin readout is off, because RapidRAW's as-shot
  reader never reaches our MakerNote fix (a line in `raw_processing.rs`, which
  has no anchor allowance). The picture and the corrections are right.

## 26.41.5 — 2026-10-07

### Removed

- **The Object mask (the paint-to-select brush from 26.41.4).** On the first
  real test it lost to the Subject mask it was built beside. A stroke along an
  eye came back as the eye, the lids and part of the brow, while a Subject box
  drawn round the other eye came back as the eye. A box tells SAM how big the
  thing is; paint only says roughly where. The brush made up for that with five
  differently shaped prompts and rules tuned on about a dozen painted cases,
  and an eye sits close to the edge of one of those rules. Use Subject: draw a
  box, and add a second Subject set to subtract to leave part out.

  Gone: `mods/object_brush.rs`, `mods/matting.rs`, `ObjectBrush.tsx`,
  `objectMask.ts`, the `object_brush_mask` command, its strings, the ViTMatte
  credit and its row on the AI Models tab. Masks already made with it were
  stored as ordinary Subject masks, so they keep rendering and exporting
  unchanged.

  Its edge model, `vitmatte_small_composition_1k.onnx` (about 100 MB), would
  otherwise sit in the models folder with nothing listing it. It is now in
  `model_catalog::RETIRED`, and `model_manager` deletes it at the next start
  under the same checks as any deletion: a plain file, directly in the models
  folder, not reached through a link.

  The `object-brush` registry entry is retired in the `71a07921` review with a
  `retire:object-brush` decision, rather than deleted. `photoBox.ts` stays: the
  RGB readout uses it, and its dependency on `ImageCanvas.tsx`'s overlay svg
  moves to the `rgb-readout` entry. The code is in git at `c15e53f0`.

### Changed

- **AI models moved to Settings > Processing, as a tab beside Processing
  Engine.** It was a section of About, which is not where anyone looks for
  downloaded models. The slot their settings panel already renders for About
  and My Gear now renders for Processing too, just before the page;
  `src/argentum/ProcessingTabs.tsx` puts the two tabs there and hides their
  page while AI Models is picked. The panel is still
  `src/argentum/AiModels.tsx`.

## 26.41.4 — 2026-10-06

### Added

- **The Object mask: paint roughly over something and the mask snaps to it.**
  Lightroom's Select Object, in brush form. It is a new tile in the masks
  toolbox, after Subject. Paint over a thing and let go; paint again to add to
  it, hold Alt to paint what to leave out, and Start over to clear. Brush size
  is on the bar above the photo and on Ctrl+Up / Ctrl+Down, as for the brush.

  A stroke is put to SAM, the model RapidRAW's Subject mask already uses, five
  ways: points spread along the paint inside a box round the paint; inside a
  box round the brush's *path*; inside a box half as big again; with no box;
  and the box alone. The rules that choose, each from a failure on a real
  photo:

  - **The brush selects what was painted.** The answer inside the paint's box
    is the default. Covering more of the paint is not evidence for a bigger
    answer: rough paint over a see-through lamp is mostly the wall behind it,
    and the first version selected the wall.
  - **Spill is not meant.** Rough paint along an eye also covers lid; given a
    box that holds the spill, SAM returns eye and lid. The answer in the box
    round the brush's path is taken when it is smaller, covers the path, and
    explains nearly as much of the paint (within 10%). The last condition
    keeps a shoe's strap from winning over the shoe.
  - **Cut off means grow, but only so far.** When the answer runs into a third
    of its box's edge — a line drawn across a mug, a stroke down a lawn — the
    box grows by half the paint's size on every side. The unbounded answer is
    used only for a single dab, which is a click: unbounded, a line along an
    eye on a close-up became the whole face.
  - Parts of the answer the paint does not touch are dropped, and Alt-painted
    exclusions put the boxed answer in doubt.

  Then the edge. SAM sees the whole photo at 1024 pixels and draws its mask on
  a 256-pixel grid, so a small thing came back with a halo. Anything under a
  fifth of the photo gets a second SAM pass on a crop around it, where it has
  the 1024 pixels to itself; and every mask's edge is redrawn at full
  resolution by a matting model, ViTMatte, in a band one and a half grid cells
  either side of SAM's edge. Wider was tried and let a hair mask take the
  face. The model, about 100 MB, downloads the first time the Object mask is
  used, is verified by SHA-256, and is credited in About. Without it the brush
  falls back to the Subject mask's edge. Measured on this machine's CPU: about
  1-3 s a stroke for large things and 2-7 s for small ones, which the second
  pass costs.

  It edits none of RapidRAW's files. The tile is added to their toolbox array
  at startup; the component it creates is turned into an ordinary Subject mask
  carrying its strokes, so their renderer, export, Grow and Feather, and
  embedding warm-up all apply unchanged; and the canvas takes a press on the
  mask stage before their box tool sees it. Everything this leans on is listed
  in the `object-brush` registry entry. `mods/object_brush.rs` carries unit
  tests and an ignored test that runs the real model on a photo and writes
  overlays; on two test photos a stroke takes about 0.2 s once the photo is
  encoded.

- **Settings > About > AI models.** Each AI feature downloads its model the
  first time it is used, and nothing showed what had arrived: a few features in,
  the models folder holds well over a gigabyte. The new section lists every
  model the app knows about, what it is for, whether it is on this computer and
  how big it is (or how big the download is), with the total, and a Delete
  button per model. A deleted model downloads again the next time its feature is
  used; there are no download buttons.

  The list is `mods/model_catalog.rs`, and adding a model is one entry there.
  RapidRAW's file names and addresses are private constants in its
  `ai_processing.rs`, so they are copied rather than made public, and its tests
  read that file: they fail if a copy drifts or upstream saves a model the list
  does not know. Deleting goes through `mods/model_manager.rs`, which takes an
  id, never a path, and only removes names the list gives, directly inside the
  models folder and not through a link.

  Something Windows will not delete while it is open, and the graphics card
  runtime once a run has picked it (ONNX Runtime loads it lazily from that path
  and would crash the next AI feature if it vanished), is not reported as
  deleted. It is marked, shown as waiting, and removed by `startup::init` at the
  next start, before anything can load it.
  The edge model the Object mask downloads is on the list too.


## 26.41.3 — 2026-10-06

### Changed

- **AI enlargement runs on the graphics card on Windows.** On the CPU, 2× on a
  32 MP photo took around half an hour: 15.8 s for each 512px tile on an Intel
  Core Ultra 9 288V, 187 tiles. On that machine's Arc 140V the same tile takes
  0.9 s at 2× and 3.7 s instead of 49 s at 4×, with output identical to the
  CPU's.

  It uses Microsoft's DirectML build of ONNX Runtime 1.22, the release RapidRAW
  already ships, which runs on any DirectX 12 GPU. It is not bundled: like the
  models, it downloads the first time enlargement runs, from Microsoft's NuGet
  package (`Microsoft.ML.OnnxRuntime.DirectML` 1.22.0, SHA-256 `29f9872d…`),
  and only the runtime for the machine is kept (16 MB). `mods/gpu_runtime.rs`
  pins it from `startup::init`, before anything loads ONNX Runtime, so it
  becomes the one runtime the process uses; RapidRAW's other AI features ask
  for no GPU and keep running on its CPU path. DirectML.dll is not downloaded:
  the runtime only loads it for a GPU session, and Windows 11 has a recent
  enough copy. Without one, or on macOS and Linux, enlargement runs on the CPU
  as before. If the GPU fails partway through a photo, out of video memory
  on a large 4× tile or a driver reset, that photo is redone on the CPU. The
  progress line says which device is working.

- **AI enlargement does about 20% less work.** Tiles overlapped by 3/16 of
  their width; they now overlap by 3/32, 48px on a 512px tile. Against a single
  whole-image pass, the mean error inside the blended seams stays under one
  level in 255. A 32 MP photo goes from 187 tiles to 150.

- **AI enlargement works on the framed photo.** It enlarged the whole
  uncropped image, so with a tight crop most of the work went on pixels that
  were thrown away. It now applies the crop together with the straightening,
  rotation, flips, perspective and lens correction it is measured in, through
  the export's own `apply_all_transformations`, and enlarges only that. The
  enlarged photo keeps the look, exposure, colour, curves and the rest, as
  editable settings, and none of the framing, which is already in its pixels:
  every key that call reads is left out of its sidecar, now including the lens
  profile and corrections. A virtual copy is enlarged with its own crop and
  edits; the sidecar used to come from the original.

### Fixed

- **The Super Resolution window shows its before/after comparison.** The
  comparison box sized itself as a percentage of a parent that had only a
  minimum height, and with both photos positioned absolutely it collapsed to
  nothing: the labels and the slider appeared over an empty area, while saving
  worked. The box now fills a 60vh preview area.

### Decided

- **Real-ESRGAN stays.** Four newer 2× models were measured on R6 Mark III
  photos against `RealESRGAN_x2plus`: ParagonSR2 Photo and Stream (Phhofm,
  2026-01), 2xParagonSR Nano GAN (2025-11) and 2xPublic RealPLKSR real_nn
  (2025-06). The two fast ones (12× and 16×) look like a plain resize or break
  thin lines into dashes; ParagonSR2 Photo is softer at the same speed; RealPLKSR
  invents hair strands and is slower. On the GPU the speed argument for
  switching goes away.

## 26.41.2 — 2026-10-05

### Fixed

- **The Highlight Recovery switch now changes the photo on screen.** It said
  "applies to the next photo you open" and did not manage even that: recently
  opened photos are served from memory without decoding again, so for any of
  them, including the one on screen, the switch did nothing.

  Flipping it now decodes the open photo again with the new setting and
  re-renders it with the same edits. `mods/redecode.rs` decodes to one side
  while the old version stays on screen, swaps it in only if the photo is
  still open and no newer flip superseded it, and only then drops the caches
  built from the old pixels. That ordering is deliberate. Calling `load_image`
  empties the open image first, and the four failed attempts at a live
  camera-profile switch broke on exactly that window: a black flash, a preview
  worker finding nothing. Masks, AI patches and AI results are kept. The other
  recently opened photos are dropped from memory, so they decode under the new
  setting too.

- **With Highlight Recovery on, a darkened blown window is no longer
  lavender.** Where only green clipped, red and blue are real, and on a window
  behind a portrait they carried the window's cool light. Recovery kept that
  colour in every rebuilt pixel up to the level where the *last* channel clips,
  more than a stop above the first on daylight white balance. Beside the
  neutral blown core, it read as a lavender band once the photo was darkened.
  Rebuilt pixels now keep their recovered brightness and are neutral by half a
  stop above the first clip. Measured on that frame: fades ending at 1.1×,
  1.25× and 1.5× all removed the band without bringing back outlines at the
  clip edge, and half a stop sits between the two longer ones. Thumbnails
  regenerate once.

## 26.41.1 — 2026-10-05

### Fixed

- **Blown highlights are white again, not pink.** A window behind a portrait,
  or any area where the sensor clipped in every channel, came out flat magenta
  in the editor, the thumbnails and exports. It started with the RapidRAW
  1.6.4 catch-up on 2026-09-23.

  Every photosite in such an area sits at its ceiling, and white balance then
  multiplies red and blue by two or more. A compression pass in
  `raw_processing.rs` used to desaturate everything above white and hide that.
  RapidRAW removed it (`85bf424a`) and covered the gap with a post-demosaic
  colour correction (`40cfa3df`). The catch-up took the removal and declined
  the correction, because it would stack on Argentum's own recovery, and
  nothing replaced it.

  `highlights::settle_blown` now does that job before demosaic, from the
  photosites that are actually at their ceiling rather than from a colour
  guess. With Highlight Recovery on, fully blown blocks are set neutral at the
  brightest level recorded, so the core is never darker than its reconstructed
  edge. With it off, clipped areas are clipped to white, as any RAW developer
  does. Saturated colours that did not clip are untouched, and a photo with
  nothing clipped decodes exactly as before. Cached thumbnails regenerate once.

- **Highlight recovery no longer draws outlines round blown areas.** Two
  causes. Where red and green clipped but blue survived, recovery estimated
  brightness from blue alone. When that came out lower than the clipped red
  already proved, green was rebuilt too low while red stayed at its ceiling,
  so the reconstruction was itself magenta. A clipped channel is now a floor
  on the estimate. And the rebuilt edge, in the photo's measured highlight
  colour, met the white blown core in a hard step: a cyan or pink line round
  anything seen through a blown window. Rebuilt pixels now fade from their
  reconstructed colour just over the clipping point to neutral as they near
  full clipping.

## 26.39.2 — 2026-09-23

*Backfilled on 2026-10-05: the release shipped without a changelog entry. Written
from its published release notes and PRs #24–#27.*

### Added

- **Local AI super-resolution, 2× and 4×.** The model is downloaded and
  verified on demand, and processing adapts to the machine. Supported edits
  carry over; unscaled crop and mask data does not leak into the enlarged
  output. (#25)
- **Selectable RAW tone rendering: Default, Base Curve and Auto-Matched.**
  Chosen per photo in Basic, under the Tone Mapper. Default is RapidRAW's path
  unchanged. Base Curve is a darktable-style curve, currently a generic
  Canon-style fallback. Auto-Matched is RawTherapee-style, derived from the RAW
  and its embedded JPEG. The curve is stored per photo and applied in the
  existing GPU pipeline. (#24)
- **Import dialogue improvements, ported from RapidRAW #1714.** Settings
  persist between sessions. Import can apply automatic edits, presets and lens
  correction, and reads rating, label and keywords from sibling or embedded
  XMP. Argentum's `.agdata` / `.agexif` sidecars are kept; that boundary was the
  merge's only conflict. (#27)
- **RapidRAW 1.6.4 catch-up**, with every overlap decision recorded in
  `docs/UPSTREAM_CATCHUP.md`: the final Brightness implementation, scene-linear
  headroom above white, the neutral-grey canvas, persistent Quick Filter,
  Vibrance and RGB curves. Argentum's highlight recovery and 32-bit-float TIFF
  output are kept, and rawler is pinned to the C50 data commit `16b9b010`. (#26)

### Fixed

- Associated sidecars are cleaned up when a photo is deleted, and folder counts
  refresh afterwards. (#27)
- Enlarged images keep their full-image fit, and mouse-wheel zoom works on
  them. (#25)

### Known issue

- **Fully blown highlights render magenta.** The catch-up removed the
  compression pass that had been making them white. Fixed in 26.41.1.

## 26.39.1 — 2026-09-22

### Added

- **Custom LUTs can now be organized into libraries.** Create named groups,
  import into a chosen group, collapse groups, and move, rename or delete them
  without moving the underlying LUT files.

### Fixed

- **Bright RAW detail is preserved further through editing.** Highlight values
  are no longer cut down too early while noise reduction and sharpening run,
  leaving the final display mapping to handle them.

## 26.38.3 — 2026-09-17

### Fixed

- **Canon EOS C50 `.CR3` files are now recognised.** RapidRAW issue [#1735](https://github.com/CyberTimon/RapidRAW/issues/1735)
  reported that stills from the C50 opened with an unknown-camera error because
  the rawler fork did not yet contain the camera's data. Argentum now pins an
  Ag-owned rawler revision containing only the Canon EOS C50 camera definition.
  No decoder or UI changes were needed.
- **Canon 1D and 1Ds raw `.TIF` files are routed to the raw decoder.** These
  cameras wrote real Bayer raws in TIFF containers before `.CR2` existed, so
  treating every `.TIF` as an ordinary image opened the small embedded preview
  instead of the photograph. Argentum now asks the decoder whether an ambiguous
  TIFF is actually a raw file, while leaving ordinary TIFFs on the normal image
  path.

## 26.38.2 — 2026-09-15

### Fixed

- **Canon EOS-1D and 1Ds files are no longer green.** Reported against upstream
  as [RapidRAW #1678](https://github.com/CyberTimon/RapidRAW/issues/1678), with
  a sample frame from the reporter; it reproduced here exactly.

  Those bodies predate Canon's ColorData block, so they keep their white balance
  in MakerNote `0x00a4`. rawler knows the tag — `Cr2Decoder::get_wb` falls back
  to it by name as `Cr2OldWB` — but looks for it with `self.tiff.get_entry`,
  which walks the root IFD chain, and `0x00a4` is a *MakerNote* tag. Every other
  makernote read in that decoder goes through `self.makernote`; this one does
  not. So it is never found, `get_wb` returns `[NaN; 4]`, and rawler's
  `develop_intermediate` substitutes `[1, 1, 1, 1]`. A Bayer frame developed
  with no white balance at all is green — that was the whole of it. It also
  explains why the reporter could not dial it out: the slider is a relative
  adjustment on top of a frame that never received the camera's multipliers.

  `mods/canon_old_wb.rs` reads the table itself and green-normalises it — the
  stored triple is scaled to green = 512, and rawler's `0x00a4` branch does not
  normalise, so passing it through unchanged would be a uniform 512x gain. On
  the reporter's `91BX8040.TIF`: `[842, 512, 633]` → `[1.645, 1.0, 1.236]`.
  Gated on rawler having come back with NaN, so it names no camera and cannot
  override a body that already has coefficients.

- **The Canon MakerNote reader now honours the file's byte order.** It came out
  of `sraw_levels` and read little-endian, which CR2 always is. The 1Ds writes
  `MM` — a big-endian TIFF older than the CR2 container — and a big-endian IFD
  read the wrong way round does not fail: the entry count reads as nonsense, the
  walk finds nothing, and the answer is a polite "no white balance here", which
  is precisely the symptom being fixed. Now in `mods/canon_makernote.rs`, shared
  by both callers, with the order taken from the file's own magic.
- **A `.TIF` that is really a raw now opens as one.** Canon's original EOS-1D
  and 1Ds predate the CR2 container: they wrote raws as TIFF files with a `.TIF`
  extension, a real Bayer mosaic reached through a MakerNote offset, with two
  small RGB previews sitting in front of it in the IFD chain.

  `formats.rs` decides raw-ness by extension and `tif` is in
  `NON_RAW_EXTENSIONS`, so those files never reached the raw decoder. They went
  to the ordinary image loader, which read the first image in the chain — on the
  file from [RapidRAW #1678](https://github.com/CyberTimon/RapidRAW/issues/1678)
  that is a 288x192 thumbnail — and the app presented it as an 11 megapixel
  photograph. No error, no warning: just the wrong picture, small.

  The extension cannot settle this and has not been able to since 2002, so
  `mods/tif_raw.rs` asks the contents instead. Not "is the Make Canon" — an
  ordinary TIFF exported from a Canon photo inherits that, and can inherit a
  whole MakerNote with it — but whether a raw decoder will actually open the
  file. `rawler::get_decoder` parses the container and checks the camera against
  its own table without decoding a pixel, so the test and the consequence are
  the same code path and cannot drift apart. Verified both ways: it accepts the
  1Ds file and rejects an ordinary TIFF. Only `.tif` and `.tiff` are ever
  sniffed, the answer is cached against size and modification time, and every
  other extension still answers without touching the disk.

  This also covers the Kodak, Leaf and Phase One backs that named their raws the
  same way; each costs no further line of upstream's.


### Internal

- **Made the three roadmaps agree with what has shipped.** Reviewed against the
  three releases that exist (`26.37.19`, `26.37.20`, `26.38.1`) rather than
  against the plan:

  - The Releases page in the app had stopped at `26.37.20` while the application
    reported `26.38.1` - the one drift a user can see. It now carries the TIFF
    metadata, the bit-depth choice and upstream's Ctrl crop gestures. `26.37.21`
    correctly gets no entry: a bumped number between releases is a placeholder,
    and every number on that page is a real release.
  - The 8/16-bit selector shipped in `26.38.1` with no changelog entry at all,
    and `docs/ROADMAP.md` still had it as not started. Both fixed; the entry is
    under `26.38.1`, where the work actually landed.
  - **Upstream has built half of a roadmap item and nothing said so.**
    `useSortedLibrary.ts` groups RAW/JPEG pairs through `utils/imageGrouping.ts`,
    so "the grid is one flat list and nothing groups" was wrong; and sorting by
    capture time, which the in-app roadmap still listed as a reason to want
    grouping, arrived in upstream's `0e8029bd`. Grouping by date, camera or lens
    is still not done - pair grouping is a different thing - but the argument for
    it no longer rests on a fault that has been fixed. This is the failure mode
    `featureReview` exists for, found by reading the tree rather than the diff.
  - The #1466 triage row said its encoder "was not needed". True when written,
    and no longer: its encoder arm is what the 8-bit mode borrows.
  - The memory row now names the cost `26.38.1` added - a TIFF metadata write
    re-serialises the whole encoded file, 3-4x its size, about 2.5GB on a 60MP
    16-bit export.

## 26.38.1 — 2026-09-14

### Added

- **Choose 8 or 16 bits for a TIFF.** Every TIFF Argentum wrote was 16-bit
  whether that was wanted or not, and a file going to a client is a delivery
  rather than a master. The control appears under Export for TIFF and no other
  format.

  The encoder arm is upstream [#1466](https://github.com/CyberTimon/RapidRAW/pull/1466)'s,
  marked between `// upstream #1466` and `// end upstream #1466` in
  `export_processing.rs`: an 8-bit image writes `Rgb8`, everything else `Rgb16`.
  What is *not* theirs is where the depth lives. Theirs puts `tiffBitDepth` on
  `ExportSettings`, into their presets, and threads a fourth parameter on
  `encode_image_to_bytes` through six of their files and three strings in
  thirteen locales - the counter-example CLAUDE.md names. Here it is Argentum's
  own preference, stored beside the profile library as highlight recovery is,
  and the encoder reads the depth from the image it was handed: an 8-bit export
  renders `ImageRgba8`, a 16-bit one `ImageRgba32F`. `src/argentum/ExportPrecision.tsx`,
  one marker in their panel. See the `export-precision-selector` registry entry.

  **Two bugs this would have shipped, both found in review.** Dispatching on the
  image type means a size estimate has to render at the precision it will encode
  at, or a 16-bit TIFF is quoted at the 8-bit size; both estimate sites now go
  through `render_for_export`. And `argentum-processing.json` was written whole
  on every save, which is correct for one setting and silently destroys the
  rest - saving an export depth would have switched highlight recovery back on,
  and the bug report would have been about highlight recovery. Reads and writes
  go through `mods/ag_settings.rs` now, which changes one key and leaves the
  others alone; highlights moved onto it.

- **An exported TIFF keeps its EXIF.** Camera, lens, exposure, date, copyright
  and — unless you ask for them to go — GPS. The Keep metadata switch is now
  shown for TIFF and means it; before, it was ticked by default, hidden for
  TIFF, and silently did nothing on exactly the format chosen for handing work
  to another editor.

  Upstream returns early for TIFF behind a `FIXME: temporary solution until I
  find a way to write metadata to TIFF`. The reason is structural:
  `little_exif` 0.6.23 treats a TIFF as one big EXIF structure, so writing to
  one replaces the whole file with an encoding of the metadata, strip data and
  all — and the fresh `Metadata::new()` that is right for JPEG holds no strips
  and none of the ten structural tags a TIFF must carry. So
  `mods/export_metadata.rs` seeds from the TIFF we just encoded instead, and
  merges upstream's tags into that. Their tag gathering is reused rather than
  reimplemented, by handing their own writer a one-pixel JPEG and reading the
  tags back out of it. `exif_processing.rs` is not touched.

  Also fixes a gap the bit-depth work opened: their encoder accepts `.tif` as
  well as `.tiff`, and the metadata writer matched only the longer spelling.

  Exported TIFFs are stamped `Software = Argentum`. Other formats still say
  `RapidRAW`, which is a rebrand question rather than part of this.

- **Use less memory** to the roadmap. The pipeline keeps gaining
  full-resolution copies of the photo and has never been measured; the 16-bit
  export target is four bytes a channel where the preview is two, and going f32
  on the input doubles that too. Measure a 45MP file first — deciding what to
  drop before knowing what it costs is guessing.

- Hold Ctrl while dragging on the photo to move its crop, or hold Ctrl and use
  the wheel to resize the crop. Ctrl-double-click resets crop and rotation.
  These gestures also work outside crop mode. Upstream `97cc7d5b`.

### Changed

- **16-bit TIFF export is in progress, not done.** It shipped in `26.37.20` and
  both roadmaps called it finished. The container is 16 bits; the content is
  about 11, because the photo is still uploaded as `Rgba16Float`. A row that
  claims a depth the pipeline cannot fill is the kind of promise this roadmap
  exists to avoid making.

### Internal

- Prevent the mask overlay from drawing a zero-sized canvas when returning to
  the library. The user confirmed the back arrow is stable after this fix.

- Merged RapidRAW through `5ad3ba0b` and recorded the dependency review. The
  later highlight recovery commit `40cfa3df` remains pending review. See
  [the catch-up rationale and next steps](docs/UPSTREAM_CATCHUP.md).
- Preview cropping reuses the patched/warped image, with upstream's follow-up
  correction preserving lens blur and transformation order.
- Upstream reviews now consider the interface and workflow separately from
  processing, including when Argentum keeps its own implementation.

## Versioning: `yy.isoWeek.release`

```
26.37.1
 │  │  └── release within that week, counting from 1
 │  └───── ISO week number
 └──────── ISO year, two digits
```

No arguments about what counts as major or minor. The version says when it was
built, which is the thing you actually want to know a year later.

Current week:

```bash
date +%g.%V
```

**Bump immediately after releasing, never before.** The moment `26.37.19` was
published, the working version became `26.37.20`. So a number that exists on the
Releases page is a release, and a number one ahead of it is a build from source
- which answers "which version am I actually running?" without a suffix, a
build-metadata tag, or anything the Windows installer might refuse.

It also makes the in-app update check behave by accident: a development build is
*newer* than the latest release, so it stays quiet instead of offering to
"update" you to something older than what you are running.

**The bumped number is a placeholder, not a prediction.** It says "unreleased,
and ahead of what shipped" - nothing more. It cannot say which week the next
release will land in, because nobody knows: bump to `26.37.21` on a Saturday and
release the following Tuesday and the real number is `26.38.1`. So **the release
commit sets the true `yy.ww.n`**, and the number sitting in the tree between
releases is only ever a marker.

Nothing breaks when the week rolls over, because `compareVersions` in
`MainLibrary.tsx` compares the parts numerically, left to right: `26.38.1` is
newer than `26.37.21`, and `27.1.1` is newer than `26.52.9`. Both properties the
convention exists for survive it - a development build stays newer than the last
release, so the update check stays quiet, and every number on the Releases page
is still a real release.

**Two digits, not four, and that is not a style choice.** It was `yyyy` until
`26.37.19`, whose Windows build failed with

```
failed to bundle project: `app version major number cannot be greater than 255`
```

Windows installers cap the major version at 255, so `2026.x.y` can never be
packaged for Windows - the platform Argentum is actually developed on. macOS and
Linux have no such limit and built all twenty artefacts happily, which is why it
took a real release to find out.

Every historical version here was renumbered with it. That is safe because none
of them were ever published, and it is *necessary* because the in-app update
check compares version numbers: leaving the old entries at `2026.x` would make
every future release look older than the past, and the check would never fire
again.

**This file is the engineering record. The app does not show it.** What a user
sees is written separately, in plain language, in `src/argentum/releases.ts` —
one line per release answering "what changed for me?", with no file names.
Rendering this file in the app was tried and abandoned: filtering an engineering
log into user-facing notes does not work, because the split is not structural.

So a release touches two files. Everything here, and — only if a person would
notice the difference — a line there. Likewise `src/argentum/knownIssues.ts`
holds what is broken *now*, and `roadmap.ts` what is planned; a `### Known
issues` list in a release entry goes stale the moment it is fixed.

`### Internal` marks build tooling, dev environment and repository housekeeping.
Worth keeping, never user-facing.

**Every harvested module gets an entry naming its source file and upstream
commit hash.** That line is the only thing connecting our code back to where it
came from — without it there's no way to tell later whether upstream moved on.

---

## 26.37.20 — 2026-09-13

### Internal
- **`pr-ci.yml` is manual now, like `ci.yml`.** It still carried RapidRAW's
  `on: pull_request` with no path filter, so opening the first pull request this
  repository has ever had compiled the application on twelve desktop targets to
  land a twenty-seven line roadmap note. `ci.yml` was made manual in 26.37.19 for
  exactly this reason and `pr-ci.yml` was missed, because until branch protection
  arrived nothing here went through a pull request at all. `lint.yml` still runs
  on every push and pull request, and `upstream.yml` — the required check — is the
  one that decides whether a change is safe to merge.

### Fixed
- **A 16-bit TIFF export contained 8-bit data.** `encode_image_to_bytes` wrote
  `ImageRgb16(image.to_rgb16())` over an RGBA8 buffer, so every value in the file
  was an 8-bit number multiplied by 257. The header said 16-bit, Photoshop said
  16-bit, and nothing anywhere said otherwise - which is worse than exporting
  8-bit honestly.

  The encoder was never the broken part and has not been touched: it was being
  handed 8-bit data. What changed is the render. Exporting to `.tiff` now
  builds a second compute pipeline whose storage texture is `rgba32float` instead
  of `rgba8unorm`, and quantises once at the encode - clamp, scale, round, no
  dither - the way darktable goes from its f32 pixelpipe to a format plugin. What
  that removes is the 8-bit *output* bottleneck and only that: the upload and the
  intermediates are still f16, so "quantises once" describes the path from the
  compute pass to the file rather than the whole pipeline.

  Two things the first draft missed, both found in review, both fixed here. The
  per-mask export wrote its `_mask_N_image.tiff` companions through the old 8-bit
  path, so a TIFF batch with masks on produced one honest file and N dishonest
  ones. And the watermark composited through `Rgba<u8>`, quantising every pixel in
  its bounding box - transparent ones included, so a watermark at zero opacity
  demoted a rectangle of the photograph and put nothing there in exchange. An
  export render also now takes a lock of its own: it stopped holding the shared
  processor mutex, and the batch scheduler sizes its workers from system RAM, not
  from VRAM.

  The approach is **dimafa's**, from upstream pull request
  [#1466](https://github.com/CyberTimon/RapidRAW/pull/1466) @
  `0e8cd15977001cee9f86d5efb6adccc105db4cb1`: build the export pipeline by
  rewriting the storage format in the shader source, and gate the 8-bit dither
  behind a pipeline constant. That gate is marked in
  `src-tauri/src/shaders/shader.wgsl` between `// upstream #1466` and
  `// end upstream #1466`. The *idea* is theirs, not the text - their override is a
  `u32` tested with `== 0u`, this is a `bool` and a negation - so the markers
  record where the thinking came from rather than promising a clean merge. Their target is `rgba16float`; ours is `rgba32float`, because
  half-float carries 11 significant bits and so lands the brightest stop of an
  encoded signal on a grid of roughly 32 steps out of 65535 - a large improvement
  over 8-bit, and still not what the container promises. Nothing of
  [#1395](https://github.com/CyberTimon/RapidRAW/pull/1395) is used: its bounded
  intermediate textures already exist here as `clamped_tile_size`, and its
  capability gate belongs to the half-float design this did not follow - not
  re-read against a 32-bit target, so it is the first thing to look at if the f32
  input on the roadmap is ever attempted.

  Everything Argentum added is in `src-tauri/src/mods/export_precision.rs`, and
  the three files of upstream's that take part get one line each that *mentions*
  us - an import of `Precision` in the two Rust files, from which the storage
  format, the shader text, the dither constant and the bytes per pixel of the
  readback all follow, and in `shader.wgsl` the marked block rather than an
  import, since WGSL has none. That is the anchor count, and it is not the
  maintenance cost: their constructor gained a
  parameter, four texture and pipeline descriptors read their format from that
  value, the readback strides multiply by it, and four export call sites pass it.
  The registry entry lists all of it, because "one import" is the cheap half of
  the story.

  **What it does not do, stated plainly:** the input is still uploaded as
  `Rgba16Float`, exactly as upstream does it, so this is not f32 end to end. The
  flare pass samples that texture through a filtering sampler, and a filtered
  `Rgba32Float` needs the `FLOAT32_FILTERABLE` device feature - which would mean
  either the same export producing different precision on different machines, or
  changing a texture every preview also uses. That is a separate change and is on
  the roadmap, as is EXIF in a TIFF - which this does not add, because
  `write_image_with_metadata` returns early for TIFF behind an upstream FIXME that
  wants a round-trip test of its own before it comes out.

  An export builds its own processor and drops it, so a preview never pays for a
  32-bit target, and the two full-resolution scratch textures that only the
  display path writes to are allocated one pixel each instead of 407 MB each.
  That last part was wrong when first written - a comment claimed the whole cost
  was "about 50 MB" while an export was still asking for 814 MB of textures
  nothing touches. A review caught it, along with a `u32` overflow in the
  readback sizing that a 16384x16384 image - exactly what the dimension guard
  permits - would have turned into a panic.

  Tested on a GPU, and without one. Without: naga compiles and validates the rewritten shader, the
  storage-format rewrite fails loudly rather than silently if upstream respells
  the declaration, and the quantisation is checked against two negative controls
  - 8-bit widened to 16 (every value a multiple of 257) and half-float rounding -
  either of which would pass a test that merely asserted "16-bit". With: a real
  device renders a ramp finer than 8 bits can carry and the result is checked for
  being off the 8-bit lattice, for not reversing (a wrong stride is a sawtooth)
  and for every row agreeing (a wrong *row* stride is invisible in one row).
  Those are `#[ignore]`d, because CI has no adapter and a test that fails for
  want of a GPU teaches nobody anything: `cargo test --lib -- --ignored`.

  **What none of those tests asked, and should have:** how many bits actually
  arrive. Every one of them asks "better than 8-bit?" or "f32 rather than f16?",
  which is the right question for catching a fake and the wrong one for measuring
  a real thing - and a 16-bit headline shipped over an 11-bit pipeline with a
  green board behind it. There is now a test that renders a full-range ramp at
  four sampling densities and asserts the result is *equal* to a CPU half-float
  round-trip of the same ramp: 2048 inputs give 2048 levels, 4096 give 3073, 8192
  give 4097, 16384 give 5121. Exact agreement at every density, which says two
  things - the precision of an export is exactly the precision of its upload, and
  the rest of the render adds no error of its own.

  It also kills a misreading. Those counts are not a ceiling: half-float holds
  1024 values in *every* octave, so the count climbs by 1024 on each doubling of
  the ramp, and `log2` of one of them is a property of the sampling rather than a
  bit depth. The honest number is the one this file already carried - 11
  significant bits, 1024 levels per stop. The test is expected to fail the day the
  export input becomes f32, which is the point of writing it as an equality.
- **Two AI patches of the same base64 length shared a cache entry**, and the
  first one rendered was served for both. `calculate_transform_hash` hashed
  `.len()` of the patch data rather than the data. Carried early from upstream
  pull request #1307, marked in `src-tauri/src/cache_utils.rs` between
  `// upstream #1307` and `// end upstream #1307`; still unmerged upstream at
  `5ad3ba0b`.
- **sRGB decoding used an exponent of 3.0 where the standard says 2.4**, which
  darkened the midtones of every non-raw image. From upstream pull request
  #1633, marked the same way in `src-tauri/src/raw_processing.rs`.

### Internal
- **The mergeability checker could not see a deleted file, and reviewing what
  upstream sends was not enforced at all.** Both found by a second model, both
  reproduced before being fixed. Deleting a whole 257-line upstream component
  changed the checker's output by nothing: `+++ b/…` does not match `+++
  /dev/null`, so a deleted file's lines were charged to whichever file preceded
  it in the diff, or dropped when that file was one of ours.

  The deletion gate is now a **removal** gate with no allowance. A `-` line
  answered by a `+` is a replacement and does not count, which is why the
  `.rrdata` → `.agdata` rename went from 31 deletions to zero and gave up its
  exception. Everything genuinely removed is written down: their eyedropper
  white-balance maths, their clipping block in `shader.wgsl`, the Ko-fi link,
  the Android matrix entry in three workflows.

  Overlap review replaces the stale-sha line that was meant to force it. The
  commit we have reviewed through, and a verdict for every upstream change that
  lands on code of ours, live together in `scripts/upstream-decisions.mjs`;
  `check:merge` re-derives the overlaps from git and fails until each has a
  decision and a reason. `CHANGELOG.md`'s base sha is checked against that
  register instead of being written by hand.

  The review now starts from the register rather than the merge-base, so merging
  no longer erases the window, and it watches the *files* our borrowed fixes sit
  in rather than grepping commit subjects for `#1307` — upstream `8737fc4e`
  rewrote the hashing module one of them is inside and named no pull request at
  all. Its own detection was the first thing to catch it.

  `scripts/upstream-diff.mjs` and `scripts/upstream-overlaps.mjs` split the
  logic out of the checker so it can be tested; `npm run test:checks` drives it
  against throwaway repositories, covering whole-file deletion, upstream editing
  borrowed code with no PR number, a landed and a pending borrow together, and
  reviewing after the merge. `.github/workflows/upstream.yml` runs all of it and
  fails — rather than skipping quietly — when the upstream remote or the full
  history is missing.

- **Then the line counts stopped being evidence, and an inventory took over as
  the gate.** The removal count had become the thing standing between us and a
  bad merge, and it cannot bear that weight: `get_all_adjustments_from_json`
  gained a fifth parameter and five call sites across four of their files were
  rewritten one line for one. Nothing added, nothing removed, and every export
  path now depends on a signature upstream owns. Equal counts prove the diff is
  tidy and nothing else, so all three counts are warnings now.

  `scripts/upstream-registry.mjs` replaces them: seventeen entries covering every
  Argentum feature, borrowed fix and deliberate behaviour change, each naming the
  upstream files, symbols and keys it depends on and what proves it still works —
  including where the answer is nothing, which is recorded rather than tidied
  away. Touching a file of theirs that no entry claims now fails the build, and
  overlaps are derived from that inventory rather than from two hand-kept lists.

  Two records were wrong and are corrected: the `exif_processing.rs` exception
  described a call into a `mods::sidecar` that has never existed and claimed
  legacy `.rrdata` files are still read, which they are not — the orphaning is
  deliberate and is registered as such; and the `file_management.rs` note read
  "31 replaced, nothing missing" about a rename that deliberately orphans every
  sidecar RapidRAW has ever written.

  A review requirement can no longer be erased by removing what created it.
  Deleting a `// upstream #NNNN` marker used to delete the reason anyone had to
  think about it; the tree and the registry must now agree, entries are retired
  rather than deleted, and an entry retired *during* the window under review
  still owes that window its decision.

  Last, the part no detector does: a file match finds upstream changing something
  we registered, never upstream building the same feature somewhere we have never
  touched. Every review entry now carries a `featureReview` verdict and reasoning
  — a person's claim that the batch was read for duplicates. Nothing verifies the
  sentence. It is required so the claim is made rather than assumed, which is the
  same mistake as reading a clean merge as proof of safety.

  `npm run test:checks` covers all three gaps plus post-merge review and a mixed
  batch of landed and pending borrowed fixes.

- **Two ways round the new gates, found in review and both reproduced first.**
  A retirement worked for exactly one window. `activeFor` compared `recordedIn`
  against a single sha, so an entry retired in review 2 went quiet for review 3
  and was live again for review 4 and everything after it — a resurrection, in a
  mechanism whose whole job is not to forget. Retirement is ordered against the
  review history now: live up to and including the review that retires it, dead
  in every window after.

  And deleting a registry entry together with its markers erased the requirement
  outright: nothing in the tree, nothing in the registry, nothing left to
  disagree. The inventory is append-only, and our own git history is what says
  so — every id the file has ever held must still be in it. A retirement must
  also name a review that exists and carry a matching `retire:<id>` decision in
  it, because a retirement is how an entry stops generating work and was
  therefore the obvious thing to fake.

  `scripts/test-upstream-e2e.mjs` builds a fork in a throwaway repository, writes
  a real registry and review register into it, and runs the actual checker as a
  subprocess: seven scenarios asserting it fails for each bypass and passes for
  the cases that are legitimate, including a retirement tracked across four
  review windows. Both regressions were confirmed by putting the old code back
  and watching the matching test fail. 27 tests in total.

---

## 26.37.19 — 2026-09-12

### Internal
- **The version scheme lost two digits, because Windows cannot package the
  other two.** The first real release built twenty artefacts for macOS and Linux
  and failed on both Windows jobs, four retries each, with:

  ```
  failed to bundle project: `app version major number cannot be greater than 255`
  ```

  `26.37.19` was `2026.37.19`, and 2026 is the major number. Windows installers
  cap it at 255. So `yyyy.isoWeek.release` could never have produced a Windows
  build - on the platform Argentum is developed and used on - and nothing short
  of cutting a real release would have said so, because every other platform
  packages it without complaint.

  The scheme is now `yy.isoWeek.release`. It says the same thing, `26` holds
  until the year 2255, and the alternatives were worse: a separate Windows-only
  version means two numbers to keep in step, and abandoning calendar versioning
  throws away a decision made deliberately.

  Every past version was renumbered to match. Safe, because none of them were
  ever published - and necessary, because the in-app update check compares
  version numbers, so a history left at `2026.x` would make every future release
  look older than the past and the check would never fire again.

  The failed release and its tag were deleted rather than left as a half-built
  first impression.

- **Argentum is published.** The repository goes to GitHub as its own project
  rather than a GitHub-level fork of RapidRAW: own name, own issues, no "forked
  from" banner. The debt is stated where it belongs — the README's first
  paragraph, the AGPL-3.0 licence inherited unchanged, and the "Built on" group
  in `src/argentum/credits.ts`, which still names Timon Käch first.

- **Personal data removed from the source and from the history.** Publishing a
  repository publishes every version of every file it has ever held, so editing
  the current copy is not enough:

  | What | Where it was | What replaced it |
  |---|---|---|
  | A work email address | the author field of 87 commits | the GitHub noreply address |
  | An employer's name | a backup path, in four files | the bare service name |
  | An account name | a home directory, in seven files | a neutral placeholder |
  | Working rules | `CLAUDE.md`, tracked | untracked, kept locally |
  | Machine setup | `setup.ps1`, tracked | untracked, kept locally |

  The table describes rather than quotes on purpose. This file is rewritten by
  the same pass, so a literal here would be replaced along with the real ones
  and the row would end up saying that a thing was replaced by itself. It did,
  on the first attempt.

- **The fork point had to be rebuilt, and this is the note for the next person
  who tries this.** Rewriting history renumbers every commit it touches. The
  intent was to touch only Argentum's, leaving RapidRAW's hashes alone so the
  shared ancestry survived — and that is not possible here, for two reasons
  found the hard way.

  This clone is **shallow**, so its history has no single root: the shallow
  boundary makes several, and a rewrite renumbers across all of them. And the
  rewrite also renumbers the *remote-tracking* ref, so `git merge-base HEAD
  upstream/main` answers confidently with a commit that exists only locally.
  The first run looked like it had worked. It had severed the fork: no common
  ancestor with the real RapidRAW, and every future upstream merge a whole-tree
  conflict.

  What made this survivable was a full mirror clone taken before the first
  rewrite, and checking `git merge-base` against the real upstream tip rather
  than the local ref. The repair is two steps: fetch the full history so the
  shallow boundary stops inventing roots, then record `97fada3` — the upstream
  commit Argentum had actually merged — as a second parent with `git merge -s
  ours`, which keeps our tree byte for byte. That is truthful rather than a
  trick: everything up to `97fada3` is already in this tree. The eleven upstream
  commits made since are still unmerged and still arrive on the next
  `git merge upstream/main`.

- **Test fixtures read their paths from the environment.** The colour-comparison
  and MakerNote tests pointed at one photo library on one disk. They now take
  `AG_RAW_ROOT`, `AG_COMPARE`, `AG_CANON_SAMPLE` and `AG_CANON_DIR`, so the
  ignored tests still run for whoever has the files and the repository carries
  nobody's folder layout. `mod fixtures` in `colour_compare.rs` documents them.

- **The splash points at Argentum.** It asked RapidRAW's releases what the
  newest version was and compared it against ours — different projects,
  different version schemes, so it could announce an update that does not exist
  for this app and then offer an installer that replaces it with a different
  one. Three URLs in their `MainLibrary.tsx` now name Argentum: the releases API
  the check reads, the download it opens, and the contribute link. Written
  inline rather than imported from `src/argentum/`, because that file has no
  anchor and a link is not a reason to give it one.

- **`package.json` names Argentum's author.** It said `Timon Käch`, inherited
  from RapidRAW, which meant every build blamed him for our bugs. The credit for
  his work is not diminished by this; an authorship field is about who to report
  a crash to.

  `Cargo.toml` keeps his name, and that is the mergeability rule working rather
  than an oversight: the same edit there took the file to 9 added lines against
  a budget of 8, and the budget is not raised. One line of vanity is not worth
  the room a real change will need.

- **README rewritten for a new reader.** The machine-layout and
  backup sections described one disk and meant nothing to anyone else.
  In their place a `Known limitations` section says plainly that the screen
  conversion is Windows-only and that the macOS and Linux builds are untested —
  the same wording as `knownIssues.ts`, so the app and the repository do not
  disagree.

- **The repository has a front page, and a credits file.** The README was written
  for one reader who already knew everything. It now says what Argentum is, which
  platforms it is tested on, where to get a build, what it adds over RapidRAW, and
  where the app keeps its files.

  Two things in it were simply wrong and are corrected: it described the app data
  as living in one configurable folder chosen in Settings, which is the roadmap's
  portable install and not what the code does — the real location is the operating
  system's application-data directory under `co.argentum.editor`, and there is no
  setting for it. And it presented the Windows build toolchain as the way to run
  Argentum, when an installer needs none of it.

  `CREDITS.md` is new. The app carries two lists — Argentum's own in
  `src/argentum/credits.ts` and RapidRAW's inherited Special Thanks — and neither
  is visible to someone reading the repository. It merges both, states what was
  taken from each project rather than only naming it, and records two decisions:
  darktable's sigmoid curve is credited even though nothing calls it, because the
  code ships either way; and RapidRAW's closing thank-you to his users is left out,
  because it is a message rather than an attribution.

- **The roadmap said three shipped things were unfinished.** Highlight recovery
  was marked in progress, the clipping preview not started, and capture-time
  sorting outstanding - all three had shipped, the last of them in
  `useSortedLibrary.ts` before any of this. A roadmap that disagrees with the
  changelog makes a reader doubt both, so the statuses are corrected and the
  entry for capture-time sorting now describes what the code does.

  Also removed from it: a pointer to two decision records in a private notebook,
  which a reader of the public repository cannot open.

- **CI was red on the day the repository went public, and every warning was
  ours.** `cargo clippy -D warnings` fails the build on any lint, and thirty
  fired - all thirty inside `src/mods/`, none in a file of upstream's. That is
  the architecture working: the code being judged is the code we wrote.

  Most were mechanical and `clippy --fix` took them: floats carrying more digits
  than an `f32` holds, `chunks_exact` with a constant size where `as_chunks`
  says it better, `repeat().take()` where `repeat_n` exists, a `min`/`max` pair
  that is `clamp`, a `trim()` before `split_whitespace` which already trims.

  Three needed a decision, and one of those decisions was wrong first time:

  | | |
  |---|---|
  | `conversion_for_window` | Deleted. Superseded by `shader_rows_for_main_window`, and only a test still called it - a test whose real assertion, that a nonsense window handle does not crash the renderer, survives without it |
  | `forget` | **Kept**, gated to tests. It was called by six of them; "never used" was the lint reading the library build, not the truth. Deleting it broke the test build immediately |
  | `IDENTITY` | Kept, gated to tests. `SHADER_IDENTITY` is what the shader takes; this is now the fixture the test uses to check the two agree |

  Formatting is now checked on `src/mods/` rather than the whole crate, with the
  reason written into `lint.yml`: upstream's files fail `rustfmt`, and fixing
  that would spend budget meant for real changes on whitespace.

- **Building every platform on every push is now manual.** `ci.yml` ran the full
  matrix - twelve builds producing installers - on every push to `main`. Pushes
  are many and releases are rare, so a documentation fix or a chore did the same
  work as a release, and five pushes in an afternoon queued sixty-five jobs that
  stacked faster than they cleared.

  It is `workflow_dispatch` now: runnable by hand from the Actions tab when a
  build needs proving between releases, and otherwise silent. Nothing is lost -
  `release.yml` still fans out across every platform when a release is created,
  which is where installers are actually wanted, and `lint.yml` still runs on
  every push, which is where fast feedback belongs.

  The backlog was cancelled rather than left to drain.

- **The Android build is dropped, and the earlier explanation for it was wrong.**
  The first diagnosis blamed a `.gitignore` line for untracking upstream's
  Android project. That was real and worth fixing on its own, but it was not why
  the job failed, and the job failed again after it. The actual message:

  ```
  Project directory .../gen/android/app/src/main/java/co/argentum/editor
  does not exist. Did you update the bundle identifier in tauri.conf.json?
  ```

  The Android project is laid out for *RapidRAW's* identity all the way through -
  `io.github.CyberTimon.RapidRAW` as the package path, the gradle `namespace` and
  the `applicationId`. Argentum changed its identifier to `co.argentum.editor`,
  and Tauri looks for a Java package matching it.

  Making it build means rewriting those three things inside upstream's files and
  keeping them rewritten, so every Android change he makes conflicts with ours
  forever - for a platform Argentum does not ship, cannot test, and whose pull
  requests it has already declined. That is the divergence the whole architecture
  exists to prevent, spent on the one platform with nothing to gain.

  So the job is removed from all three workflows. The Android project itself
  stays tracked, byte-for-byte his, so a future upstream merge still receives his
  changes to it and nothing has to be un-deleted first.

- **One line of `.gitignore` had silently untracked upstream's Android project.**
  The Android CI job failed with `could not find Cargo.toml`, which reads like a
  broken workflow and was not: 42 files that RapidRAW tracks under
  `src-tauri/gen/android` were not in this repository at all.

  Argentum had added `src-tauri/gen/` to ignore the generated Tauri schemas.
  Upstream already handled that further down, with `src-tauri/gen/*` followed by
  `!src-tauri/gen/android/` - and **git cannot re-include a file whose parent
  directory is excluded**, so our line killed their negation. Nothing warned:
  the files simply stopped being tracked, and the only symptom was a CI job
  failing on a platform nobody was looking at.

  Our line is gone and upstream's pair does the job, with a comment above it
  saying why the obvious-looking rule must not come back. The Android project is
  restored from `upstream/main`, so those 42 files are byte-for-byte his.

  Argentum does not target Android and rejected the Android-specific pull
  requests. That is a reason not to *work* on it, not a reason to break a build
  upstream maintains for free.

- **Removed a stray file named `60%`**, a zero-byte artefact of a shell redirect
  that had been committed by accident.

---

## 26.37.18 — 2026-09-12

### Measured
- **Three apps, one file, three different pictures — and now three answers.**

  An export looked faded in Windows Photos, richer in GIMP, and different
  again in Argentum. Embedding an sRGB profile in a copy changed nothing in
  either viewer, so the missing tag was not the cause.

  Measured with a patch chart rather than a photograph: eight flat colours of
  known sRGB value, screenshotted out of each app. A screenshot holds what was
  handed to the panel, so a patch that comes back unchanged means the app
  converted nothing, and one that comes back different says exactly what it did.

  ```
                     file     Windows Photos   GIMP
    red         255,  0,  0     219, 54, 40    255,  0,  0
    green         0,255,  0     132,249, 80      0,255,  0
    blue          0,  0,255      49, 32,241      0,  0,255
    skin        224,172,140     208,170,142    224,172,140
  ```

  Windows Photos converts, and it converts with `UX3405CA_…_CMDEF.icm` — the
  profile `GetICMProfileW` returns for this monitor, and the one Argentum reads.
  Predicted against measured agrees within a few levels on every patch. The
  *other* profile listed for this display, `CalibratedDisplayProfile-1.icc`,
  predicts red as 255,3,2 and is not what anything uses.

  GIMP converts nothing. Not one patch moved. Its own shipped defaults say why:

  ```
    (mode display)                   colour management on
    (display-profile-from-gdk no)    never ask the system for the monitor profile
  ```

  No display profile set and told not to fetch one, so it manages colour towards
  nothing and passes sRGB numbers to a wide-gamut panel. That is the same fault
  Argentum's native preview had, and it is why GIMP looks richest.

  So the ordering is: Photos converts, Argentum converts, GIMP does not. GIMP is
  the outlier.

- **And the native surface converts, measured rather than reasoned.** The same
  chart, opened in Argentum with the native renderer live, screenshotted off the
  panel:

  ```
                  Argentum    predicted    Windows Photos
    red         222, 51, 36  222, 51, 36    219, 54, 40
    green       134,250, 80  134,250, 80    132,249, 80
    blue         44, 26,244   44, 26,244     49, 32,241
    skin        211,174,145  211,174,145    208,170,142
  ```

  Exact against its own prediction on every channel of every patch, so the
  conversion reaches the screen. Within three levels of Windows Photos, the
  residual being their tone curves against our plain sRGB curve — a difference
  visible in a table and not on a photograph.

  This took the window in front: the native surface composites behind the
  webview, so nothing that captures a window can see it. Worth knowing before
  the next time something needs measuring on that path.

### Fixed
- **A profile that failed to read once stayed failed for the session.**
  `mods/display_monitor.rs` keys its cache on the monitor, the profile path and
  the file's write time, and re-checks a second later. That covers a profile
  being reassigned or recalibrated. It did not cover the read itself failing —
  the file locked while calibration software rewrote it, a drive that had not
  woken up — because the identity that came back was cached against a path and
  a write time that were *unchanged* afterwards. Every later check matched,
  updated the clock, and handed back the identity again. Nothing about the file
  ever changes to unstick it, and the user has no way to ask.

  A resolution now records whether the profile was actually read, and only a
  real answer may be kept on the strength of an unchanged file. A failure is
  retried on the next check. An sRGB screen still counts as a real answer, so
  it is not re-read every second.

### Where this works, and where it does not

| | Converted? | Why |
|---|---|---|
| Windows 10 / 11 | yes | `GetICMProfileW` on a device context for the monitor the window is on |
| macOS, Linux | **no** | `profile_for_window` returns `None` there. Both have their own way to ask; writing them blind would be three implementations with one tested. Presents unconverted, exactly as before the feature |
| Matrix profile (`rXYZ`/`gXYZ`/`bXYZ`) | yes | The three colourant tags are read as `XYZType` s15Fixed16 and inverted. v2 and v4 alike — the tags are the same shape in both |
| LUT-only profile (`A2B0` and no colourants) | **no** | Nothing to invert, so `None`, so unconverted. Rare on displays, normal on printers |
| Broken or truncated profile | no | Refused rather than guessed at: header shorter than 132 bytes, more than 256 tags, primaries that do not invert |
| Profile tone curves (`rTRC`, `vcgt`) | read and ignored | Measured: applying them was a *worse* match to the rest of Windows than the primaries with a plain sRGB curve. This is the residual three levels against Windows Photos |

Remaining limits, all deliberate:

- **Only the main window's screen.** One window, one conversion.
- **A change takes up to three seconds to show** — a one-second cache and a
  two-second poll. There is a message Windows broadcasts for this, and receiving
  it means a window procedure of our own inside somebody else's application.
- **Exports carry no profile and no conversion.** Correct: an export is sRGB
  data for another program, not pixels for this screen. Tagging them with sRGB is
  a separate question and is on the roadmap conversation, not done.
- **One cache entry.** Dragging between two profiled monitors re-reads the
  profile on each move rather than keeping both. A file read per drag.

- **The two views agree, measured.** The whole feature was found by the crop view
  and the normal view of one photo disagreeing: the crop view goes out as a JPEG
  in an `<img>`, which WebView2 colour-manages, and the native surface did not.
  So the acceptance test is that they now agree. The same unedited frame, no
  crop, screenshotted in both views off the panel:

  ```
                  normal         crop view      delta
    skin (arm)   136, 95, 73    136, 94, 73    -0.4, -0.4, -0.2
    shirt         67, 55, 53     66, 55, 53    -0.5, -0.3, -0.4
    denim         63, 70, 85     63, 70, 84    -0.2, -0.3, -0.2
    grass         78, 85, 66     78, 85, 66    -0.2, -0.2, -0.4
    wall          46, 46, 23     46, 46, 22    -0.5, -0.5, -0.4
  ```

  Half a level out of 255, which is the audit's own figure for agreement — it
  measured 0.5 with the conversion and 3.5 without. The residual is the crop
  preview being a quality-80 JPEG, not a colour difference. Feature closed.

  The caching moved into `rows_now`, which takes the clock and both lookups as
  arguments, because the case is three things a test cannot stage: a monitor, a
  profile Windows assigned to it, and a file that reads one moment and not the
  next. `a_read_that_fails_once_recovers_with_the_file_unchanged` fails against
  the previous version and passes against this one.

---

## 26.37.17 — 2026-09-11

The preview had been showing every photo more saturated than it was, on this
screen, since before any of the colour work started.

### Fixed
- **Display colour management** — `mods/display_profile.rs`,
  `mods/display_monitor.rs`, `shaders/ag_display.wgsl`. The pipeline produces
  sRGB and the native preview handed those numbers to the panel untouched:
  `gpu_processing.rs` asks for a non-sRGB swapchain and `display.wgsl` returned
  what it sampled. Right only if the panel is sRGB. On a wide-gamut display the
  same numbers drive more saturated primaries.

  Nothing on screen said so, because nothing sat beside it — except the crop
  view, which goes out as a JPEG through WebView2 and *is* colour-managed. The
  two disagreed, and an audit measured the gap as exactly this monitor's gamut
  conversion: 0.5 of 255 with it, 3.5 without.

  Now the ICC profile of whichever monitor the window is on is read at runtime,
  the conversion derived from its colourants, and applied in linear light before
  presenting. Three confirmations: the derivation agrees with the audit's own
  matrix to 0.0003, the lookup returns the file the audit named, and the shader
  compiles under naga in a test.

  It follows the window rather than the machine. Moving to another screen is
  caught by the window's own move event, because the frontend only sends a
  transform when *its* idea of one changes and that does not include which
  monitor. A profile reassigned or recalibrated under a window that never moves
  is caught by a check every two seconds, because an idle photo has no frame to
  notice on. Both found by audit, neither reachable by the tests that existed.

  **What it is not:** a full ICC transform. The tone curves are read and ignored
  — matching what the rest of the system appears to do for this class of profile
  measured better than applying them. Matrix-shaped profiles with an sRGB curve
  are what this is measured against; anything else is untested.

### Added
- **Highlight recovery** — `mods/highlights.rs`. Rebuilds a clipped channel from
  the two that survived, using the colour of the photo's own bright pixels
  rather than the camera's white balance, which is wrong exactly where it
  matters. On by default with a switch in the Color panel; a photo with nothing
  clipped comes out bit for bit unchanged.

- **The clipping warning steps through the channels.** Off, L, R, G, B. And Ctrl
  while dragging Whites or Blacks empties the picture to show only what is about
  to go, which is how a white point is actually set — the difference between 250
  and 255 is nothing to look at on a photograph.

### Measured
- Highlight recovery does almost nothing on the test photos, and that is the honest
  result. sRAW cannot be recovered at all: the format keeps one brightness for
  all three channels, so when it saturates they all go. On full RAW there is too
  little clipped — 0.05% of a frame on average — and what does clip is blown in
  every channel at once.

### Changed
- Skin tones added to the roadmap.

---

## 26.37.16 — 2026-09-10

### Added
- **The clipping warning steps through the channels** — `mods/clipping.rs`,
  `argentum/…`, `shaders/modules.wgsl`. The button cycles off, L, R, G, B and
  shows the letter. Red is a blown highlight and blue is a crushed shadow in
  every mode; only the channel being watched changes.

  That is the question the single warning could not answer. A highlight where
  only green has gone still holds two channels of real data; one where all three
  have gone holds nothing, and no editing brings it back. Stepping through tells
  them apart.

  The first version colour-coded all three channels into one view. It answered
  the same question in one look, and it was misread within seconds — because red
  already means *blown highlight*, and there it would also have meant *the red
  channel*. Two meanings on one button. Stepping through the channels was the
  alternative, and is what shipped.

  The mode rides in their existing `showClipping` field. Their button only asks
  whether it is truthy, so a number works without their code knowing modes
  exist — and a new key in the saved adjustments is part of the thumbnail cache
  hash, so adding one would rebuild the whole library once for nothing. Sidecars
  holding `true`/`false` still mean on and off.

  The tooltip names the channel, and the letter carries a `!`, because the
  waveform's own channel selector sits beside it showing a bare `L`.

- **Highlight recovery, written but not proven** — `mods/highlights.rs`. Reads
  the highlight colour out of the photo's own bright unclipped pixels, then
  rebuilds clipped channels from the ones that survived. Runs from the decode
  anchor. A pixel with nothing clipped comes back untouched, so a photo with no
  blown highlights decodes exactly as before.

  It does nothing useful on Canon sRAW, and cannot — see **Measured**. Still
  unproven on full RAW, which is the case it was written for.

### Measured
- **How much of a real photo is clipped.** Written before the recovery rather
  than after it, because camera profiles were built on reasoning that one
  measurement afterwards demolished.

  ```
    2026-09-06   53 photos    mean 0.05%   worst 0.12%
    2023-06-25  217 photos    mean 0.08%   worst 2.6%
    2026-06-06  126 photos    mean 2.03%   worst 45.5%
  ```

  The third folder turned up later. It is 25x the others and is what any recovery has
  to be judged on.

- **Highlight recovery cannot work on Canon sRAW.** Not a limit of the method —
  a property of the format.

  On the worst frame, green clips across 45% of the picture while red and blue
  never reach their own ceilings. That looks like the ideal case. It is not:
  inside the blown region red varies by 0.03% of its mean and blue by 0.02%.
  Flat. Red and blue say the true brightness is 1.00–1.01x where green stopped,
  for 100.0% of 2.4 million clipped pixels.

  rawler's decoder says why. In the 5D Mark II sRAW path, `r`, `g` and `b` are
  each built from the same `y`. The format stores one brightness plus colour, so
  when that brightness saturates all three channels saturate together. There is
  no per-channel headroom for anyone to exploit — darktable can inpaint
  plausible detail from neighbours, but it cannot recover what the file does not
  hold.

### Fixed
- **The mergeability detector could not see half its own subject.** It matched
  `ag_stage_` in their WGSL, so a call to any other `ag_` function was invisible.
  Found by walking through the hole while adding one. It matches any `ag_…(`
  call now, and the anchor counts for `shader.wgsl` and `image_processing.rs`
  were understated and are now declared correctly.

### Changed
- **`ag_stage_display` is wired up.** It was written empty and held open so the
  first display-referred tool would not have to touch their file. The clipping
  view is that tool: one line in their shader, replacing the ten it had. The
  next display-referred tool costs nothing.

---

## 26.37.15 — 2026-09-10

### Removed
- **"Colour is close to darktable, not equal to it"** from the known issues.
  It said camera profiles were the next step in closing the 4–5% gap. They are
  not and never were: darktable renders through the same Adobe matrix rawler
  carries, so that measurement scores agreement with Adobe rather than accuracy,
  and profiles moved it the other way. Listing a gap as a fault while naming the
  wrong cure is worse than not listing it.

  The gap is still real and still unexplained. It belongs in a measurement, not
  in a promise to the user.

---

## 26.37.14 — 2026-09-10

### Fixed
- **sRAW thumbnails failed in dev builds** — `src-tauri/Cargo.toml`, explained in
  `mods/sraw_levels.rs`. The library showed placeholders and the log had
  `PANIC! … pixarray.rs:119 - assertion failed: self.initialized`.

  rawler's CR2 decoder can be asked for a *dummy* image: allocated, never
  filled, so a caller can read its dimensions without paying for a decode.
  RapidRAW asks for one to size thumbnails
  (`raw_processing::get_fast_demosaic_scale_factor`). For sRAW the decoder hands
  that uninitialised buffer to `convert_to_rgb` anyway, and `pixels_mut()`
  asserts on exactly that.

  Release builds never saw it — `debug_assert!` is compiled out — so this was a
  dev-only failure that looked like a broken library.

  Dependencies in this project are already built as release code
  (`[profile.dev.package."*"] opt-level = 3`); asserting inside them contradicts
  that, so `debug-assertions = false` now sits beside it. That silences a bug in
  rawler rather than fixing it, which is the honest description: the bug is
  theirs, the dimensions it returns are correct, and the alternative is patching
  their decoder inside a fork of a fork.

### Notes
- The empty library that led here was mostly not this. Thumbnail hashes cover
  the photo's adjustments, and `cameraProfile` joined the defaults in
  `26.37.12`, so every thumbnail regenerates once on first sight of a folder —
  134 were written while this was being looked into. Only the sRAW frames stayed
  empty.

- The rawler bug is worth reporting upstream: `decoders/cr2.rs` calls
  `pixels_mut()` on lines 167 and 241 without checking `dummy`.

---

## 26.37.13 — 2026-09-10

Two things that were wrong in the same way: a message that named the URL and
not the fault, and a label cut short with no way to see the rest.

### Fixed
- **"Find one" could not reach GitHub** — `mods/profiles_online.rs`. It reported
  "error sending request for url (…)", which is the whole of reqwest's message
  for any transport failure: a DNS failure, a refused connection, a proxy, an
  expired certificate and a timeout all print that same sentence. The cause is
  one level down in `source()`, and hyper puts the useful part one below that.
  Walking the chain turned it into "peer closed connection without sending TLS
  close_notify", which is a different problem and points somewhere.

  With that visible: every request to api.github.com failed after about ten
  seconds, four times out of four, while `curl` fetched the same URL in under
  half a second. Not the network and not the certificate — that build of curl
  cannot do HTTP/2 and so never offers it, while reqwest offers it in the
  handshake. Something between this machine and GitHub agrees to HTTP/2 and then
  abandons the connection.

  So a *transport* failure — not a 404 or a rate limit, which are perfectly good
  responses — is retried once on a client that cannot offer HTTP/2, and once
  that has happened HTTP/2 is not offered again for the session. HTTP/2 is what
  inspection proxies and older firewalls mishandle most, on every platform, and
  HTTP/1.1 is understood by everything; this is one small request either way.

  Verified against the real listing and a real download, both of which had been
  failing consistently and now succeed.

### Added
- **Full text on hover for anything the layout cut short** —
  `argentum/useTruncatedTooltips.ts`. A library card is narrower than most file
  names, so what you see is "2026-09-06_Canon EOS 5D Mark II…" and the part that
  tells one frame from another is the part that got cut.

  Not a tooltip on the file name: that costs a line in a file of theirs, and
  next week the folder path costs another. Their `GlobalTooltip` already shows a
  tooltip for any element carrying `data-tooltip`; it simply has no way to know
  an element is clipped, because that is a fact about layout and only true at
  the moment you point at it. So this fills it in from the capture phase, before
  their listener on `document` runs — ask the browser whether the text is
  actually ellipsised, write the full text into `data-tooltip`, and their
  tooltip does the rest.

  Every clipped label in the app gets it at once, including ones that do not
  exist yet. It never overrides a tooltip written on purpose, and it fires only
  on genuinely ellipsised text rather than on anything that merely overflows.

  Not exercised in the running app — verified by build and by the DOM contract
  it depends on.

### Changed
- **"Find one" is hidden once RawTherapee's own file for that body is here.**
  They publish exactly one profile per camera, so the button had nothing left to
  fetch and would have saved the same bytes beside themselves as a numbered
  duplicate. The test is on the file *name*, which is what the online search
  matches on, so an imported calibration or a hand-made profile does not answer
  the offer — a camera with one borrowed profile can still fetch the real one.

- **The roadmap shows finished work last, each stamped with its release** —
  `argentum/roadmap.ts`, `docs/ROADMAP.md`. A roadmap that deletes what it
  delivered reads as though nothing has been delivered; the interesting half is
  still the part that has not happened. The sort happens on export, so marking
  something done is one word changed and nothing moved.

  Camera profiles are marked done rather than removed. The docs row keeps the
  reason that was given for building them and says plainly that it was wrong: it
  claimed they would close the remaining 4.2% against darktable, and they cannot,
  because darktable renders through the same Adobe matrix rawler already carries.

### Measured
- The one outlier in the ten-photo set is
  `2026-09-06_Canon EOS 5D Mark II_104-6382` — R/G +8.9%, B/G −23.1%, brightness
  91%. It carries a darktable sidecar with five `temperature` and four
  `channelmixerrgb` entries, so the reference was rendered with a hand-set white
  balance. The three frames either side of it, from the same shoot and with no
  sidecar, match us to 0.0%. Not a decoder fault; the yardstick was edited.

### Internal
- The in-memory DCP used by tests takes a camera name, so `profiles` can build
  profiles for two different bodies. Its NUL terminator is appended as a byte
  rather than written as an escape — a literal NUL had already got into the file
  once, which is easy to do and impossible to see. Same class of bug as the
  literal backspaces in `check-mergeability.mjs`.

---

## 26.37.12 — 2026-09-10

Camera profiles. The last piece of the colour work the fork was started for,
and the one that taught the most by not working.

### Added
- **Camera profiles** — `mods/dcp.rs`, `profiles.rs`, `profile_matrix.rs`,
  `profile_correction.rs`. A `.dcp` describes how one camera body renders
  colour, measured rather than published. Read, matched to the camera, chosen
  per photo, applied on the GPU.

  Argentum ships none and cannot: the free collections are published with each
  author's individual permission, not a licence that lets anyone else
  redistribute them. So it fetches one on request from RawTherapee — the file
  going from the project that published it to the user's machine, which is what
  a package manager does — or imports one you already have. That request happens
  on a click and never on its own.

- **My Gear**, a settings tab of its own: the cameras you shoot with and the
  profiles you keep for each. Both lists fill themselves — every photo records
  its body, and a detected lens is added to My Lenses. Lenses moved here out of
  General, which was too broad to be a home for anything.

- **16-bit TIFF export** to the roadmap. Export writes 8 bits a channel today,
  which discards most of what a RAW holds.

### Changed
- **The profile is applied per frame, not at decode.** This was the whole
  lesson. Applying it during the decode is the obvious place and it is the
  wrong one: every other adjustment in this app is applied on the GPU, so there
  is no notion of a setting that needs the file read again. Four attempts to add
  one each broke something else — a black flash on every switch, a debounced
  save racing the choice and reverting it, a preview worker finding no image
  because the decode had cleared it, and a picture stuck blue because the stale
  writer kept winning. None of those were colour bugs.

  darktable applies the input profile as a pixelpipe module and RawTherapee
  applies DCP in its processing pipeline. Per frame is the ordinary
  arrangement; the original was the oddity.

  Identity when no profile is chosen, in the literal sense — the matrix is the
  identity and the shader multiplies by it, so every existing edit renders
  exactly as before.

- **Camera profiles are off the roadmap** — `src/argentum/roadmap.ts` and
  `docs/ROADMAP.md`. Marked done rather than deleted, so the app's roadmap still
  shows what the colour work has covered. The docs row keeps the reason that was
  given for building it and says plainly that it was wrong: it claimed profiles
  would close the gap against darktable, and they cannot, because darktable
  renders through the same Adobe matrix. See **Measured** below.

### Measured
- A camera profile is a small correction, not a new look:

  ```
                       mean      99th    worst
    real profile       2.3       10       18     of 255 levels
    a deliberately
    broken one         8.4       53      104
  ```

  The second was written on purpose — red and blue swapped, white left alone —
  because "is it even applied?" is unanswerable while the honest answer is
  "yes, by two levels".

- Against darktable, a profile scores *worse*: R/G off 4.2% without, 10.0% with.
  That is expected and says the yardstick is wrong rather than the profile:
  darktable renders with Adobe's published matrix, the same one rawler carries,
  so "closer to darktable" measures agreement with Adobe. Only a colour target
  shot on the actual body could say which is more accurate.

  So camera profiles do not close the remaining 4.2%, and were never going to.
  The roadmap said they would; that reasoning was mine and it did not survive
  contact.

### Fixed
- Profile matching, twice. rawler reports the model alone — "EOS 5D Mark II" —
  while a profile is named for the whole camera, so "Find one" reported that a
  profile it was looking straight at did not exist. The second fix depended on a
  maker that older gear lists do not have; the third reading strips the maker off
  the profile's own name and depends on nothing.
- Importing a profile no longer overwrites a different one that shares a file
  name — two people's calibrations of the same body are both called the same
  thing.
- The RawTherapee listing URL was a redirect; that repository was renamed.

---

## 26.37.11 — 2026-09-10

Housekeeping, and the architecture work that makes the rest of it cheap.

### Added
- **An About tab**, one tab of theirs with five sections of ours: About,
  Credits, Roadmap, Known issues, Releases. Two tabs were tried first and did
  not fit — their settings header has a fixed width and the fifth rendered
  clipped, as "Chang…". Their layout is not ours to rebuild, so this stops
  asking it for more room: one empty div in `SettingsPanel.tsx`, our own
  switcher inside it, and a sixth section would cost nothing.

  The acknowledgements used to sit at the bottom of the General tab, under the
  tag-clearing controls, reading as RapidRAW's own credits — wrong in both
  directions now. Only RapidRAW and darktable are named. The models and
  libraries that came with RapidRAW are RapidRAW's to credit and it does;
  repeating them under Argentum's name would be taking credit for assembling
  something we inherited. Their strings for it are restored to upstream text,
  which removed 13 lines of divergence rather than adding any.

- **Release notes people will read**, `src/argentum/releases.ts`. Rendering
  this file in the app was built, then deleted. It is an engineering record —
  file paths, module names, mergeability budgets, "removed the Ko-Fi donate
  link" — and none of that answers the only question a user has, which is
  whether their photos will look different. Filtering it did not work either:
  every pass left more of it behind, because the split is not structural and a
  single sentence can carry both. Two audiences, two documents.

- **A current known-issues list**, `src/argentum/knownIssues.ts`. The one in
  `26.37.1` still said lens auto-detection was broken long after `26.37.6`
  fixed it. A stale warning is worse than none, because it is trusted and the
  reader stops looking. The rule that comes with the file: an entry is deleted
  in the same commit as its fix.

- **Mergeability stated in the app**, not just enforced in the build. Sixteen
  connection points across twelve of RapidRAW's files, and the build fails if a
  feature adds one. That is the difference between a fork that keeps receiving
  upstream's work and one that quietly stops, and it is worth a user knowing.

### Changed
- **Every per-feature cost into their files is now zero.** A budget answers how
  much of their code we have touched; it does not answer what feature number one
  hundred costs, which is the question that decides whether the fork survives.
  Measured before this: a command cost a line of `lib.rs`, a shader tool a line
  of `shader.wgsl`, a UI string thirteen lines across their locale files.

  | | before | now |
  |---|---|---|
  | Tauri command | 1 line | 0 — a match arm in `mods/dispatch.rs` |
  | Shader tool | 1 line | 0 — inside `ag_stage_scene_linear` |
  | Decode fix | 1 line | 0 — a step in `mods/decode.rs` |
  | UI string | 13 lines | 0 — our own i18next namespace |
  | UI control | 3–4 lines | 0 — a portal into an existing marker |

  `check-mergeability.mjs` enforces it: it separates a hook — their code calling
  ours — from the one-time rebrand, and fails the build when a file gains one,
  naming the anchor and what to do instead. Verified by trying both, and writing
  it exposed a real bug in the checker itself: literal backspace bytes where
  `` was meant, which had been hiding two undeclared anchors.

- **The changelog is no longer personal.** Names, a home directory, file-sync
  arrangements and three `See DEC-nn` pointers into a private notebook are out.
  `### Internal` now marks build and repository housekeeping, which is real
  history and still not something a user has any use for.

### Removed
- **The Ko-Fi donate link** from the splash. It funds RapidRAW, which Argentum
  is not, and asking for money on someone else's behalf from a fork's welcome
  screen is the wrong place for it. The link to contribute to RapidRAW stays.

---

## 26.37.10 — 2026-09-09

The green cast and the crushed shadows were the same bug, and it was neither
white balance nor the colour matrix. The affected frames were shot as sRAW,
and sRAW is not sensor data.

Three releases went unrecorded while this was being chased — `26.37.7`
(D50/D65 matrix correction), `26.37.8` (darktable's sigmoid as the tone
curve) and `26.37.9` (reverting it). Both of those attempts are now gone.
They were built against a single frame and were compensating for the bug
below.

### Fixed
- **Canon sRAW / mRAW black and white levels** — `mods/sraw_levels.rs`. These
  formats do not store sensor data. They store luma and chroma, already
  black-subtracted and already white-balanced by the camera. rawler converts
  that back to RGB correctly and then treats the result as sensor data: it
  subtracts the sensor black level (1023 on a 5D Mark II) a second time, and
  takes the white level from its camera table rather than from the file.

  Red sits at roughly half of green at that point, so one subtraction takes
  ~18% off red and ~8% off green. White balance scales the gap up and the
  camera matrix amplifies it again — the cast. The darkest values are 100–300
  counts, so the same subtraction sends them below zero — the crushed shadows.
  On a backlit frame that was 40% of the picture, black before any tool could
  reach it.

  rawspeed, which darktable uses, is explicit about this in
  `Cr2Decoder::decodeMetaDataInternal`: for sRAW the black level is zero and
  the white point is the file's specular white shifted up two bits.

  Keyed on the format, not the camera — three channels out of a Canon decoder.
  The white level is read from the file's own ColorData using the version
  table rawspeed and rawler both carry, which covers every body that shoots
  sRAW. No camera is named anywhere in it.

  Measured linear against darktable at the same stage, one file:

  ```
                     R/G     B/G   brightness
    darktable       0.97    1.03      100%
    before          0.53    0.80       72%
    after           1.00    1.06      101%
  ```

- **The RGB readout stopped showing anything.** It found the photo by taking
  the largest `<img>` on the page. With the GPU renderer on there is no `<img>`
  for the photo — it is a native surface composited behind the webview — so
  what it actually found was the cached `_medium.jpg` thumbnail, present only
  sometimes. Clear the thumbnail cache and the readout goes silent with no
  error. On the welcome screen the same code would have picked the 2048px
  splash background.

  It now anchors on the overlay `<svg>` that `ImageCanvas` positions over the
  photo: sized in pixels to the drawn image, inside the pan/zoom transform, so
  its bounding box *is* the photo at any zoom. Verified against the running app
  over the devtools protocol rather than by eye — aspect 0.6667 against the
  file's 1872×2808, tracking correctly through a zoom.

- **Stale thumbnails after a decode change** — `mods/cache_version.rs`.
  `compute_thumbnail_cache_hash` covers the photo's path, its mtime and the
  adjustments; nothing about how it was decoded. Correct for RapidRAW, whose
  decode never changes, wrong for us. After the sRAW fix the library kept
  showing the green cast while the editor showed the correction — the same
  photo, two colours, depending on where you looked.

  The cache is now stamped with a pipeline number and cleared when it changes.
  Bump `cache_version::PIPELINE` when anything in `mods/` changes what a photo
  looks like. The version belongs in the hash, which is one line in
  `file_management.rs` — already at 30 of its 30 approved lines — so this does
  the same job from our side rather than raising a budget.

### Removed
- **The D50→D65 camera matrix correction** (`mods/colour_fix.rs`, added in
  `26.37.7`). It closed the gap on the one frame it was built against. With
  the real bug fixed it made nine of ten test photos worse: mean R/G error 6.8%
  with it against 4.2% without. rawler's composition matches dcraw and
  rawspeed's legacy path and was not the error it was taken for.

### Added
- **A linear regression harness** — `colour_compare::linear_across_a_set`. The
  earlier comparisons were of finished renders, where a tone curve reshapes
  channel ratios and mixes "the colour is wrong" with "the curve is different".
  This compares the decoders themselves against `darktable-cli` exports made
  with `workflow=none` in linear Rec709, over ten photos from nine shoots and
  both RAW formats. It is what retired the matrix correction.

  Where that leaves us:

  ```
    10 photos   mean |R/G| off 4.2%   |B/G| off 5.1%   brightness 100%
  ```

  Three of the four full RAWs now match darktable exactly.

### Kept
- The shadow toe from the previous commit (`mods/preview_encode.rs`) stays. It
  now recovers 0.0–0.8% of a frame rather than 10.9% — almost all of that was
  the sRAW bug — but their contrast line does still cross zero, so the clip is
  real and the toe never costs anything.

---

## 26.37.6 — 2026-09-09

Lens auto-detection works. darktable identified a Canon EF 135mm f/2 L
instantly while Argentum asked for it to be picked by hand every time.

### Added
- **Canon MakerNote lens reading** — `mods/makernote_lens.rs`. The lens name is
  in the file; nothing in the chain looked where it lives. `kamadak-exif` reads
  standard EXIF, where Canon does not write `LensModel` on this body, and
  rawler's CR2 decoder looks for that same tag before falling back to a numeric
  id which maps to seven candidates: *"unable to determine which lens to use"*.

  darktable succeeds because exiv2 decodes MakerNotes. Rather than take a C++
  dependency for one string, this parses the block directly — it is a standard
  TIFF IFD. Canon only for now; other makers use different layouts.
  *Verified across a folder: 53 files, 53 lenses, none missing.*
- **Detection runs when a photo loads**, not only when the Auto button is
  clicked — `argentum/useAutoDetectOnLoad.ts`. Nothing had ever triggered it on
  load, so it worked on photos where the mode was toggled and silently did not
  on the rest. That looked random and sent the search after the metadata.
- **Re-read metadata button** in the Camera Details pane. EXIF is cached inside
  a photo's `.agdata` sidecar and in a per-folder JSON keyed on mtime and size —
  neither invalidated when the app changes, only when the photo does. Photos
  edited before this fix kept a frozen empty lens and went on failing beside
  neighbours that worked.
- **Crop-factor-aware lens matching** — `mods/lens_crop.rs`. lensfun holds one
  entry per lens *per body it was calibrated on*: the EF 50mm f/1.4 USM appears
  at `cropfactor 1` and at `1.611`. Their matcher scores on the name alone, so
  both tie and the later one wins — giving *"EF 50mm f/1.4 USM (crop 1.6x)"* on
  a full-frame 5D Mark II. Correction measured over the middle of an APS-C frame
  under-corrects full-frame corners, quietly, where it shows most. Now the
  calibration nearest the camera's own crop factor wins.

### Fixed
- **The lens name was being corrupted.** A TIFF ASCII field holds NUL-*separated*
  strings and Canon packs several in; trimming only the trailing NULs glued the
  next one on, producing `EF 85mm f/1.8 USMUSM`. It looked almost right in the
  metadata pane, which is why this read as a matching problem for so long.
- **Mount and focal length are separated** before matching. Canon writes
  `EF135mm`, lensfun writes `EF 135mm`, and a fuzzy subsequence match on the
  joined form could score an unrelated lens higher.
- `.rrexif` renamed `.agexif`, and the last `.rrdata` reference in `tagging.rs`.
  No `.rr*` anything remains.

### Notes
- The refresh button first called `window.location.reload()`. It refreshed the
  data and threw away the session, returning to the welcome screen. It now
  writes the freshly-read EXIF straight into the store.
- `MetadataPanel.tsx` carries the one anchor we have added to a file of theirs —
  a bare `data-argentum` attribute, one line, because there was nothing stable to
  portal against and matching on translated heading text breaks in 12 locales.

---

## 26.37.5 — 2026-09-09

### Added
- **Render indicator** — a small spinner in the toolbar while the preview is
  still being drawn. RapidRAW's existing spinner is driven by `isViewLoading`,
  which is *opening* a photo, not re-rendering after a slider moves. That
  distinction matters when judging colour: a value read mid-render is a value
  from the previous frame.

  Icon only, no label, and only after 140ms — most renders finish in tens of
  milliseconds and a spinner that flashes on every slider tick is worse than
  none. No changes to their files: the pipeline already emits `wgpu-frame-ready`
  when the native render completes.

### Fixed
- **The readout showed the previous frame's colour.** Set temperature to −100,
  pick a neutral patch with the white balance picker, and the numbers stayed at
  the pre-correction values until the mouse was moved.

  Two causes, both ours. A reading was only ever triggered by mouse movement, so
  nothing refreshed it when the picture changed under a stationary cursor. And
  once a refresh *was* triggered, it was dropped if a read happened to be in
  flight — which is exactly the case after a picker click, since the click's own
  read was still running when the sliders moved.

  Now: a change to the adjustments re-triggers a read with the *new* values, and
  a forced refresh that arrives mid-flight is remembered and re-fired rather than
  discarded.

  Worth noting the shape of this bug — a measuring instrument quietly reporting
  stale data is the same failure as the `_medium.jpg` sampling in `26.37.3`,
  and the same failure the readout exists to catch in the first place.

---

## 26.37.4 — 2026-09-09

White balance is now correct, not just consistent — measured against darktable
on a real file rather than asserted.

### Fixed
- **The adaptation was being done in the wrong colour space.** For a RAW file,
  `shader.wgsl:1639` treats the input texture as already linear — but that
  texture has been through `apply_cpu_default_raw_processing`, gamma 2.38 then a
  1.28 contrast boost. RapidRAW's whole pipeline therefore runs on encoded data
  it treats as linear.

  That costs their three-multiplier white balance nothing, because scaling
  channels is invariant to a curve. It costs ours plenty: an sRGB→XYZ matrix and
  a Bradford cone adaptation are only meaningful on linear data. Meanwhile the
  picker solved the illuminant in properly linearised space (`to_scene_linear`).
  Solve in one space, correct in another, and the two never quite meet.

  `dt_white_balance` now decodes to scene-linear, adapts, and re-encodes so
  every tool after it still sees what it was tuned for. Guarded on `is_raw` —
  a JPEG has already been linearised at the top of `main()` and would otherwise
  be corrected twice.

  **Measured spot-white-balancing a neutral patch:** `191·196·191`
  (3% green) before, `193·196·193` (1.5%, reads neutral) after. darktable on the
  same patch: `135·135·133`.

### Added (tests)
- `a_grey_card_under_any_illuminant_comes_back_neutral` — takes a grey card
  under seven illuminants (tungsten through shade, plus two deliberately off the
  daylight locus), solves the sliders, applies what the shader applies, and
  requires the result to be neutral. Pure arithmetic, no image, no GPU.

  This is what localised the bug. It passed, which proved the model was sound
  and moved the search to the pipeline — where the mismatch actually was.

---

## 26.37.3 — 2026-09-09

Mergeability stops being a budget and becomes an architecture, and colour work
becomes measurable.

### Added
- **One mount point for all Argentum UI.** A single `<Argentum />` tag in
  `App.tsx` renders everything of ours through **portals**, anchored to DOM
  elements upstream already has for its own reasons — `data-bench-id="undo"` is
  theirs, for benchmarking. We add no anchors of our own; that would be the same
  problem with extra steps.

  The linter capped how much of their code we touch, but a cap is not a
  solution: at one or two lines per feature we run out, and six of their files
  had already been edited. Their JSX now does not change again no matter what we
  build. `EditorToolbar.tsx` and `ImageCanvas.tsx` are back to untouched.

  If an anchor disappears in an upstream update the portal renders nothing and
  the app still runs — the right failure, since a missing button beats a merge
  conflict. `useAnchor` keeps watching, so it returns if the element does.
- **RGB readout**, toggled from a pipette in the top toolbar. Shows R, G, B of
  the finished picture under the cursor plus the largest channel gap as a
  percentage; under 2% it reads `neutral`, because sensor noise alone moves the
  channels more than that.

  This is the instrument that was missing. Until now "is the white balance
  correct?" had no answer better than an impression, and every colour module
  still on the roadmap — DCP, highlight recovery, filmic — needs the same test.
- **`sample_processed_pixel`** — renders a one-texel ROI through the real
  pipeline and returns its colour. Masks are not applied; it measures global
  colour deliberately.

### Fixed
- **The readout was reading a stale file.** It sampled the only large `<img>` in
  the DOM, which is the cached `_medium.jpg` thumbnail — regenerated on save,
  never while a slider moves. The same spot on a face
  read `207·177·179` at correct white balance and `214·189·192` at temperature
  −100, on a photo that had gone completely blue.

  **The displayed photo is not in the DOM at all.** RapidRAW renders the editor
  view to a native WGPU surface composited behind the webview — which is also
  why there are no canvases in the editing view, and why `finalPreviewUrl` in
  the editor store stays `null`. No frontend code can reach those pixels, so the
  colour now comes from Rust. The thumbnail is still used for *geometry*: it
  sits exactly where the photo is drawn, so its box maps the cursor into the
  image.
- **The readout vanished when zoomed.** `position: fixed` resolves against the
  nearest *transformed* ancestor rather than the viewport, and zoom applies a
  transform — so it was clipped inside the zoomed container exactly when it was
  being used. Portalled to `document.body`.
- **The toggle could not be clicked.** It was first placed over the image, where
  the container's own mousedown handler took the event and zoomed instead. It
  now lives in the toolbar beside undo and redo, which is where a view-level
  control belongs.

---

## 26.37.2 — 2026-09-08

First harvest. The image maths now differs from RapidRAW's, so the sidecar had
to split too.

### Added
- **Real white balance** — `dt_white_balance` in `shaders/modules.wgsl`.
  Bradford chromatic adaptation on the daylight locus, replacing RapidRAW's
  three invented multipliers, which scaled channels independently and shifted
  hue as a side effect. Their `apply_white_balance` is left in place, just no
  longer called.
  *Source: darktable `src/iop/channelmixerrgb.c` @ `98a9ade9`,
  `illuminant_to_xy` and `chroma_adapt_pixel`. Simplified to Bradford linear on
  the daylight locus — darktable offers several CATs and illuminant models.*
- **Auto white balance** — `mods/auto_wb.rs`, with a one-tag button in
  `src/argentum/AutoWhiteBalanceButton.tsx`. Detects the scene illuminant from
  the image and sets the sliders that neutralise it.
  *Source: darktable `src/iop/channelmixerrgb.c` @ `98a9ade9`, function
  `_auto_detect_WB()`. Reference copy at `docs/harvest/dt_auto_detect_wb.c`.*
  Only the **surfaces** mode is exposed. **Edges** is ported faithfully but
  returns implausible illuminants in this pipeline — see the note on
  `DetectMode::Edges` and the ignored test
- **`scripts/check-mergeability.mjs`** — the mergeability rule is now enforced
  rather than trusted. Budgets added lines per upstream file, ignores
  whitespace, runs on `npm start`, and fails the build when a budget is blown.
  Approved trespasses are a named list with reasons and dates, printed on every
  run so they stay uncomfortable

### Changed
- **Sidecars are now `.agdata`**, not `.rrdata`. Once our white balance maths
  diverged, the same stored `temperature` meant two different things in the two
  apps — RapidRAW would open an Argentum edit and render it wrong with no error
  and no clue why. Existing `.rrdata` files are still *read* when no `.agdata`
  exists, so nothing already edited is lost; the first save migrates a photo
  across. See `mods/sidecar.rs`
- **The white balance picker solves in Rust**, sharing the exact inverse
  auto-WB uses, so the two can't drift. It previously computed temperature and
  tint in the canvas from two constants fitted to maths that no longer exists

### Fixed
- Three bugs in the auto white balance port: detection ran on gamma-encoded
  preview pixels rather than scene-linear data, which biased every result
  warm; the slider solve was an approximation of the shader's curve rather
  than its inverse; and the picker's constants were still the old ones
- **Tint ran backwards.** `ag_apply_tint` lowered the illuminant's `y`, which
  makes the *picture* green — while the comment above it, RapidRAW's own
  `tint_mult = (1+t*.25, 1-t*.25, 1+t*.25)`, and every other editor all say
  positive tint is magenta. Auto-WB inherited the inversion through the matching
  inverse, so it had been setting a tint that pushed the wrong way
- **The "exact inverse" wasn't one.** `solve_slider_values` recovered kelvin with
  McCamy's CCT, which follows isotherms, but the forward model only ever moves
  `y`. A tinted point therefore resolved to the wrong colour temperature and the
  `y_locus` subtracted from it was taken at that wrong kelvin. Round trip drifted
  ~15% at the ends — put in −60, got back −51. Now inverts on `x` alone by
  bisection, which is exact because the forward model leaves `x` untouched

- **The picker never settled.** Clicking one spot repeatedly kept moving the
  sliders. It sampled the *processed preview* — an image already carrying the
  current white balance, plus exposure, curves and everything else — so each
  click solved from its own previous output, moved the sliders, changed the
  preview, and gave a different answer next time. The input was wrong, so no
  correction to the maths could have fixed it. The frontend now sends click
  coordinates and Rust samples the geometry-only cache, which is keyed on crop
  and rotation and cannot be moved by a colour slider. It is also the exact
  image auto-WB reads, so the wand and the picker finally agree
- **Shift-click reached the edges mode.** `DetectMode::Edges` is documented as
  disabled — it returns implausible illuminants and pins tint at its limit — but
  the button still passed it on shift-click. Both paths now use surfaces

### Removed
- The kelvin readout added earlier the same day. It invited a false comparison:
  darktable reports the scene illuminant it corrects *from*, ours reports what
  remains after rawler has already applied the as-shot white balance. 6288K here
  and 3615K there are not the same measurement, and showing a number that looks
  comparable is worse than showing none
- `.rrdata` support, deliberately. `mods/sidecar.rs` is gone and
  `exif_processing.rs` loses its call, which also hands two lines back to one of
  their files. Argentum reads and writes `.agdata` only
- The `D50_X` / `D50_Y` constants, unused since the chromaticity plane was
  re-centred on D65. Zero compiler warnings now

### Added (tests)
- Regression tests locking the tint **direction** and the slider round trip.
  Both bugs above shipped because every existing test asserted how *large* a
  correction was and none asserted which way it pointed
- `the_same_point_always_gives_the_same_answer` — pins the property the picker
  actually violated, rather than the arithmetic around it. Two earlier fixes
  targeted the maths and left the real fault, a bad input, untouched

---

## 26.37.1 — 2026-09-08

First build. A rebranded fork of RapidRAW that compiles and runs. **No image
code changed yet** — it renders identically to RapidRAW, by design.

### Added
- **Argentum identity** — its own Tauri identifier (`co.argentum.editor`), so it
  no longer shares AppData with an installed RapidRAW. The two were one app as
  far as Windows was concerned and would have overwritten each other's settings
- **Ag icon** — periodic-table tile, silver 47, generated to every platform size
- Credits for **RapidRAW** (named as the entire foundation, Timon Käch's work)
  and **darktable**, in Special Thanks across all 13 locales
- `scripts/check-identity.mjs` — clears `src-tauri/gen` automatically when the
  identifier changes, so the asset-protocol scope can't go stale
- Project docs: architecture, the add-a-tool recipe, harvest menu, roadmap

### Changed
- Version scheme to `yyyy.isoWeek.release`, replacing RapidRAW's inherited
  `1.6.3`, which claimed a maturity this doesn't have
- Crate, lib and binary renamed to Argentum

### Fixed
- **Thumbnails silently broken after an identifier change.** Tauri bakes the
  asset scope into generated schemas and they went stale. Full images still
  opened, so it looked like broken RAW decoding rather than a config problem.
  Now handled automatically by the identity check

### Internal
- **Dev build crashing on start.** A leftover `.cargo/config.toml` put `target/`
  at the repo root, where Vite tried to watch 819 crates of build output and
  died on a locked `.exe`. Tauri's default `src-tauri/target` is already ignored
- `setup.ps1` unparseable — two em-dashes in a UTF-8 file, which PowerShell 5.1
  reads as ANSI
- `tauri.conf.json` unparseable — a UTF-8 BOM, written by PowerShell's
  `-Encoding utf8`

### Known issues
- **Zoom and pan feel sluggish** next to darktable, and the mask overlay moves
  before the image does. Present in released RapidRAW too, so it's inherited
  rather than something we caused. Not yet diagnosed — settings, the overlay, or
  the render pipeline.
- **Lens auto-detection fails** for EF glass — the decoder can't map Canon's lens
  ID, so lensfun is never consulted even though the profile is bundled. Manual
  selection works.
- **Click-to-select masking can't be refined.** Each click makes its own
  sub-mask; SAM supports multiple positive/negative points but only one is ever
  sent.
