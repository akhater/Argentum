/**
 * Who Argentum is built on. Ours.
 *
 * Grouped rather than listed flat, because the list will grow unevenly. Two
 * projects are the reason this one exists; anything harvested later is a
 * different kind of debt and belongs under its own heading rather than diluting
 * theirs.
 *
 * WHAT CAME WITH RAPIDRAW
 *
 * The models and libraries RapidRAW brought have a group of their own, last,
 * headed as inherited: RapidRAW's own list of them is no longer shown since its
 * acknowledgements left the General tab, and they ship here just the same.
 * Under any other heading, a dependency earns an entry when *Argentum* brought
 * it in. CREDITS.md says the same things, in the same groups.
 */

export interface Credit {
  name: string;
  /** Left out where the code cites no one upstream, rather than guessing one. */
  href?: string;
  what: string;
}

export interface CreditGroup {
  heading: string;
  blurb?: string;
  entries: Credit[];
}

export const CREDITS: CreditGroup[] = [
  {
    heading: 'Built on',
    blurb: 'Argentum is not written from scratch. These two are the reason it exists at all.',
    entries: [
      {
        name: 'RapidRAW',
        href: 'https://github.com/CyberTimon/RapidRAW',
        what:
          'By Timon Käch. Argentum is a fork of it. The interface, the GPU pipeline, ' +
          'the catalogue and very nearly all of the application are his work, along ' +
          'with the libraries and models he credits inside it.',
      },
      {
        name: 'darktable',
        href: 'https://github.com/darktable-org/darktable',
        what:
          'The reference Argentum is measured against, and the source of its automatic ' +
          'white balance, of the raw-level behaviour its decoder gets right, of the ' +
          'unsharp mask in Sharpening (its sharpen module), of opening a photo cropped ' +
          'to the aspect ratio set on its camera, and of the Muted colours and Vivid ' +
          'colours sliders (its saturation curve module).',
      },
    ],
  },
  {
    heading: 'Taken from pull requests',
    blurb:
      "Work by RapidRAW's contributors that Argentum took from their pull " +
      'requests. Each is marked in the source between `// upstream #NNNN` and ' +
      '`// end upstream #NNNN`, so it stays obvious whose it is.',
    entries: [
      {
        name: 'dimafa — #1466, high-precision export',
        href: 'https://github.com/CyberTimon/RapidRAW/pull/1466',
        what:
          'Argentum’s 16-bit TIFF export is built on their idea: make the export ' +
          'pipeline by rewriting the storage format in the shader source, and switch ' +
          'the 8-bit dither off with a pipeline constant. The idea is theirs; the code ' +
          'was written here, and the 32-bit target and the tests are ours.',
      },
      {
        name: '#1307, the AI patch cache key',
        href: 'https://github.com/CyberTimon/RapidRAW/pull/1307',
        what:
          'Two AI patches of the same length no longer share a cache entry, so the ' +
          'wrong one is not rendered from cache.',
      },
      {
        name: '#1633, the sRGB exponent',
        href: 'https://github.com/CyberTimon/RapidRAW/pull/1633',
        what: 'sRGB decoding uses an exponent of 2.4, which is what the standard says.',
      },
    ],
  },
  {
    heading: 'Sharpening',
    entries: [
      {
        name: 'RawTherapee',
        href: 'https://github.com/RawTherapee/RawTherapee',
        what:
          "Capture sharpening is RawTherapee's, by Ingo Weyrich: the Richardson-Lucy " +
          'deconvolution, the radius it reads from the RAW, and the contrast mask that ' +
          'keeps it off flat areas and noise, with its automatic threshold. Ported to ' +
          'the GPU from rtengine/capturesharpening.cc and rt_algo.cc.',
      },
    ],
  },
  {
    heading: 'RAW decoding',
    entries: [
      {
        name: 'FlashRaw',
        href: 'https://github.com/ybouane/flashraw',
        what:
          'With Settings > Processing > RAW decoder on FlashRaw, it unpacks the pixels of Canon, ' +
          'Fujifilm, Olympus, Panasonic and Pentax RAW files, faster, inside rawler’s reading of the ' +
          'file: only on the formats where its pixels were measured identical to rawler’s. Used as a ' +
          'library. MIT or Apache-2.0.',
      },
      {
        name: 'RCD, residual interpolation and Markesteijn',
        what:
          'New edits are demosaiced as RapidRAW 1.7.0 does it, run on the CPU: on Bayer sensors, ' +
          'green by RCD (Luis Sanz Rodríguez) and red and blue by residual interpolation (Kiku, ' +
          'Monno, Tanaka and Okutomi); on Fujifilm X-Trans sensors, Frank Markesteijn’s ' +
          'three-pass demosaic, with the tables of dcraw’s (Dave Coffin).',
      },
    ],
  },
  {
    heading: 'Sliders',
    entries: [
      {
        name: 'RAWmakase',
        href: 'https://github.com/pch/rawmakase',
        what:
          'A slider dragged back to its default catches there by RAWmakase’s rule, with shorter distances, and Shift ' +
          'passes it (PR 1761). MIT.',
      },
    ],
  },
  {
    heading: 'Focus points',
    entries: [
      {
        name: 'Shoebox',
        href: 'https://github.com/akhater/shoebox',
        what:
          'Focus points in the photo view are Shoebox’s: its focus-points crate (MIT) reads where ' +
          'the camera focused from Canon, Nikon, Sony, Fujifilm, Olympus / OM System, Panasonic / ' +
          'Leica and Pentax / Ricoh maker notes and a phone’s SubjectArea, used as a library; the ' +
          'code that finds the maker note, the icon and the drawing are copied from its app.',
      },
      {
        name: 'ExifTool',
        href: 'https://exiftool.org',
        what:
          'By Phil Harvey. The maker-note formats the focus-points crate reads were researched from ' +
          'ExifTool, the reference for them. No ExifTool code is used.',
      },
    ],
  },
  {
    heading: 'Crop',
    entries: [
      {
        name: 'RAWmakase',
        href: 'https://github.com/pch/rawmakase',
        what: 'Turning the photo by dragging outside the crop frame follows RAWmakase (PR 1756). MIT.',
      },
    ],
  },
  {
    heading: 'RAW rendering',
    entries: [
      {
        name: 'RAWmakase',
        href: 'https://github.com/pch/rawmakase',
        what:
          'DNG Standard, the look every RAW now starts in, follows RAWmakase’s default rendering: ' +
          'each camera’s exposure offset, from RAWmakase’s camera table, which its contributors ' +
          'measured against Camera Raw (280 bodies across 10 makes); Adobe’s default tone curve, ' +
          'applied so hues hold; and Lightroom’s default sharpening, matched against RAWmakase’s ' +
          'output. B&W’s black and white mix is RAWmakase’s too: the grey Camera Raw makes of each ' +
          'colour, measured on a colour chart; and Color Grading for new edits and Looks is ' +
          'RAWmakase’s measured copy of Lightroom’s. Camera Look is RAWmakase’s Camera Look: a ' +
          'colour look fitted to the JPEG the camera embedded in each RAW, kept only when it beats ' +
          'DNG Standard on the part of the photo it did not learn from. Auto-Matched lines the ' +
          'photo up with that JPEG the same way. The Fuji-ish film looks ' +
          '(Provia-ish, Classic Chrome-ish, Eterna-ish and the rest) are RAWmakase’s: twenty looks its ' +
          'contributors measured from a Fujifilm X100F’s and X100VI’s own RAW conversion, with the Fuji-ish Grain ' +
          'presets; they are not made, affiliated with or endorsed by Fujifilm, whose trademarks the ' +
          'film names are. The camera’s own lens correction is read as ' +
          'RAWmakase reads it: the distortion, colour fringing and vignetting tables each make ' +
          'stores in its RAW files, which of them Lightroom applies, the optical centre they turn ' +
          'about and how Lightroom frames the corrected photo, Sony’s tables standing in for a lens ' +
          'profile framed as that profile in new edits. Which Lensfun lens a photo was ' +
          'taken with is decided by RAWmakase’s matcher: its words, mount, focal length and ' +
          'frame, crop and aspect-ratio modes included, and the correction is checked against ' +
          'Lensfun’s own output on RAWmakase’s reference cases. Some RAW files are read as ' +
          'RAWmakase measured them: the Canon EOS R8 Mark II’s colour data, and a few cameras’ colour ' +
          'matrices and white levels, the white balance of Sony M-size and S-size small RAWs, and the names Adobe profiles some cameras under (the Lumix ' +
          'G97 as the G99). Noise below black is clipped where RAWmakase clips it, after ' +
          'demosaicing, and in new edits as RAWmakase clips it: each pixel keeps its own colour, ' +
          'so very high ISO deep shadows stay neutral. Highlight Recovery in new edits rebuilds clipped highlights by RAWmakase’s ' +
          'rule, measured on Camera Raw: each channel pulled towards the mean of the other two. ' +
          'Shadows and Highlights in new edits are RAWmakase’s: a gain from a smooth, edge-aware ' +
          'base level, read off curves its small networks, fitted to Camera Raw, make for each photo. ' +
          'Dehaze in new edits is RAWmakase’s haze model, fitted to Camera Raw: the photo’s airlight ' +
          'and haze measured once, then removed or added for each pixel. ' +
          'Negative Blacks in new edits follows RAWmakase’s measurement of Camera Raw: a black point ' +
          'that follows the photo’s darkest level. ' +
          'Positive Whites in new edits follows RAWmakase’s measurement of Camera Raw: a stretch ' +
          'toward the photo’s brightest level. ' +
          'Export’s Resize to Fit sizes Dimensions, Megapixels, Percentage and Print size are RAWmakase’s: ' +
          'its sizes, with the long edge rounded first so a mode’s own edge comes out exact. ' +
          'Export’s Sharpen for is RAWmakase’s output sharpening: its Screen, Matte and Glossy ' +
          'strengths and its halo-limited unsharp mask on the luminance, run after the resize. ' +
          'A part added to an inverted mask acts on the mask as shown, as RAWmakase makes it. ' +
          'The histogram and the clipping warnings judge the photo in Melissa RGB, as RAWmakase ' +
          'and Lightroom judge it, so a saturated colour only the screen clips is not shown as clipped. ' +
          'The presets that come with Argentum (Color, Creative, B&W, ' +
          'Curve, Grain and Vignetting, 28 Lightroom XMP files) are RAWmakase’s, shipped ' +
          'unchanged. Lightroom 3 and 4 presets import as RAWmakase converts them, the way ' +
          'Lightroom 5 updates them to its current process. HEIC photos open as RAWmakase opens them: the file’s header read for its ' +
          'size, crop, turn and colour, and its pixels decoded by the system’s own HEVC decoder ' +
          '(Windows Imaging Component, macOS’s ImageIO, or libheif). When a graphics driver ' +
          'refuses a GPU device, the next backend is tried in RAWmakase’s order. A crash is recorded ' +
          'as RAWmakase records it, in a crash log kept for a bug report, named in a message on ' +
          'Windows. A DNG whose file says its distortion is already corrected gets none from a lens ' +
          'profile, by RAWmakase’s rule. ONNX Runtime’s telemetry is switched off as RAWmakase switches it off. A mask’s red ' +
          'overlay hides while a slider is dragged, and O alone turns it off, as RAWmakase does it. Hot ' +
          'pixels, single photosites stuck bright, are removed from a RAW by RAWmakase’s rule, which ' +
          'keeps stars and fine detail. RAWmakase is ' +
          'also where the ' +
          'comparison started. MIT.',
      },
      {
        name: 'RawTherapee',
        href: 'https://github.com/RawTherapee/RawTherapee',
        what:
          'DNG Standard’s tone curve is applied as RawTherapee applies a camera profile’s: to the ' +
          'largest and smallest channel, with the middle one kept between them ' +
          '(rtengine/curves.h). The curve itself is taken from RawTherapee’s rtengine/dcp.cc.',
      },
      {
        name: 'Adobe DNG SDK',
        href: 'https://helpx.adobe.com/camera-raw/digital-negative.html',
        what:
          'The default tone curve DNG Standard applies is the DNG SDK’s, copyright Adobe Inc., ' +
          'under the SDK’s licence. Argentum is not affiliated with or endorsed by Adobe.',
      },
    ],
  },
  {
    heading: 'Edit panel',
    entries: [
      {
        name: 'RAWmakase',
        href: 'https://github.com/pch/rawmakase',
        what:
          'The dot beside an edited section follows RAWmakase’s rule: a section’s settings and its switch, ' +
          'compared with what that photo starts as (PR 1777). MIT.',
      },
    ],
  },
  {
    heading: 'AI masks',
    entries: [
      {
        name: 'RAWmakase',
        href: 'https://github.com/pch/rawmakase',
        what:
          'Subject, Sky and Background are RAWmakase’s selection code (crates/rawmakase-inference ' +
          '@ 7c3c81a), taken whole: DETR finds the people, animals and sky, SAM 2.1 draws their ' +
          'outlines, and its edge refinement and its rule for where a sky stops are kept as ' +
          'written. MIT.',
      },
      {
        name: 'SAM 2.1 (Meta AI)',
        href: 'https://github.com/facebookresearch/sam2',
        what:
          'Segment Anything Model 2.1, Hiera small, draws the outline of each selection. ' +
          'Apache-2.0; ONNX export by the Hugging Face onnx-community.',
      },
      {
        name: 'DETR (Facebook AI Research)',
        href: 'https://github.com/facebookresearch/detr',
        what:
          'DETR ResNet-50 panoptic, trained on COCO, says where a photo’s people, animals and sky ' +
          'are. Apache-2.0; ONNX export by Xenova.',
      },
      {
        name: 'EfficientSAM3',
        href: 'https://github.com/SimonZeng7108/efficientsam3',
        what:
          'The Text mask finds what is typed with EfficientSAM3 EV-M, an image encoder, a text ' +
          'encoder and a decoder distilled from Meta’s SAM 3, reading the words through CLIP’s ' +
          'word list. Apache-2.0 as its authors publish it; SAM 3 itself is under Meta’s SAM ' +
          'License. The ONNX files and the code that runs them are RapidRAW 1.6.7’s. It also finds ' +
          'the faces for the Face mask.',
      },
      {
        name: 'MediaPipe (Google)',
        href: 'https://github.com/google-ai-edge/mediapipe',
        what:
          'The Face mask draws each face’s parts with MediaPipe’s face landmarks (478 points) and ' +
          'its selfie multiclass segmenter (hair, face and body skin). Apache-2.0. The ONNX files ' +
          'and the code that runs them are RapidRAW 1.6.7’s.',
      },
    ],
  },
  {
    heading: 'Edit panel groups',
    entries: [
      {
        name: 'RAWmakase',
        href: 'https://github.com/pch/rawmakase',
        what: 'The Edit panel’s groups follow the way RAWmakase groups its develop tools. MIT.',
      },
    ],
  },
  {
    heading: 'Camera profiles',
    blurb:
      'Argentum reads camera profiles but ships none — the free collections are ' +
      "published with their authors' individual permission rather than under a " +
      'licence that lets anyone else redistribute them.',
    entries: [
      {
        name: 'RawTherapee',
        href: 'https://github.com/RawTherapee/RawTherapee',
        what:
          'Publishes a collection of hand-made DCP camera profiles, contributed by ' +
          'their authors. When Argentum fetches a profile for your camera, it ' +
          'comes from there — from the project that published it, not from us.',
      },
    ],
  },
  {
    heading: 'AI enlargement and restoration',
    blurb: 'Local models, downloaded on first use and verified before inference.',
    entries: [
      {
        name: 'Real-ESRGAN',
        href: 'https://github.com/xinntao/Real-ESRGAN',
        what:
          'The open-source models behind Argentum’s local 2x and 4x photo enlargement. ' +
          'The original project is released under the BSD-3-Clause licence.',
      },
      {
        name: 'OmniLens',
        href: 'https://github.com/zju-jiangqi/OmniLens',
        what:
          'Restore’s model, by Qi Jiang and colleagues at Zhejiang University: a SwinIR network ' +
          '(Jingyun Liang et al.) trained on thousands of simulated lens designs, so it undoes the ' +
          'softness of a lens it has never seen. Apache-2.0.',
      },
      {
        name: 'FFTformer',
        href: 'https://github.com/kkkls/FFTformer',
        what:
          'Reduce shake’s model, by Lingshun Kong, Jinshan Pan and colleagues (CVPR 2023, MIT), ' +
          'trained on the RealBlur dataset by Jaesung Rim and colleagues (CC BY 4.0), fine-tuned ' +
          'and exported by RapidRAW, whose Shake Reduction (1.7.3) Argentum runs it with.',
      },
      {
        name: 'ONNX Runtime with DirectML',
        href: 'https://github.com/microsoft/onnxruntime',
        what:
          'Microsoft’s DirectML build of the runtime RapidRAW already uses. On Windows it is ' +
          'downloaded the first time you enlarge or restore a photo, and runs it on the ' +
          'graphics card. MIT licence.',
      },
    ],
  },
  {
    heading: 'Inherited with RapidRAW',
    blurb:
      'Argentum ships all of RapidRAW, so everything RapidRAW depends on, Argentum depends ' +
      'on too. These are its credits, repeated because they are just as true of this app.',
    entries: [
      {
        name: 'rawler',
        href: 'https://github.com/dnglab/dnglab',
        what: 'RAW decoding. The foundation everything else stands on.',
      },
      {
        name: 'lensfun',
        href: 'https://lensfun.github.io/',
        what: 'The lens correction library and its camera and lens database.',
      },
      {
        name: 'Segment Anything (SAM)',
        href: 'https://github.com/facebookresearch/segment-anything',
        what: 'The model that cuts out what a box is drawn around, for Quick Erase and Inpainting.',
      },
      {
        name: 'U²-Net',
        href: 'https://github.com/xuebinqin/U-2-Net',
        what: 'The architecture behind Foreground detection.',
      },
      {
        name: 'LaMa',
        href: 'https://github.com/advimman/lama',
        what: 'Inpainting: content-aware fill and object removal.',
      },
      {
        name: 'Depth Anything',
        what: 'Depth estimation, which drives the Depth mask, Lens blur and Fog.',
      },
      {
        name: 'NIND',
        what: 'The models behind AI noise reduction.',
      },
      {
        name: 'NegPy',
        href: 'https://github.com/marcinz606/NegPy',
        what: 'The approach the film-negative conversion is based on.',
      },
      {
        name: 'Spektrafilm — Andrea Volpato',
        what: 'The spectrally-based film emulation LUTs. Licensed CC BY-SA 4.0.',
      },
      {
        name: 'libgphoto2',
        href: 'https://github.com/gphoto/libgphoto2',
        what: 'Camera communication for tethering, only in builds from source for macOS and Linux.',
      },
    ],
  },
];
