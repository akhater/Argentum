/**
 * Release notes, for the person using the app. Ours.
 *
 * WHY NOT RENDER CHANGELOG.md
 *
 * It was tried, and it was wrong. `CHANGELOG.md` is an engineering record —
 * file paths, module names, mergeability budgets, "removed the Ko-Fi donate
 * link". All of it worth keeping, none of it worth reading if what you want to
 * know is whether your photos will look different.
 *
 * Filtering it did not work either. Every pass at hiding the internal parts
 * left more of them behind, because the split is not structural: a single
 * sentence can carry both. The two documents have different audiences and
 * different content, so they are two documents.
 *
 * THE RULE
 *
 * An entry here answers "what changed for me?" in one line, in plain language,
 * with no file names and no jargon. If a release changed nothing a person would
 * notice, it does not get an entry — a version number with nothing under it is
 * more honest than padding.
 *
 * `CHANGELOG.md` remains the full record, and is where the detail lives.
 */

export interface Release {
  version: string;
  date: string;
  /** One line each, in plain language. Empty means nothing user-visible. */
  notes: string[];
}

export const RELEASES: Release[] = [
  {
    version: '26.53.1',
    date: '2026-12-29',
    notes: [
      "An update that changes how photos look no longer makes every thumbnail again. Unedited RAWs that show the camera's own JPEG keep theirs.",
      'The "thumbnails ready" count shows only while thumbnails are being made, not each time you open a folder.',
    ],
  },
  {
    version: '26.52.3',
    date: '2026-12-26',
    notes: [
      'The Edit panel shows one group at a time: Basic, Color, Details or Effects, picked in the row under the tabs (or Alt+1 to 4). A dot marks each group, section and tab you have edited.',
      'A slider you have changed reads brighter, and a slider dragged back to its default catches there (hold Shift to pass).',
      'Profile starts folded, with what it is set to in its header, so the sliders show sooner. Click it once and it stays open.',
      'In Crop, a drag just outside the frame turns the photo.',
      'Pointing at a preset in Looks says in one line what it would change.',
      'New in Basic: Muted colours and Vivid colours, two sliders in a folded group called Colour range, under Vibrance.',
      'Hot pixels (a single bright dot or small coloured cross) are removed from RAWs, with no setting.',
      'A Canon RAW shot at 1:1, 4:3 or 16:9 opens in that shape; Crop still has the whole frame.',
      'A straightened or transformed photo no longer drifts slightly towards its right edge. Photos already straightened move by up to two pixels at the far edge.',
      'A panorama DNG whose distortion is already corrected no longer gets the lens profile applied a second time.',
    ],
  },
  {
    version: '26.52.2',
    date: '2026-12-24',
    notes: [
      'The new RAW engine is now the only one: typical edits render 5 to 30% faster at full size, and the picture looks the same. The "RAW engine" choice in Settings > Processing is gone.',
      "New: Slider Keys. Turn it on with Shift+K or in Settings > General, then hold a slider's letter (E for Exposure, C for Contrast...) and use the arrow keys, the mouse wheel or a drag on the photo.",
      'New: Settings > General > Theme has a System choice that follows the light or dark setting of your computer.',
      'Automatic lens correction knows three more lenses: the Sigma 85mm F1.4 DG HSM Art, the 7Artisans 35mm f/2.0 II and the Pergear 35mm f/1.4.',
      'On Windows, opening the first photo no longer waits about 15 seconds on some graphics cards: that preparation now happens while the app starts.',
    ],
  },
  {
    version: '26.52.1',
    date: '2026-12-21',
    notes: [
      'New: Export can sharpen for the screen or for matte or glossy paper, after the photo is resized (Image Sizing > Sharpen for).',
      'New: Export > Resize to Fit also takes exact dimensions, megapixels, a percentage or a print size in centimetres.',
      'New: linear masks have an Angle setting; a double-click squares it to the nearest 45 degrees.',
      'Opening a RAW needs about a third of the memory it did at its peak.',
      'The RAW reader is updated (dnglab, rawler 0.8.0) and reads many more cameras, among them recent Leica, Ricoh GR, Hasselblad, Sigma fp and GoPro models. Colour changes slightly on 41 cameras that take its newer colour matrices, in old edits and new alike: mostly Pentax bodies, the Sony A7 IV, Fujifilm X100VI and GFX100 II, and the Canon EOS M200.',
      'Sony A7CR photos at ISO 50, 64 and 80 are no longer a stop too bright.',
      'Shake Reduction no longer leaves black rectangles on some photos.',
      'Tethered captures no longer replace an earlier capture of the same name.',
      'A settings file saved with a byte-order mark is no longer reset to the defaults.',
      'Hardening against damaged or hostile files: photos, edit files, presets, looks and metadata with impossible sizes or numbers are refused or bounded instead of stalling or closing the app.',
      'Files that sit beside a photo are no longer written or copied through a link: a sidecar, XMP or look file that is itself a link is refused with a message when the photo is duplicated, copied, renamed, moved to another drive or given a virtual copy.',
      'A LUT on a network path is refused, also when it comes with an imported or community preset.',
      'Settings > Processing has a preview of the new RAW engine (Classic stays the default); the picture looks the same.',
    ],
  },
  {
    version: '26.51.1',
    date: '2026-12-15',
    notes: [
      'The window no longer freezes while photos are copied, moved, renamed or deleted, while a LUT is imported, while a mask overlay is drawn or while Auto Adjust runs.',
      'Large photos need less memory: Enlarge, Denoise (BM3D), HDR merge and panorama hold less while they work, and Enlarge and Denoise tell you up front when the computer does not have enough free memory instead of slowing it down or closing.',
      'Opening a folder of large edited RAWs no longer asks for more memory than is free: fewer thumbnails are made at once while memory is short.',
      'Editing EXIF fields now says which photos could not be saved instead of reporting success.',
      'A damaged look-picks file is kept aside and reported instead of being read as empty and overwritten.',
      'A crash in one background task no longer leaves thumbnails, AI tools or exports failing until you restart.',
      'The camera profile on the open photo no longer stops applying while thumbnails of other photos load.',
    ],
  },
  {
    version: '26.50.3',
    date: '2026-12-13',
    notes: [
      'New: masks, AI masks, and Clone, Heal, Liquify and spot removal stay on what they were drawn on when you rotate, flip, straighten or crop the photo, or correct its lens or perspective afterwards.',
      'Purple and blue LED light and other very saturated stage light keeps its colour in new edits instead of turning electric blue. Existing edits keep their look.',
      'Denoise joins the Enhance window with Reduce shake, Restore and Enlarge, which now opens from a new Enhance button on the top bar and shows its progress. A batch tells you which photos were saved when one fails.',
      'The Fit view is sharp on high-DPI screens: High-DPI Rendering is now on by default (Settings > Processing).',
      'Escape in the Crop tool cancels the crop instead of applying it.',
      'Saturated colours no longer show as clipped in the histogram and clipping warnings when they are not.',
      "A mask's Shadows and Highlights follow Camera Raw's curve in new edits, so middle values do more.",
      'Auto-Matched no longer turns a photo flat when lens correction is on, and Sony RAWs no longer have their vignetting corrected twice.',
      'Duplicate, virtual copy, rename, move and delete right after a change always use that change.',
      'Fixed a freeze when opening a photo with Dehaze, Blacks, Whites or Shadows and Highlights while many thumbnails were being made. Edits without masks and Shadows and Highlights respond faster.',
      'Smaller fixes: a LUT export no longer depends on Blacks, Whites or Dehaze, an exported RAW no longer carries a comment made of hex digits, and Export waits until the photo has loaded.',
    ],
  },
  {
    version: '26.50.2',
    date: '2026-12-09',
    notes: [
      'New: Reduce shake sharpens a photo blurred by handheld camera shake, in the Reduce Shake, Restore & Enlarge window (Edit > Details > Enhance). Its 38 MB AI model downloads the first time you use it. Without a graphics card it is slow, so crop first.',
      'Whites above 0 and Blacks below 0 are now as strong as in Lightroom, in new edits. Existing edits keep their look; your own presets that raise Whites render stronger on photos you edit from now on.',
      'The manual Chromatic Aberration sliders move colour fringes by fractions of a pixel in new edits, so small settings now take effect.',
      'A photo that is only rated, flagged, colour-labelled or tagged renders like an untouched photo, by the newest rules, instead of staying on the rules of the release it was rated in.',
      "A mask's red overlay hides only while you drag one of its sliders and comes back when you let go. Adding a part to an inverted mask now acts on the mask as you see it.",
      'Exporting, renaming, moving, copying or deleting photos right after changing them waits for the change to be saved first.',
      "On Sony cameras, the camera's own distortion correction is framed the way Lightroom frames it in new edits, so the photo is up to about 6% wider.",
      'Smaller fixes: exports from a RAW keep their time tags and write the EXIF user comment so other apps can read it, Escape cancels a shortcut recording instead of erasing the shortcut, typing a long tag no longer closes the right-click menu, and automatic lens correction is its own Undo step.',
      'The one-click quick tag buttons are gone; typing tags works as before and your tags are kept.',
    ],
  },
  {
    version: '26.50.1',
    date: '2026-12-08',
    notes: [
      'The next photo is loaded while you look at the open one, so the arrow key opens it at once.',
      "Dehaze in new edits follows Camera Raw's much more closely. Existing edits keep their look.",
      'When a rating, flag, colour label or tag cannot be saved, Argentum now says so, and saving no longer freezes the window on a slow drive.',
      'An edit keeps its look more reliably: a busy edit file or an older version of Argentum can no longer reset it to older rendering rules.',
      'Fixed freezes and crashes on the OpenGL backend, and a freeze after pasting or resetting edits on many photos.',
      "Exports no longer carry over the source file's own colour profile or hidden metadata, and Remove GPS also covers a source TIFF's XMP.",
      "Smaller fixes: file names sort by number (IMG_2 before IMG_10), lens correction picks the right maker's lens, a damaged neighbouring photo cannot close the app, and dropdowns are no longer cut off.",
    ],
  },
  {
    version: '26.49.4',
    date: '2026-12-06',
    notes: [
      'Double-click inside the crop, or press Enter, to apply it and close Crop.',
      'Hold Ctrl (Cmd on Mac) while dragging Exposure, Highlights or Shadows to see what clips, as you already could on Whites and Blacks.',
      'Automatic lens correction knows nine more lenses and five more cameras, and corrects the Canon EF 17-40mm f/4L and Pentax-DA 21mm Limited better.',
      'New photos from twelve cameras, among them the Sony A7 V, Nikon D850 and Fujifilm X100VI, open at the same brightness as in Camera Raw.',
      'Highlights at -100 no longer darkens bright skies too much in new edits. Existing edits keep their look.',
      'Download errors now say what went wrong instead of always "No internet connection."',
    ],
  },
  {
    version: '26.49.3',
    date: '2026-12-05',
    notes: [
      'Crop no longer makes lens vignetting correction look doubled: it shows the same correction as the editor and the export.',
      'New edits crop lens corrections exactly: no extra zoom on barrel lenses, no black slivers at the edges. Existing edits keep their framing.',
      'Undo, Crop, masks, Clone and Heal, keyboard shortcuts and tooltips behave as expected in many small cases where they did not.',
      'Safer saving when several things write a photo edit at once, and fewer hangs with big folders, slow drives and failed previews.',
      'Exports from TIFF keep their EXIF; float RAWs, DNG vignetting and HEIC photos render more faithfully.',
      'Argentum no longer stops at start with "the requested resource is in use" after a run that was closed abruptly.',
    ],
  },
  {
    version: '26.49.2',
    date: '2026-12-04',
    notes: [
      'Camera Look and the 20 Fuji-ish film looks moved to the Looks tab, as its first group, next to your other looks. RAW rendering keeps only its technical choices.',
      'Walk through the Looks list with the arrow keys: the photo follows; Enter keeps a look, Esc puts the photo back.',
      'A smaller download: the Fuji-ish looks take less space, with exactly the same colours.',
    ],
  },
  {
    version: '26.49.1',
    date: '2026-12-04',
    notes: [
      'New: 20 Fuji-ish film looks under RAW > Rendering (Provia, Velvia, Classic Chrome, Classic Neg, Eterna, Acros and more), plus two Fuji-style grain presets.',
      "Shadows and Highlights in new edits now behave like Lightroom's. Existing edits keep their look.",
      'Windows: AI Denoise runs on the graphics card, about 3 times faster, with the same result.',
      'AI Denoise no longer leaves a faint grid pattern or a colour cast in dark areas.',
      'HDR HEIF/HIF photos, EXR, Radiance HDR and 32-bit TIFF files open with their real tones instead of being refused or washed out.',
      'Colours: the preview is no longer converted twice with Windows HDR on, and wide-gamut Macs show true colours.',
      'Exports use much less memory, with the same pixels.',
      'Crop keeps exactly where you left it; Esc or a right-click puts a picker away; one-photo export fills in the file name template.',
      'Clearer error messages, and generated photos save on exFAT and network drives.',
      "Windows: no more crash when another app's graphics compiler is on the system path.",
      'Removed: albums, AI tagging and the Cull views, which could not be reached from the window (Shoebox does these). Your tags, ratings and flags stay.',
    ],
  },
  {
    version: '26.48.2',
    date: '2026-11-24',
    notes: ['Fixes 26.48.1 closing itself half a second after its window opened.'],
  },
  {
    version: '26.48.1',
    date: '2026-11-24',
    notes: [
      'Your edits are much harder to lose: a change made just before switching photo or closing the window is saved, an edit file that cannot be read for a moment is never overwritten, and a photo whose edit cannot be read says so instead of opening unedited.',
      'Moving photos carries their edits, copies and XMP first, and undoes the move if anything fails; exports never leave a half-written file.',
      'Deleting never removes files for good without asking: when the Recycle Bin cannot take them, a dialog asks first.',
      'A result that arrives after you switch photo (Auto, Paste, a lens pick, an AI mask) stays on the photo it was for.',
      'Starts faster and uses less memory: the lens database, Settings and large dialogs load when first needed, and the photo cache is limited by size (Settings > Processing).',
      'Side panels start at their designed widths and keep the width you give them when hidden and shown again.',
      'The GPS map loads only when you click Show map. Exports and XMP files now say Argentum.',
      'Unusual files can no longer crash or freeze the app: oversized images, LUTs, HEIC and DNG files are checked first.',
    ],
  },
  {
    version: '26.47.3',
    date: '2026-11-22',
    notes: [
      'New edits are demosaiced the way RapidRAW 1.7.0 does it: finer detail and less false colour, and far cleaner on Fujifilm X-Trans. Existing edits look the same.',
      'JPEG, TIFF and PNG photos with an Adobe RGB, Display P3 or ProPhoto profile show in their own colours instead of washed out (new edits).',
      'Very high ISO photos: the darkest noisy shadows keep their colour instead of turning magenta (new edits).',
      'Masks: the red overlay stays hidden after you move a mask slider, so you see the change. O brings it back.',
      'Faster: less waiting when zooming to 100% or switching between portrait and landscape photos, quicker previews, and much faster mask feathering.',
      'A photo too large for the graphics card now says so on export, instead of exporting without its edits.',
    ],
  },
  {
    version: '26.47.2',
    date: '2026-11-21',
    notes: [
      'New: Camera Look, in RAW > Rendering. It fits a look to the JPEG your camera embedded, so a RAW starts close to how the camera rendered it.',
      'Highlight Recovery rebuilds clipped highlights the way Camera Raw does: bright skies, lamps and sunsets lose the pink cast. New edits only; existing edits look the same.',
      "A preset or paste with AI masks (Sky, Subject, Background...) finds that area again on each photo instead of reusing the first photo's shape.",
      'Heal matches the surrounding tone on spots of every size, not just small ones.',
      'Exports: each virtual copy gets its own edits, copies are named _VC01, _VC02, folders in a file name template are created, and JPEG XL uses far less memory and keeps metadata.',
      'Lightroom 3 and 4 presets keep their exposure, tone and curve on import, and Shadows -100 stays -100.',
      "HDR, panorama and other generated images keep the camera's EXIF, never overwrite an earlier file, and TIFFs carry the sRGB profile.",
      'Saves work on network shares and drives that refuse a full flush to disk.',
      'Library: a virtual copy keeps its own rating and tags, undo takes back the last change, and albums and XMP files no longer lose an update.',
      'Liquify and skin smoothing land where you brush on rotated or cropped photos.',
      'Windows: when a crash closes Argentum, a message says so and points to the crash log.',
    ],
  },
  {
    version: '26.47.1',
    date: '2026-11-17',
    notes: [
      '100% zoom on a cropped photo shows one photo pixel per screen pixel; before, a crop was drawn too large. Fit now always fills the window.',
      'A command-line export run while the app is open no longer empties its log or clears its temporary files.',
    ],
  },
  {
    version: '26.46.1',
    date: '2026-11-14',
    notes: [
      "Lens correction now matches Lensfun: the right amount of distortion correction, on crop sensors and in a camera's crop modes, colour fringes corrected to the corners, zoom lengths between calibrations and corner darkening. Photos corrected with a lens profile will look slightly different.",
      'Automatic lens correction no longer picks a lens that cannot fit the camera, and picks the right one for a lens with an extender.',
      'The EXIF list shows Aperture Value as an f-number: f/5.6, not 4.97.',
      'When the graphics driver refuses the first graphics backend, Argentum tries the next one instead of giving up on the GPU.',
      'Linux: one AppImage per architecture, which runs on older and newer distributions alike.',
      'Windows: saving no longer fails when a virus scanner briefly holds the new file.',
    ],
  },
  {
    version: '26.45.6',
    date: '2026-11-07',
    notes: [
      'New: iPhone HEIC and HEIF photos open, edit and export. On Windows they need the HEIF and HEVC extensions from the Microsoft Store.',
      'Noise Reduction now runs before sharpening, so high-ISO photos come out cleaner at the same sharpness. Edits with Noise Reduction above 0 will look cleaner.',
      'The photo no longer looks noisier after zooming in and back out to fit.',
    ],
  },
  {
    version: '26.45.5',
    date: '2026-11-06',
    notes: [
      'DNGs from phones such as the Galaxy S23 Ultra no longer open completely white.',
      'Opening a folder on a drive that does not answer no longer freezes the window.',
      'Clear sidecars in Settings clears only the open folder, and sends the files to the Recycle Bin or Trash.',
      'Finding a camera profile no longer runs out of GitHub lookups, and finds more cameras by their other names.',
    ],
  },
  {
    version: '26.45.4',
    date: '2026-11-05',
    notes: [
      'Automatic lens correction picks the right lens more often.',
      'Select Sky keeps the sky behind leaves and branches along the top of the photo.',
      'JPEG exports from photos with a lot of camera data are no longer broken.',
      'For scripts: the command-line export is much faster, with the same look.',
    ],
  },
  {
    version: '26.45.3',
    date: '2026-11-04',
    notes: [
      'Photos edited before 26.44.1 now get the same camera colour as new ones, so their colours can shift slightly.',
      'The Mac download opens again.',
      'For scripts: the command-line export can set a size, take a list of photos or only the edited ones, and reports on each photo.',
    ],
  },
  {
    version: '26.45.2',
    date: '2026-11-03',
    notes: [
      'New: see where the camera focused. Click the focus icon after RGB, or press Shift+F.',
      'Opening a folder on Windows no longer downloads its online-only OneDrive photos.',
      'A photo opened from Shoebox or "Open with" now shows its own folder.',
      'The thumbnail bar arrows show even before a photo is picked.',
      'On a Mac: fewer permission prompts, the system disk is listed at /, and updates keep your folder permissions.',
    ],
  },
  {
    version: '26.45.1',
    date: '2026-11-02',
    notes: [
      'No more freeze when moving between photos, most often from a landscape photo to a portrait one.',
      'The app no longer gets slower each time the window is resized.',
      'The photo fits the window after a resize, every time.',
      'If graphics setup fails at start-up, Argentum uses OpenGL for one launch and tells you, instead of switching for good without a word.',
    ],
  },
  {
    version: '26.44.5',
    date: '2026-11-01',
    notes: [
      'Previous and next arrows at each end of the thumbnail bar.',
      'A button in the top bar switches between the open photo and the thumbnails.',
      'Macs with Apple Silicon get a download again, with everything from 26.44.4.',
      'The separate tethering downloads are gone: tethering now needs a build from source.',
    ],
  },
  {
    version: '26.44.4',
    date: '2026-10-31',
    notes: [
      'Left and Right keep working when the photo on show leaves the filtered list: they go to the nearest photo still shown.',
      'Import Images is gone: Shoebox does the importing. Copy, move, paste and importing presets, LUTs and profiles are unchanged.',
    ],
  },
  {
    version: '26.44.3',
    date: '2026-10-31',
    notes: [
      'Lens correction now uses the aperture and distance a photo was shot at, so new photos and Auto ' +
        'no longer get corners that are too bright and change when the photo is reopened.',
      'Very high ISO photos show less of a red and blue cast in their deepest shadows. Thumbnails are made again once.',
      'An active library filter now shows: the View button names it, and an empty grid offers Show all.',
      'A photo whose LUT file is missing shows without the look instead of black.',
    ],
  },
  {
    version: '26.44.2',
    date: '2026-10-29',
    notes: [
      'An eye on Crop > Lens Correction shows the photo with no lens correction at all, and brings ' +
        'your settings back when it opens again.',
      'The Export tab shows the estimated file size again, and the watermark preview takes the photo’s shape.',
      'Your edits are safer: a crash while saving can no longer cut a file short, a failed read no ' +
        'longer wipes starred looks or snapshots, and importing with “delete after import” keeps an ' +
        'XMP it could not copy.',
      'A thumbnail no longer shows an edited photo as unedited.',
      'E (Export) and I (Info) open the right panel again when it is hidden.',
      'The Light palette has light notifications and a light Curves histogram.',
      'Settings > My Gear says when a camera change fails, and focus stacking and panoramas no ' +
        'longer crash on an odd frame.',
      'The app no longer calls Google at start, and loads only the interface language you use.',
    ],
  },
  {
    version: '26.44.1',
    date: '2026-10-27',
    notes: [
      'Two new AI masks: Face, which picks the skin, eyes, lips or hair of every face, and Text, ' +
        'which selects what you type ("car", "sky"). Each downloads its model the first time.',
      'A faster way to open RAWs, as a choice in Settings > Processing > RAW decoder: Canon, ' +
        'Fujifilm, Olympus, Panasonic and Pentax files open 1.5 to 3.4 times faster, with the same pixels.',
      'New edits take the camera’s colours the way the DNG specification builds them: hues closer ' +
        'to the camera’s own JPEG. Photos you have edited keep their look.',
      'The camera’s own lens correction now turns about the lens’s real centre and is framed as ' +
        'Lightroom frames it, so corrected photos keep a little more of the picture.',
      'Canon EOS R8 Mark II photos open, and Olympus E-M1X photos have their right colours.',
      'Undo, when a rating, flag or colour label hides a photo from the library’s filter.',
      'Heal, Remove and the Quick Eraser keep the texture around what they remove; a new Quick ' +
        'Eraser starts with a wider selection.',
      'Relight lights rotated or warped photos from the right side, and Fog, Lens blur and Relight ' +
        'follow the camera’s lens correction when it is switched.',
      'Pasting, resetting and auto lens correction on many photos redraw their thumbnails sooner, ' +
        'and reopening a photo reuses what was already read.',
      'Adobe profiles made for a sister camera (Lumix G97 and G99, E-M10 Mark III S) are offered.',
      'Searching for a tag finds it, Copy settings works on a selection, and right-click menus fit ' +
        'their longest label.',
    ],
  },
  {
    version: '26.43.4',
    date: '2026-10-25',
    notes: [
      'Lens correction from the camera itself for Sony, Nikon Z, Coolpix, Olympus and OM System, ' +
        'Panasonic and Samsung: new photos open with the bent lines and colour fringes the camera ' +
        'records already fixed. Canon EOS R5 Mark II and R6 Mark III can use it with its switch.',
      'The camera’s correction and the lens database now share the work: each of bent lines, colour ' +
        'fringes and dark corners comes from one of them, never both.',
      'Settings > My Gear: a "Correct new photos" switch on each lens, and the camera profile new ' +
        'photos from each camera open with. Photos you have edited keep their look.',
      'AI masks and Show Original use the camera’s lens correction, so masks line up on Fujifilm ' + 'and DNG photos.',
      'Highlights no longer jumps as it leaves zero, and Whites goes further.',
      'Crop guides show on bright photos; Up and Down move through the grid a row at a time; a LUT’s ' +
        'Strength goes to 200%.',
      'Deleting, moving and renaming photos touch only their own files, and a RAW and its JPEG keep ' +
        'their shared XMP.',
      'A settings file or edit that cannot be read is kept instead of being emptied.',
      'Community presets: Save shows the new preset, picking one returns to your photo, and ' +
        'previews no longer download photos that are only in the cloud.',
      'Canon EOS R6 Mark III: Auto Lighting Optimizer and Highlight Tone Priority are read again.',
      'Slider moves with Glow, Halation, a mask or a LUT are about twice as fast, and the histogram ' +
        'and waveform keep up while you drag, with the same pixels.',
      'Each open RAW takes a quarter less memory, with the same pixels.',
      'The version shows beside the Settings gear, with a note when a newer release is out.',
    ],
  },
  {
    version: '26.43.3',
    date: '2026-10-23',
    notes: [
      'Each photo keeps its History: switch to another photo or restart Argentum and come back, ' +
        'and undo and redo still work. A slider drag is now one History step.',
      'Looks suggests LUTs for the open photo, learned from the LUTs you put on photos. Nothing ' +
        'is downloaded, and it can be switched off or forgotten from its menu.',
      'Looks: select several of your looks to move or delete them at once; folders are listed A to Z; ' +
        'moving between looks no longer flashes the photo.',
      'Film-simulation LUTs: a Linear rendering under Profile > Rendering, the base such LUTs are ' +
        'made for, and the film looks that come with the app now get the colours they expect.',
      'Holding Ctrl while dragging Whites or Blacks now also shows what a look hides.',
      'Object selects what is inside a box again, with no click first.',
      'Blown highlights are found on Canon files that state their white level too high.',
    ],
  },
  {
    version: '26.43.2',
    date: '2026-10-21',
    notes: [
      'DirectX 12 works again: in 26.43.1, photos did not show with DirectX 12 chosen in Settings.',
      'The first sharpening of a photo is about four times faster with Vulkan, which Auto uses.',
      'Settings > AI and models: download a model before you need it, see the models the ' +
        'selection masks use, and clear files no model uses.',
    ],
  },
  {
    version: '26.43.1',
    date: '2026-10-21',
    notes: [
      'A new window: the photos, the folders and the editor in one window, Settings behind the ' +
        'gear, and a text size of your choice. The old layout is gone.',
      'Edit follows the order a photo is corrected in: profile and white balance first, then ' +
        'tone, presence, colour and detail.',
      'Looks: presets, LUTs and film looks in one tab. Save your own, and put a look on every ' +
        'photo selected in the grid.',
      'Snapshots keep versions of an edit beside it, to compare or go back to.',
      'B&W: a Color | B&W switch in Basic (or press V). The B&W Mix starts where Lightroom\x27s ' +
        'Auto would put it for the photo, with an Auto button to go back there, and six B&W ' +
        'looks come with the app.',
      'Color Grading tints as strongly as Lightroom\x27s, so Sepia is brown again. Photos you ' +
        'have already graded keep their look.',
      'AI masks: Subject, Sky and Background in one click, and Object by clicking on what to ' + 'mask.',
      'Lens correction the camera stores in the file: on by default for Fujifilm and DNG photos, ' +
        'a switch for Sony. Phone DNGs get their corner shading corrected.',
      'Nikon High Efficiency RAWs open.',
      'From RapidRAW 1.6.6: Relight and Fog in Effects, Auto straighten, a movable centre for ' +
        'the vignette, print resolution on export, and exports that keep the rating, label and ' +
        'keywords.',
      'Editing is 20 to 45 times faster with the Vulkan and DirectX 12 graphics modes, so Auto ' + 'is fast again.',
      'Copy and Paste and presets carry the camera profile, the RAW rendering and sharpening, ' +
        'and Auto white balance is measured on each photo it is pasted onto.',
      'A photo you open and leave unedited no longer gets a sidecar file.',
      'RAW photos now open looking like Lightroom\x27s default: brighter, with fuller contrast, ' +
        'and with the sharpening Lightroom applies by default. Under RAW > Rendering it is called ' +
        'DNG Standard; Default brings back the earlier look.',
      'Each camera\x27s own brightness offset is applied, as Camera Raw does, for 230 camera models.',
      'Edits saved before 22 September open in the new look; edits saved since keep the look they ' + 'were made with.',
    ],
  },
  {
    version: '26.41.12',
    date: '2026-10-11',
    notes: [
      'Restore, in the ✨ window: makes a lens that is soft wide open look closer to its sharpest, ' +
        'at the photo\x27s own size. A Mask slider and an eye show where it works; a soft ' +
        'background is left alone. Capture sharpening still works on the restored photo.',
      'Super Resolution is now Restore & Enlarge: either or both, saved as one file named for ' +
        'what was done (_Restored, _Upscaled_x2, _Restored_Upscaled_x4).',
      'Enlarging a RAW now applies its capture sharpening first, so enlargements are crisper.',
      'Each mask\x27s Sharpen has its own Radius, Mask and Threshold, under More, and an eye that ' +
        'shows where it sharpens. Two masks can now be sharpened differently from each other and ' +
        'from the rest of the photo.',
      'The Sharpening switch in Details turns off the whole photo\x27s sharpening only; masks keep ' + 'their own.',
    ],
  },
  {
    version: '26.41.11',
    date: '2026-10-10',
    notes: [
      'New sharpening, in Details: capture sharpening for RAW photos from RawTherapee, which ' +
        'undoes the slight blur of the lens and sensor, and a manual Sharpen from darktable.',
      'An eye next to each one shows what it sharpens: white where it works, black where it leaves ' +
        'the photo alone. One switch turns all of it off, to compare before and after.',
      'Masks have their own Sharpen slider, which softens when you drag it below zero.',
      'Judge sharpening at 100%: at fit-to-screen, capture sharpening is too fine to show.',
      'RapidRAW\x27s Base Pre-Sharpening is set to 0 once, since capture sharpening replaces it.',
      'Lens correction finds your lens on CR3 files and every other format, not only CR2, and adds ' +
        'it to My Lenses. Photos that said "Lens profile not found" pick it up when you open them.',
    ],
  },
  {
    version: '26.41.10',
    date: '2026-10-10',
    notes: [
      'Uses far less memory with AI masks and the AI eraser: about 3-4 GB while the AI models are ' +
        'loaded, where it used to sit at 8-12 GB, and they unload by themselves when you stop using ' +
        'them - a minute for the eraser, five for masks.',
      'The first AI mask after a five-minute break takes a few seconds longer while its models load ' + 'again.',
      'An enlarged raw photo opens looking like the raw: the same white balance and tone. It used to ' +
        'come out bluer, with heavier greens.',
      'Enlarging keeps your inpainting and your masks, moved onto the enlarged photo.',
    ],
  },
  {
    version: '26.41.9',
    date: '2026-10-09',
    notes: [
      'Camera profile, RAW rendering and highlight recovery are together in one RAW section at the ' +
        'top of the Color panel, which folds like the others.',
      'Profile is a dropdown even before you have one: Built-in, your profiles, and Find one…, ' +
        'which selects what it finds and goes back to Built-in when nothing is published.',
      'The linear mask is two lines, marked 100% and 0%: drag from where the effect should be full ' +
        'to where it should be gone. Drag a line to make the edge harder or softer.',
      'The radial mask shows a second ellipse where its full effect ends, and it follows the ' + 'Feather slider.',
      'Linear and radial masks fade out smoothly instead of stopping at a visible edge. Masks you ' +
        'have already drawn look slightly softer.',
    ],
  },
  {
    version: '26.41.8',
    date: '2026-10-09',
    notes: [
      'White balance presets, as in Lightroom: As Shot, Auto, Daylight, Cloudy, Shade, Tungsten, ' +
        'Fluorescent and Flash, from the new Preset row at the top of White Balance. Auto lives ' +
        'there now instead of the wand, and moving a slider shows Custom.',
    ],
  },
  {
    version: '26.41.7',
    date: '2026-10-09',
    notes: [
      'Compact panels, in Settings > General: sliders on one line with a thin bar, and a ' +
        'smaller tone curve, as Lightroom lays them out, so nearly three times as much of a ' +
        'panel fits on screen. Row spacing sets how much room each slider gets.',
      "The Subject mask is now called Object, Lightroom's name for it: you still draw a box " +
        'round the thing you want. Masks you already made are unchanged.',
    ],
  },
  {
    version: '26.41.6',
    date: '2026-10-07',
    notes: [
      'Now built on RapidRAW 1.6.5: white balance in Kelvin, pick and reject flags, ' +
        'borders and padding on export, panels you can reorder and fold, finer curves, ' +
        'AI-Free mode, and Czech and Dutch.',
      "White balance is RapidRAW's own now, and the Auto button still works on top of it. " +
        'Photos you already balanced keep their colour, and get back highlights the old ' +
        'white balance was cutting off.',
      'Shadows, Highlights, Whites, Clarity and Dehaze were rebuilt in RapidRAW, so photos ' +
        'that use them can look a little different.',
      "No RapidRAW Cloud: Argentum no longer contacts RapidRAW's sign-in service when it " +
        'starts, and the Cloud option is gone.',
      'AI models moved to Settings > General, under Generative AI.',
    ],
  },
  {
    version: '26.41.5',
    date: '2026-10-07',
    notes: [
      'The Object mask is gone: the Subject mask, where you draw a box round the thing, ' +
        'selects it better. Masks you already made with it keep working.',
      'Its edge model (about 100 MB) is deleted from your computer the next time ' + 'Argentum starts.',
      'AI models moved to Settings > Processing, as a tab beside Processing Engine.',
    ],
  },
  {
    version: '26.41.4',
    date: '2026-10-06',
    notes: [
      'New Object mask: paint roughly over something and the mask snaps to its ' +
        'edges. Paint more to add to it, or hold Alt to leave part out.',
      'Settings > About > AI models shows which AI models are on this computer, ' +
        'how much space each takes, and lets you delete them.',
    ],
  },
  {
    version: '26.41.3',
    date: '2026-10-06',
    notes: [
      'Enlarging a photo uses the graphics card on Windows: about 18 times faster ' +
        'at 2x and 13 times at 4x. The first time, a small download (18 MB) is needed.',
      'Enlarging works on the photo as you framed it, cropped and straightened, ' +
        'not the whole frame, so a tight crop finishes in a fraction of the time.',
      'Every enlargement also does about a fifth less work, with no visible difference.',
      'The Super Resolution window shows its before and after comparison.',
    ],
  },
  {
    version: '26.41.2',
    date: '2026-10-05',
    notes: [
      'Flipping Highlight Recovery now updates the photo you are looking at, ' + 'keeping your edits.',
      'With Highlight Recovery on, a bright window no longer turns lavender when ' + 'you darken the photo.',
    ],
  },
  {
    version: '26.41.1',
    date: '2026-10-05',
    notes: [
      'Overexposed areas such as a bright window are white again instead of ' +
        'pink, with Highlight Recovery on or off. Thumbnails refresh once.',
      'With Highlight Recovery on, blown areas no longer get a pink or cyan ' +
        'outline where they meet the rest of the photo.',
    ],
  },
  {
    version: '26.39.2',
    date: '2026-09-23',
    notes: [
      'Enlarge photos 2x or 4x with local AI super-resolution. The model ' + 'downloads the first time you use it.',
      'Choose how RAW files are rendered: Default, Base Curve or Auto-Matched, ' +
        'per photo, under the Tone Mapper in Basic.',
      'Import remembers its options, can apply automatic edits, presets and lens ' +
        'correction, and reads ratings, labels and keywords from XMP.',
      'Brought up to date with RapidRAW 1.6.4: Vibrance, RGB curves, a neutral ' +
        'grey canvas and a Quick Filter that stays where you left it.',
    ],
  },
  {
    version: '26.39.1',
    date: '2026-09-22',
    notes: [
      'Custom LUTs can now be organized into named libraries. Create groups, ' +
        'import into one, collapse them, and move, rename or delete them without ' +
        'moving the LUT files your edits use.',
      'Bright RAW detail is preserved further through editing instead of being ' +
        'cut down early while noise reduction and sharpening run.',
    ],
  },
  {
    version: '26.38.3',
    date: '2026-09-17',
    notes: [
      'Canon EOS C50 .CR3 photos now open properly. This fixes the unknown-camera ' +
        'error reported in RapidRAW issue #1735: ' +
        'https://github.com/CyberTimon/RapidRAW/issues/1735.',
      'Canon 1D and 1Ds raw files stored as .TIF are now recognised as raw ' +
        'photographs instead of opening the small preview buried in the file. ' +
        'Ordinary TIFFs continue to open as ordinary TIFFs.',
    ],
  },
  {
    version: '26.38.2',
    date: '2026-09-15',
    notes: [
      'Photos from the original Canon EOS-1D and 1Ds open properly. They came out ' +
        'heavily green, and no amount of white balance would pull them back, because ' +
        "the camera's own white balance was never being read at all — those bodies " +
        'are from 2002 and keep it somewhere newer Canons do not.',
      'Those cameras also named their raw files .TIF, years before .CR2 existed, and ' +
        'Argentum was treating them as ordinary pictures. What you got was the small ' +
        'preview buried in the file — a few hundred pixels across, opened as though it ' +
        'were the photograph. A .TIF that is really a raw is now recognised as one.',
    ],
  },
  {
    version: '26.38.1',
    date: '2026-09-14',
    notes: [
      'An exported TIFF now keeps the camera details: camera, lens, exposure, date ' +
        'and copyright — and your location only if you leave that switch on. The ' +
        'Keep metadata switch was ticked by default, not shown for TIFF, and did ' +
        'nothing for it, so exactly the format you would hand to another editor was ' +
        'the one that arrived with nothing attached.',
      'You can now choose 8 or 16 bits when exporting a TIFF. Every TIFF was 16-bit ' +
        'before, whether that was wanted or not. A file going to a client is a ' +
        'delivery rather than a master, and 8 bits is the right size for it.',
      'Hold Ctrl and drag on the photo to move its crop, or Ctrl and scroll to ' +
        'resize it; Ctrl-double-click puts crop and rotation back. These work ' +
        'outside crop mode too.',
    ],
  },
  {
    version: '26.37.20',
    date: '2026-09-13',
    notes: [
      'Exporting a 16-bit TIFF now puts real high-precision data inside it. The file ' +
        'said 16-bit before and the picture in it was 8-bit, which showed up the moment ' +
        'you took it somewhere else and pushed it — skies and skin banding under a ' +
        'curve that should have had room to move.',
      'The rest of the export got the same treatment: a watermark no longer coarsens ' +
        'the photograph underneath it, and the per-mask images saved alongside a TIFF ' +
        'carry the same precision as the main file.',
    ],
  },
  {
    version: '26.37.18',
    date: '2026-09-12',
    notes: [
      'Fixed a case where the preview stopped converting colour for your screen and ' +
        'stayed that way until the app was restarted — if the screen’s profile could ' +
        'not be read for a moment, that answer was kept for good. It is retried now.',
      'The screen conversion is Windows-only, and needs a monitor profile built from ' +
        'primaries rather than a lookup table. That was always true and is now written ' +
        'down under Known issues.',
    ],
  },
  {
    version: '26.37.17',
    date: '2026-09-11',
    notes: [
      'Fixed the preview showing photos more saturated than they are. Argentum now ' +
        'converts colour for the screen it is on, read from that display’s own ' +
        'profile — so what you see matches what you export. On a normal sRGB screen ' +
        'nothing changes; on a wide-gamut one, quite a lot does.',
      'Added highlight recovery: when a bright area blows out in one colour channel, ' +
        'it is rebuilt from the two that survived. On by default, under Color.',
      'The clipping warning now steps through channels — off, L, R, G, B — and ' +
        'holding Ctrl while dragging Whites or Blacks shows only what is about to clip.',
    ],
  },
  {
    version: '26.37.16',
    date: '2026-09-10',
    notes: [
      'The clipping warning now steps through the channels — off, L, R, G, B. ' +
        'Red is a blown highlight and blue is a crushed shadow in every mode; ' +
        'only the channel being watched changes. If a highlight blows in one ' +
        'channel it can usually be saved, and if it blows in all three it cannot.',
    ],
  },
  {
    version: '26.37.13',
    date: '2026-09-10',
    notes: [
      'Hover any name the layout has cut short — a file on a library card, a ' +
        'folder, a preset — and the full text now appears.',
      'Fixed "Find one" failing to reach RawTherapee on some networks, and it no ' +
        'longer offers to fetch a profile you already have.',
      'The roadmap now shows finished work last, with the release each one ' + 'shipped in.',
    ],
  },
  {
    version: '26.37.12',
    date: '2026-09-10',
    notes: [
      'Added camera profiles. A profile describes how your particular camera ' +
        'renders colour; pick one per photo under Color, or leave it on Built-in. ' +
        'Argentum can fetch one for your camera, or you can import your own.',
      'Added My Gear in Settings: the cameras you shoot with and the profiles you ' +
        'keep for each. Both fill themselves in as you work.',
    ],
  },
  {
    version: '26.37.11',
    date: '2026-09-10',
    notes: ['Added this About section — credits, the roadmap, what is currently broken, ' + 'and these notes.'],
  },
  {
    version: '26.37.10',
    date: '2026-09-09',
    notes: [
      'Fixed a green cast and heavy shadows on Canon sRAW and mRAW photos. These ' +
        'formats were being decoded wrongly, which darkened the picture and pushed ' +
        'colour towards green. Brightness and colour now match darktable closely.',
      'Shadow detail near black is no longer thrown away before editing starts.',
    ],
  },
  {
    version: '26.37.6',
    date: '2026-09-09',
    notes: [
      'Lenses are now detected automatically on Canon bodies, so lens corrections ' +
        'apply without picking the lens by hand.',
      'Added a refresh button in the metadata panel for photos read before the fix.',
    ],
  },
  {
    version: '26.37.5',
    date: '2026-09-09',
    notes: ['Added an RGB readout, so a colour under the cursor can be checked rather ' + 'than guessed at.'],
  },
  {
    version: '26.37.2',
    date: '2026-09-08',
    notes: [
      'White balance rebuilt on real colour science, in Kelvin, replacing three ' +
        'fixed multipliers. Neutral surfaces now come out neutral.',
      'Added automatic white balance, and a picker that settles on one answer ' +
        'however many times the same spot is clicked.',
    ],
  },
  {
    version: '26.37.1',
    date: '2026-09-08',
    notes: [
      'First build. A fork of RapidRAW that renders identically to it — the ' +
        'starting point everything since is measured against.',
    ],
  },
];
