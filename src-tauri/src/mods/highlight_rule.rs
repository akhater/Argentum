//! Which decode rule a photo renders with, and the mark that says so.
//!
//! Edits saved before the pull rebuild clipped highlights on the mosaic
//! (`highlights::recover` and `settle_blown`); edits made since take the pull
//! after demosaic (`highlight_pull.rs`). Edits made since the shadow rule also
//! keep the colour of pixels below black at very high ISO (rawler fork, from
//! RAWmakase 23d6c1c4), where those before clip each channel at zero. Edits
//! made since the demosaic rule are demosaiced by RapidRAW 1.7.0's
//! (`rr_demosaic.rs`), where those before take rawler's. Edits made since
//! the profile rule show a JPEG, TIFF, PNG or HEIC in the colour space its
//! profile names (`icc_input.rs`), where those before read a JPEG, TIFF or
//! PNG as sRGB and clip a HEIC's colours to 0..1 channel by channel. Edits
//! made since the linear rule read an EXR, a Radiance HDR or a float TIFF
//! with no profile (or a linear one) as the linear light it holds
//! (`icc_input::convert_linear_to_srgb`), where those before read its
//! numbers as sRGB-encoded. Edits made since the dark-green rule take
//! RapidRAW 1.7.2's fix to the demosaic's green near black (ffaa8793),
//! where those before keep 1.7.0's. Edits made since the tone rule take
//! Shadows and Highlights by RAWmakase's rule (`local_tone.rs`), where those
//! before take RapidRAW's. Edits made since the lens rule take RapidRAW
//! f9d95eaa7's lens geometry (`lens_radial.rs`, `lens_auto_crop.rs`), where
//! those before keep 1.6.6's crop. Edits made since the baseline rule take
//! RAWmakase 0.12.0's camera exposure offsets and Fuji-ish offsets
//! (`dng_baseline.tsv`, `rm_film_looks.tsv`), where those before keep the
//! offsets of the releases before (the tables' `before` lines). Edits made
//! since the skies rule read Shadows and Highlights with RAWmakase v0.12.0's
//! refit (01ba9a5d), where those before keep v0.11.0's weights
//! (`rm_local_tone::Fit`). A float RAW's highlights (an HDR or panorama merge saved as a float DNG)
//! are left as they were merged (RapidRAW 3bb441705, `decode.rs`) in every
//! edit: the float rule, which kept the old judging for edits before it, is
//! retired, and its mark reads as the rule before it (`RETIRED`). Edits made since the dehaze rule take
//! Dehaze by RAWmakase's haze model (`dehaze.rs`), where those before take
//! RapidRAW's. Edits made since the blacks rule take negative Blacks as Camera
//! Raw's black point that follows the photo's darkest level (`blacks.rs`),
//! where those before take RapidRAW's. Edits made since the framing rule frame
//! Sony's tables standing in for a lens profile as that profile is framed
//! (RAWmakase e5279390f, `lens_builtin.rs`), where those before keep the
//! camera's framing. Edits made since the whites rule take positive Whites as
//! Camera Raw's stretch toward the photo's brightest level (`whites.rs`), where
//! those before take RapidRAW's. Edits made since the white roll rule place
//! negative Blacks' input through Camera Raw's default white curve as well
//! (`blacks.rs`), where those since the blacks rule read the default black alone.
//! Edits made since the fringe rule shift red and blue by the manual Chromatic
//! Aberration sliders in fractions of a pixel (RapidRAW 68504f7f8, `manual_ca.rs`),
//! where those before shift them by whole pixels. Edits made since the mask tone
//! rule take a mask's Shadows and Highlights through Camera Raw's mask curve
//! (RAWmakase 992eabdc, `local_tone.rs`), where those before add them as they are.
//! Edits made since the gamut rule keep the hue of a measured colour the camera
//! matrix puts outside ProPhoto, pulled toward grey (`gamut_hue.rs`, RAWmakase
//! 51416770), where those before clip each channel at zero. An edit keeps the look it was made with.
//!
//! WHY THE MARK IS THE PHOTO'S, NOT THE EDIT'S
//!
//! Most of the rule runs in the decode, and the decode is the file's: cached in
//! memory under the file and its decode settings (`cache_utils::
//! DecodeFingerprint`), shared by the editor, the thumbnail, the export and
//! every virtual copy. So the mark sits at the top of the photo's own sidecar,
//! beside its rating, not in its adjustments: copy settings, presets, sync and
//! Reset never carry it to another photo, and the decode reads it from the
//! file it is decoding. A photo with no sidecar has no edit to keep, and takes
//! the latest rule; so does one whose sidecar holds only its rating, flag,
//! colour label or tags (`ImageMetadata::holds_no_edit`), whatever mark it
//! carries: there is no look to keep, and it renders like an untouched photo.
//! Unless one of its virtual copies holds an edit: the copies share the
//! photo's decode and its mark, so then the mark is kept, as for an edit.
//!
//! Every write of a photo's own sidecar stamps it from what the sidecar on
//! disk said before (`stamped`), so a photo never changes rule while its
//! sidecar holds an edit. One that holds no edit yet is stamped with the
//! latest rule, the one it was shown by; and so is it before the first of
//! its virtual copies to hold an edit is saved (`keep_for_copy`), so that
//! edit keeps the rule it was made by. One that is written back to nothing
//! at all (no edit, no rating, no tags) loses its sidecar, as before, and
//! starts again as new.

use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};
use serde_json::Value;

use crate::mods::stamped_cache::{PHOTO_FACTS_KEPT, StampedCache};

/// The sidecars read for renders, as they are now. A save never takes one
/// from here (`stamped`).
static RULES: StampedCache<Reading> = StampedCache::new(PHOTO_FACTS_KEPT);

/// Each folder's virtual copies' sidecars, as the folder is now: listed again
/// once a file is made, renamed or removed there.
static COPIES: StampedCache<Vec<(String, PathBuf)>> = StampedCache::new(PHOTO_FACTS_KEPT);

/// What a photo's own sidecar says for its renders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Reading {
    /// No sidecar: a new photo.
    New,
    /// A sidecar holding no edit (`ImageMetadata::holds_no_edit`), and the
    /// rule its mark names: no look to keep, unless a virtual copy holds one
    /// (`with_copies`).
    Unedited(Rule),
    /// An edit, rendered by the rule its mark names.
    Edited(Rule),
}

impl Reading {
    fn rule(self) -> Rule {
        match self {
            Reading::Edited(rule) => rule,
            Reading::New | Reading::Unedited(_) => Rule::LATEST,
        }
    }
}

/// The rule an edit renders its clipped highlights and its deep shadows with.
/// In the order they came: each does everything the ones before it do.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(into = "&'static str", try_from = "String")]
pub enum Rule {
    /// The rule before the pull: rebuilt on the mosaic from the photo's highlight colour.
    /// Never written: a sidecar without the mark means this.
    Rebuild,
    /// RAWmakase's pull towards the other channels, after demosaic.
    Pull,
    /// The pull, and pixels below black keep their own colour instead of each
    /// channel being clipped at zero (RAWmakase 23d6c1c4, in the rawler fork).
    PullShadows,
    /// The pull and the shadows, demosaiced by RapidRAW 1.7.0's RCD and
    /// residual interpolation, or Markesteijn on X-Trans (`rr_demosaic.rs`).
    PullShadowsDemosaic,
    /// All of the above, and a non-RAW photo's embedded colour profile (or
    /// EXIF's Adobe RGB) converted to sRGB (`icc_input.rs`).
    PullShadowsDemosaicProfiles,
    /// All of the above, and an EXR, Radiance HDR or float TIFF with no
    /// profile, or a linear one, read as linear light (`icc_input.rs`).
    PullShadowsDemosaicProfilesLinear,
    /// All of the above, and the demosaic's green near black as RapidRAW
    /// 1.7.2 fixed it (ffaa8793): no longer too dark in flat deep shadows.
    PullShadowsDemosaicProfilesLinearDarkGreen,
    /// All of the above, and Shadows and Highlights by RAWmakase's rule
    /// (`local_tone.rs`), where those before take RapidRAW's. It renders in
    /// the shader, not in the decode.
    PullShadowsDemosaicProfilesLinearDarkGreenTone,
    /// All of the above, and the lens geometry of RapidRAW f9d95eaa7
    /// (`lens_radial.rs`, `lens_auto_crop.rs`). It renders in the geometry
    /// warp, not in the decode.
    PullShadowsDemosaicProfilesLinearDarkGreenToneLens,
    /// All of the above, and the camera table's exposure offsets of RAWmakase
    /// 0.12.0 with its Fuji-ish offsets (RAWmakase 0ac36b7d, d67b5602), where
    /// those before keep 0.7.2's and 0.11.0's. It renders in the tone curve,
    /// not in the decode.
    PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselines,
    /// All of the above, and Shadows and Highlights read with RAWmakase
    /// v0.12.0's refit (01ba9a5d), which no longer darkens bright and clipped
    /// skies at Highlights −100 more than Camera Raw. It renders in the
    /// shader, not in the decode.
    PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkies,
    /// All of the above, and Dehaze by RAWmakase's haze model (`dehaze.rs`,
    /// a42d327a), where those before take RapidRAW's. It renders in the
    /// shader, not in the decode.
    PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehaze,
    /// All of the above, and negative Blacks as Camera Raw 18.7's black point
    /// that follows the photo's darkest level (`blacks.rs`, from RAWmakase
    /// v0.12.1's tables), where those before take RapidRAW's. It renders in the
    /// shader, not in the decode.
    PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacks,
    /// All of the above, and Sony's tables standing in for a lens profile
    /// framed as that profile is, zoomed out until the edge touches (RAWmakase
    /// e5279390f, `lens_builtin.rs`), where those before keep the camera's
    /// framing, which never zooms out. It renders in the geometry warp, not in
    /// the decode.
    PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFraming,
    /// All of the above, and positive Whites as Camera Raw 18.7's stretch toward
    /// the photo's brightest level (`whites.rs`, from RAWmakase v0.12.1's
    /// tables), where those before take RapidRAW's. It renders in the shader, not
    /// in the decode.
    PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhites,
    /// All of the above, and negative Blacks reading its input where Camera Raw's
    /// default render puts it, its default white curve included (`blacks.rs`),
    /// where those before read the default black alone. It renders in the shader,
    /// not in the decode.
    PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRoll,
    /// All of the above, and the manual Chromatic Aberration sliders shifting red and
    /// blue by fractions of a pixel (RapidRAW 68504f7f8, `manual_ca.rs`), where those
    /// before shift them by whole pixels. It renders in the shader, not in the decode.
    PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringe,
    /// All of the above, and a mask's Shadows and Highlights through Camera Raw's mask
    /// curve (RAWmakase 992eabdc, `local_tone.rs` `mask_tone`), where those before add
    /// them to the global sliders as they are. It renders in the shader, not in the
    /// decode.
    PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskTone,
    /// All of the above, and a measured colour the camera matrix puts outside
    /// ProPhoto keeps its hue, pulled toward the grey of its largest channel (`gamut_hue.rs`,
    /// RAWmakase 51416770), where those before clip each channel at zero. It is the
    /// decode's: it has a decode key of its own.
    PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskToneGamut,
}

/// The word each rule is written as in a sidecar, in the order of [`Rule`].
const MARKS: [(Rule, &str); Rule::LATEST as usize + 1] = [
    (Rule::Rebuild, "rebuild"),
    (Rule::Pull, "pull"),
    (Rule::PullShadows, "pull-shadows"),
    (Rule::PullShadowsDemosaic, "pull-shadows-demosaic"),
    (
        Rule::PullShadowsDemosaicProfiles,
        "pull-shadows-demosaic-profiles",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinear,
        "pull-shadows-demosaic-profiles-linear",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreen,
        "pull-shadows-demosaic-profiles-linear-dark-green",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenTone,
        "pull-shadows-demosaic-profiles-linear-dark-green-tone",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLens,
        "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselines,
        "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkies,
        "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehaze,
        "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacks,
        "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze-blacks",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFraming,
        "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze-blacks-framing",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhites,
        "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze-blacks-framing-whites",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRoll,
        "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze-blacks-framing-whites-white-roll",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringe,
        "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze-blacks-framing-whites-white-roll-fringe",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskTone,
        "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze-blacks-framing-whites-white-roll-fringe-mask-tone",
    ),
    (
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskToneGamut,
        "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze-blacks-framing-whites-white-roll-fringe-mask-tone-gamut",
    ),
];

/// Marks of rules that are retired, each read as the rule before it: that rule
/// plus the fix the retired one made, which every edit has now. Old sidecars
/// still hold these words; nothing writes them.
const RETIRED: [(&str, &str); 1] = [(
    "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats",
    "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies",
)];

impl From<Rule> for &'static str {
    fn from(rule: Rule) -> Self {
        MARKS[rule as usize].1
    }
}

impl TryFrom<String> for Rule {
    type Error = String;

    fn try_from(mark: String) -> Result<Self, Self::Error> {
        Rule::of_mark(&mark).ok_or_else(|| format!("unknown highlight rule: {mark}"))
    }
}

impl Rule {
    /// The rule of a photo with no edit yet.
    pub const LATEST: Rule =
        Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskToneGamut;

    /// Clipped highlights are pulled after demosaic.
    pub fn pulls(self) -> bool {
        self >= Rule::Pull
    }

    /// Pixels below black keep their colour.
    pub fn keeps_shadow_colour(self) -> bool {
        self >= Rule::PullShadows
    }

    /// The full-size picture is demosaiced by RapidRAW 1.7.0's.
    pub fn demosaics_rapidraw(self) -> bool {
        self >= Rule::PullShadowsDemosaic
    }

    /// A non-RAW photo's colour profile is read (`icc_input.rs`).
    pub fn reads_colour_profiles(self) -> bool {
        self >= Rule::PullShadowsDemosaicProfiles
    }

    /// An EXR, Radiance HDR or float TIFF with no profile, or a linear one,
    /// is read as linear light (`icc_input::convert_linear_to_srgb`).
    pub fn reads_linear_floats(self) -> bool {
        self >= Rule::PullShadowsDemosaicProfilesLinear
    }

    /// The demosaic's green near black is RapidRAW 1.7.2's (ffaa8793).
    pub fn fixes_dark_green(self) -> bool {
        self >= Rule::PullShadowsDemosaicProfilesLinearDarkGreen
    }

    /// Shadows and Highlights are RAWmakase's (`local_tone.rs`).
    pub fn tones_by_rule(self) -> bool {
        self >= Rule::PullShadowsDemosaicProfilesLinearDarkGreenTone
    }

    /// The lens geometry is RapidRAW f9d95eaa7's (`lens_radial.rs`).
    pub fn exact_lens_geometry(self) -> bool {
        self >= Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLens
    }

    /// The exposure offsets are RAWmakase 0.12.0's: the tables' rows, not
    /// their `before` lines (`dng_standard`, `fuji_ish`).
    pub fn takes_new_baselines(self) -> bool {
        self >= Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselines
    }

    /// Shadows and Highlights read RAWmakase v0.12.0's refit (01ba9a5d).
    pub fn refits_skies(self) -> bool {
        self >= Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkies
    }

    /// Dehaze is RAWmakase's haze model (`dehaze.rs`).
    pub fn dehazes_by_rule(self) -> bool {
        self >= Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehaze
    }

    /// Negative Blacks is Camera Raw's black point (`blacks.rs`).
    pub fn blacks_by_rule(self) -> bool {
        self >= Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacks
    }

    /// Sony's tables standing in for a lens profile are framed as that
    /// profile (RAWmakase e5279390f, `lens_builtin.rs`).
    pub fn frames_stand_ins_as_profiles(self) -> bool {
        self >= Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFraming
    }

    /// Positive Whites is Camera Raw's stretch (`whites.rs`).
    pub fn whites_by_rule(self) -> bool {
        self >= Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhites
    }

    /// Negative Blacks reads its input through Camera Raw's default white curve
    /// (`blacks.rs`).
    pub fn rolls_blacks(self) -> bool {
        self >= Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRoll
    }

    /// The manual Chromatic Aberration sliders shift red and blue by fractions of a
    /// pixel (RapidRAW 68504f7f8, `manual_ca.rs`).
    pub fn shifts_fringe_by_fractions(self) -> bool {
        self >= Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringe
    }

    /// A mask's Shadows and Highlights go through Camera Raw's mask curve (RAWmakase
    /// 992eabdc, `local_tone::mask_tone`).
    pub fn curves_mask_tone(self) -> bool {
        self >= Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskTone
    }

    /// A measured colour the camera matrix puts outside ProPhoto keeps its hue, pulled
    /// toward grey (`gamut_hue::into_gamut`, RAWmakase 51416770).
    pub fn keeps_gamut_hue(self) -> bool {
        self >= Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskToneGamut
    }

    /// The part of the rule the decode reads: the rules from tone to mask tone
    /// render in the shader, the warp or the tone curve, so a photo under
    /// them decodes as under dark-green, and its decode keeps that cache key
    /// (`cache_utils::DecodeFingerprint`). The gamut rule is the decode's.
    pub fn decode(self) -> Rule {
        if self.keeps_gamut_hue() {
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskToneGamut
        } else {
            self.min(Rule::PullShadowsDemosaicProfilesLinearDarkGreen)
        }
    }

    /// The rule a stored mark names; none for a word this version does not know.
    fn of_mark(mark: &str) -> Option<Rule> {
        let mark = RETIRED
            .iter()
            .find(|(old, _)| *old == mark)
            .map_or(mark, |(_, now)| *now);
        MARKS
            .iter()
            .find(|(_, word)| *word == mark)
            .map(|(rule, _)| *rule)
    }
}

/// The key the mark is stored under, at the top of a sidecar.
pub const KEY: &str = "agHighlights";

/// The rule of the photo at `photo` (a file, or a virtual copy's path): its
/// own sidecar's (`photo_reading`). The latest when it has none or nothing
/// says which photo. One whose sidecars cannot be read even after waiting out
/// a hold is taken as the rebuild for this render (a decode cannot wait for
/// it), and said in the log; a save never takes this guess (`stamped`).
pub fn rule_for(photo: Option<&str>) -> Rule {
    let Some(photo) = photo else {
        return Rule::LATEST;
    };
    photo_reading(photo).map(Reading::rule).unwrap_or_else(|e| {
        log::warn!("the edit rule of {photo} can't be read now ({e}); rendering by the rebuild");
        Rule::Rebuild
    })
}

/// `rule_for` for a result that is kept (an export, a thumbnail): an error
/// when the sidecar cannot be read now, never a guess. Ask before anything
/// renders: the rule read here is the one the renders after it get.
pub fn kept_rule_for(photo: &str) -> std::io::Result<Rule> {
    photo_reading(photo).map(Reading::rule)
}

/// What a thumbnail's cache key carries of the rule of `photo`
/// (`file_management::compute_thumbnail_cache_hash`): the latest rule's mark
/// when its own sidecar holds no edit and no virtual copy keeps its mark
/// (`with_copies`), nothing otherwise. Such a photo's rule
/// moves with each release's latest while its sidecar's bytes stay, so its
/// thumbnail is drawn again once when that happens, then kept. An edit's rule
/// never moves while its sidecar stands, and a photo with no sidecar is drawn
/// again by `cache_version::PIPELINE`, so their keys stay as they were. An
/// error when the sidecar cannot be read now, as `kept_rule_for`.
pub fn thumbnail_key(photo: &str) -> std::io::Result<String> {
    Ok(match photo_reading(photo)? {
        Reading::Unedited(_) => format!("rule:{:?}", Rule::LATEST),
        Reading::New | Reading::Edited(_) => String::new(),
    })
}

/// What the photo at `photo` (a file, or a virtual copy's path) says for its
/// renders: its own sidecar, with its virtual copies' (`with_copies`), each
/// read once for as long as it stays as it is.
fn photo_reading(photo: &str) -> std::io::Result<Reading> {
    let (source, _) = crate::file_management::split_virtual_path(photo);
    let source = Path::new(source);
    let own = cached_reading(&crate::file_management::sidecar_for(source, None))?;
    with_copies(source, own, Kept::Yes)
}

/// Whether a reading may come from the caches (a render), or is read from
/// disk as it is now (a save).
#[derive(Clone, Copy)]
enum Kept {
    Yes,
    No,
}

/// `own`, what the own sidecar of `photo` says, with what its virtual copies
/// say: a sidecar holding no edit keeps its mark while a copy holds an edit,
/// as an edit does. The copies are looked at only when that changes the
/// rule. One that cannot be read now is an error, as the photo's own.
fn with_copies(photo: &Path, own: Reading, kept: Kept) -> std::io::Result<Reading> {
    match own {
        Reading::Unedited(mark) if mark != Rule::LATEST && a_copy_holds_an_edit(photo, kept)? => {
            Ok(Reading::Edited(mark))
        }
        own => Ok(own),
    }
}

/// Whether a virtual copy of `photo` holds an edit: its folder's copies
/// (`file_management::virtual_copy_sidecars_in`), and what each one's
/// sidecar says.
fn a_copy_holds_an_edit(photo: &Path, kept: Kept) -> std::io::Result<bool> {
    let (Some(folder), Some(name)) = (photo.parent(), photo.file_name()) else {
        return Ok(false);
    };
    let folder = if folder.as_os_str().is_empty() {
        Path::new(".")
    } else {
        folder
    };
    let name = name.to_string_lossy();
    let list = || crate::file_management::virtual_copy_sidecars_in(folder);
    let copies = match kept {
        Kept::Yes => COPIES
            .get_or_read(folder, || list().map_err(|e| e.to_string()))
            .map_err(std::io::Error::other)?,
        Kept::No => list()?,
    };
    for (_, sidecar) in copies.iter().filter(|(of, _)| *of == name) {
        let reading = match kept {
            Kept::Yes => cached_reading(sidecar)?,
            Kept::No => read_sidecar(sidecar)?,
        };
        if matches!(reading, Reading::Edited(_)) {
            return Ok(true);
        }
    }
    Ok(false)
}

/// What `sidecar` says, read once for as long as the file stays as it is.
fn cached_reading(sidecar: &Path) -> std::io::Result<Reading> {
    let read = || read_sidecar(sidecar).map_err(|e| e.to_string());
    RULES
        .get_or_read(sidecar, read)
        .map_err(std::io::Error::other)
}

/// The rule a photo's own sidecar at `sidecar` says: the latest when there is
/// none, or when it holds no edit. A sidecar that reads but does not parse (or
/// names a rule this version does not know) was still an edit, saved before or
/// by something else, and keeps the rebuild. One that cannot be read now, held
/// by another process past the wait (`atomic_write::read_to_string_waiting`)
/// or not readable at all, is an error: what it says is not known.
#[cfg(test)]
pub fn read_rule(sidecar: &Path) -> std::io::Result<Rule> {
    read_sidecar(sidecar).map(Reading::rule)
}

/// What a photo's own sidecar at `sidecar` says (`read_rule`).
fn read_sidecar(sidecar: &Path) -> std::io::Result<Reading> {
    #[cfg(test)]
    tests::READS.set(tests::READS.get() + 1);
    match crate::mods::atomic_write::read_to_string_waiting(sidecar) {
        Ok(text) => Ok(reading_of_text(&text)),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(Reading::New),
        // Not UTF-8: read, and not an edit this version can parse.
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => Ok(Reading::Edited(Rule::Rebuild)),
        Err(e) => Err(e),
    }
}

/// What a sidecar's text says: no edit, or an edit and its rule. Only a
/// sidecar that parses whole can be known to hold no edit.
fn reading_of_text(text: &str) -> Reading {
    match serde_json::from_str::<crate::image_processing::ImageMetadata>(text) {
        Ok(sidecar) if sidecar.holds_no_edit() => Reading::Unedited(rule_of_text(text)),
        _ => Reading::Edited(rule_of_text(text)),
    }
}

/// The rule a sidecar's text says.
fn rule_of_text(text: &str) -> Rule {
    mark_of_text(text)
        .as_ref()
        .and_then(Value::as_str)
        .and_then(Rule::of_mark)
        .unwrap_or(Rule::Rebuild)
}

/// The mark a sidecar's text holds, as it is written there, known to this
/// version or not.
fn mark_of_text(text: &str) -> Option<Value> {
    // Most sidecars predate the mark, and some hold a long History: the key
    // is looked for before anything is parsed.
    if !text.contains(KEY) {
        return None;
    }
    #[derive(Deserialize)]
    struct Marked {
        #[serde(rename = "agHighlights")]
        mark: Option<Value>,
    }
    serde_json::from_str::<Marked>(text).ok()?.mark
}

/// The mark a write of a photo's own sidecar at `sidecar` carries, whatever
/// the edit being written came with: the one the sidecar there now holds, as it
/// is (a newer release's survives a save here), the latest rule's when there is
/// no sidecar or it holds no edit and no virtual copy does (the rule it was
/// shown by), and none when it holds none (the rebuild). A sidecar that cannot
/// be read now, the photo's or a copy's, is an error, and the save with it:
/// written without its mark, the edit would take the rebuild for good.
pub fn stamped(sidecar: &Path) -> std::io::Result<Option<Value>> {
    // `IMG.CR3.agdata` is the own sidecar of `IMG.CR3`.
    let photo = sidecar.with_extension("");
    let latest = || {
        serde_json::to_value(Rule::LATEST)
            .map(Some)
            .map_err(std::io::Error::other)
    };
    match crate::mods::atomic_write::read_to_string_waiting(sidecar) {
        Ok(text) => match with_copies(&photo, reading_of_text(&text), Kept::No)? {
            Reading::Unedited(_) => latest(),
            Reading::New | Reading::Edited(_) => Ok(mark_of_text(&text)),
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => latest(),
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => Ok(None),
        Err(e) => Err(e),
    }
}

/// Before the sidecar at `copy` of a virtual copy of `photo` is saved with
/// an edit: when it is the first of the copies to hold one, and the photo's own
/// sidecar holds none and is marked by an older rule, that sidecar is stamped
/// with the latest rule (`stamped`), the one the copy was shown by, so the
/// edit keeps it. The copy's save goes on when this cannot be done (a sidecar
/// that cannot be read, or another pass writing the photo's), said in the log.
pub fn keep_for_copy(photo: &Path, copy: &Path) {
    if let Err(e) = stamp_for_copy(photo, copy) {
        log::warn!(
            "the edit rule of {} can't be kept for its virtual copy now ({e})",
            photo.display()
        );
    }
}

fn stamp_for_copy(photo: &Path, copy: &Path) -> std::io::Result<()> {
    let own = crate::file_management::sidecar_for(photo, None);
    let _own = crate::mods::write_locks::lock_sidecar_beside(copy, &own)?;
    let text = match crate::mods::atomic_write::read_to_string_waiting(&own) {
        Ok(text) => text,
        // None: the copy follows the latest rule, as a new photo.
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(()),
        // Not UTF-8: an edit, which keeps its rule.
        Err(e) if e.kind() == std::io::ErrorKind::InvalidData => return Ok(()),
        Err(e) => return Err(e),
    };
    // An edit keeps its rule; so does a copy's edit already there.
    let Reading::Unedited(mark) = reading_of_text(&text) else {
        return Ok(());
    };
    if mark == Rule::LATEST || a_copy_holds_an_edit(photo, Kept::No)? {
        return Ok(());
    }
    let metadata = serde_json::from_str(&text).map_err(std::io::Error::other)?;
    crate::exif_processing::write_sidecar(&own, photo, &metadata)
}

#[cfg(test)]
mod tests {
    use super::*;

    thread_local! {
        /// The sidecar reads `read_rule` made on this thread.
        pub(super) static READS: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
    }

    /// The mark `rule` is written as.
    fn word(rule: Rule) -> Option<Value> {
        serde_json::to_value(rule).ok()
    }

    fn scratch() -> tempfile::TempDir {
        tempfile::tempdir().expect("scratch")
    }

    /// Every mark, as sidecars hold it: written, read back, and found by `of_mark`.
    #[test]
    fn every_mark_is_written_and_read_as_it_was() {
        let marks = [
            (Rule::Rebuild, "rebuild"),
            (Rule::Pull, "pull"),
            (Rule::PullShadows, "pull-shadows"),
            (Rule::PullShadowsDemosaic, "pull-shadows-demosaic"),
            (Rule::PullShadowsDemosaicProfiles, "pull-shadows-demosaic-profiles"),
            (Rule::PullShadowsDemosaicProfilesLinear, "pull-shadows-demosaic-profiles-linear"),
            (Rule::PullShadowsDemosaicProfilesLinearDarkGreen, "pull-shadows-demosaic-profiles-linear-dark-green"),
            (Rule::PullShadowsDemosaicProfilesLinearDarkGreenTone, "pull-shadows-demosaic-profiles-linear-dark-green-tone"),
            (Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLens, "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens"),
            (Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselines, "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines"),
            (Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkies, "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies"),
            (Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehaze, "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze"),
            (Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacks, "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze-blacks"),
            (Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFraming, "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze-blacks-framing"),
            (Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhites, "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze-blacks-framing-whites"),
            (Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRoll, "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze-blacks-framing-whites-white-roll"),
            (Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringe, "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze-blacks-framing-whites-white-roll-fringe"),
            (Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskTone, "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze-blacks-framing-whites-white-roll-fringe-mask-tone"),
            (Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskToneGamut, "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze-blacks-framing-whites-white-roll-fringe-mask-tone-gamut"),
        ];
        assert_eq!(marks.len(), Rule::LATEST as usize + 1);
        for (rule, mark) in marks {
            assert_eq!(serde_json::to_value(rule).unwrap(), mark);
            assert_eq!(
                serde_json::from_value::<Rule>(Value::from(mark)).unwrap(),
                rule
            );
            // A mark read from a sidecar's text; anything unknown is the rebuild.
            assert_eq!(Rule::of_mark(mark).unwrap_or(Rule::Rebuild), rule);
        }
        assert_eq!(Rule::of_mark("later"), None);
        assert!(serde_json::from_value::<Rule>(Value::from("later")).is_err());
    }

    /// A sidecar stored with the float rule's mark, retired, loads as the rule
    /// before it, and its edit is kept as an edit.
    #[test]
    fn the_retired_float_mark_reads_as_the_skies_rule() {
        const SKIES: Rule = Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkies;
        const MARK: &str =
            "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats";
        assert_eq!(Rule::of_mark(MARK), Some(SKIES));
        let text = format!(
            r#"{{"version":1,"rating":0,"adjustments":{{"exposure":1}},"agHighlights":"{MARK}"}}"#
        );
        assert_eq!(reading_of_text(&text), Reading::Edited(SKIES));
        // Nothing writes it back as another word.
        assert_eq!(mark_of_text(&text), Some(Value::from(MARK)));
        // The fix it made is every edit's now: a float RAW's highlights are
        // judged by no rule (`decode::on_raw_decoded`).
        assert!(!SKIES.dehazes_by_rule());
    }

    #[test]
    fn a_photo_with_no_sidecar_takes_the_latest_rule() {
        let tmp = scratch();
        let dir = tmp.path();
        let photo = dir.join("IMG_1.CR3");
        assert_eq!(
            rule_for(Some(&photo.to_string_lossy())),
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskToneGamut
        );
        assert_eq!(
            rule_for(None),
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskToneGamut
        );
        assert!(
            Rule::LATEST.pulls()
                && Rule::LATEST.keeps_shadow_colour()
                && Rule::LATEST.demosaics_rapidraw()
                && Rule::LATEST.reads_colour_profiles()
                && Rule::LATEST.reads_linear_floats()
                && Rule::LATEST.fixes_dark_green()
                && Rule::LATEST.tones_by_rule()
                && Rule::LATEST.exact_lens_geometry()
                && Rule::LATEST.takes_new_baselines()
                && Rule::LATEST.refits_skies()
                && Rule::LATEST.dehazes_by_rule()
                && Rule::LATEST.blacks_by_rule()
                && Rule::LATEST.frames_stand_ins_as_profiles()
                && Rule::LATEST.whites_by_rule()
                && Rule::LATEST.rolls_blacks()
                && Rule::LATEST.shifts_fringe_by_fractions()
                && Rule::LATEST.curves_mask_tone()
                && Rule::LATEST.keeps_gamut_hue()
        );
        assert!(Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskTone.curves_mask_tone() && !Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskTone.keeps_gamut_hue());
        assert!(Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringe.shifts_fringe_by_fractions() && !Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringe.curves_mask_tone());
        assert!(Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRoll.rolls_blacks() && !Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRoll.shifts_fringe_by_fractions());
        assert!(
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacks.blacks_by_rule()
                && !Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacks.frames_stand_ins_as_profiles()
        );
        assert!(Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFraming.frames_stand_ins_as_profiles() && !Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFraming.whites_by_rule());
        assert!(Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhites.whites_by_rule() && !Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhites.rolls_blacks());
        assert!(
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehaze.dehazes_by_rule()
                && !Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehaze.blacks_by_rule()
        );
        assert!(
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkies.refits_skies()
                && !Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkies
                    .dehazes_by_rule()
        );
        // The gamut rule is the decode's: it has a decode key of its own,
        // while the shader's rules before it decode as dark-green.
        assert_eq!(Rule::LATEST.decode(), Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskToneGamut);
        // The rules from dehaze to mask tone render in the shader: they decode as dark-green.
        assert_eq!(
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskTone.decode(),
            Rule::PullShadowsDemosaicProfilesLinearDarkGreen
        );
        assert_eq!(
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkies.decode(),
            Rule::PullShadowsDemosaicProfilesLinearDarkGreen
        );
        assert!(
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselines.tones_by_rule()
                && !Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselines
                    .refits_skies()
        );
        assert!(
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLens.exact_lens_geometry()
                && !Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLens.takes_new_baselines()
        );
        assert!(
            Rule::PullShadowsDemosaicProfilesLinearDarkGreen.fixes_dark_green()
                && !Rule::PullShadowsDemosaicProfilesLinearDarkGreen.tones_by_rule()
        );
        // The tone rule renders in the shader: the decode reads the rule before it.
        assert_eq!(
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenTone.decode(),
            Rule::PullShadowsDemosaicProfilesLinearDarkGreen
        );
        assert_eq!(Rule::PullShadows.decode(), Rule::PullShadows);
        assert!(
            Rule::PullShadowsDemosaicProfilesLinear.reads_linear_floats()
                && !Rule::PullShadowsDemosaicProfilesLinear.fixes_dark_green()
        );
        assert!(
            Rule::PullShadowsDemosaicProfiles.reads_colour_profiles()
                && !Rule::PullShadowsDemosaicProfiles.reads_linear_floats()
        );
        assert!(
            Rule::PullShadowsDemosaic.demosaics_rapidraw()
                && !Rule::PullShadowsDemosaic.reads_colour_profiles()
        );
        assert!(
            Rule::PullShadows.pulls()
                && Rule::PullShadows.keeps_shadow_colour()
                && !Rule::PullShadows.demosaics_rapidraw()
        );
        assert!(Rule::Pull.pulls() && !Rule::Pull.keeps_shadow_colour());
        assert!(!Rule::Rebuild.pulls() && !Rule::Rebuild.keeps_shadow_colour());
    }

    #[test]
    fn a_sidecar_saved_before_keeps_the_rebuild() {
        let tmp = scratch();
        let dir = tmp.path();
        let photo = dir.join("IMG_2.CR3");
        let sidecar = crate::file_management::sidecar_for(&photo, None);
        std::fs::write(
            &sidecar,
            r#"{"version":1,"rating":3,"adjustments":{"exposure":1}}"#,
        )
        .unwrap();
        assert_eq!(rule_for(Some(&photo.to_string_lossy())), Rule::Rebuild);
        assert_eq!(stamped(&sidecar).unwrap(), None);
        // Unreadable is an edit too.
        std::fs::write(&sidecar, "{ not json").unwrap();
        assert_eq!(rule_for(Some(&photo.to_string_lossy())), Rule::Rebuild);
    }

    #[test]
    fn a_marked_sidecar_takes_the_pull_and_its_virtual_copies_follow_the_photo() {
        let tmp = scratch();
        let dir = tmp.path();
        let photo = dir.join("IMG_3.CR3");
        let sidecar = crate::file_management::sidecar_for(&photo, None);
        std::fs::write(
            &sidecar,
            r#"{"version":1,"rating":0,"adjustments":{},"agHighlights":"pull"}"#,
        )
        .unwrap();
        let path = photo.to_string_lossy().to_string();
        assert_eq!(rule_for(Some(&path)), Rule::Pull);
        assert_eq!(stamped(&sidecar).unwrap(), word(Rule::Pull));
        let copy = format!("{path}{}abc123", crate::file_management::VIRTUAL_COPY);
        assert_eq!(rule_for(Some(&copy)), Rule::Pull);
        // An edit made since the shadow rule keeps it.
        std::fs::write(
            &sidecar,
            r#"{"version":1,"rating":0,"adjustments":{},"agHighlights":"pull-shadows"}"#,
        )
        .unwrap();
        assert_eq!(rule_for(Some(&path)), Rule::PullShadows);
        assert_eq!(stamped(&sidecar).unwrap(), word(Rule::PullShadows));
        assert_eq!(rule_for(Some(&copy)), Rule::PullShadows);
        // And one made since the demosaic rule keeps that.
        std::fs::write(
            &sidecar,
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic"}"#,
        )
        .unwrap();
        assert_eq!(rule_for(Some(&path)), Rule::PullShadowsDemosaic);
        assert_eq!(stamped(&sidecar).unwrap(), word(Rule::PullShadowsDemosaic));
        // And one made since the profile rule keeps that.
        std::fs::write(
            &sidecar,
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic-profiles"}"#,
        )
        .unwrap();
        assert_eq!(rule_for(Some(&path)), Rule::PullShadowsDemosaicProfiles);
        assert_eq!(
            stamped(&sidecar).unwrap(),
            word(Rule::PullShadowsDemosaicProfiles)
        );
        // And one made since the linear rule keeps that.
        std::fs::write(
            &sidecar,
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic-profiles-linear"}"#,
        )
        .unwrap();
        assert_eq!(
            rule_for(Some(&path)),
            Rule::PullShadowsDemosaicProfilesLinear
        );
        assert_eq!(
            stamped(&sidecar).unwrap(),
            word(Rule::PullShadowsDemosaicProfilesLinear)
        );
        // And one made since the dark-green rule keeps that.
        std::fs::write(
            &sidecar,
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic-profiles-linear-dark-green"}"#,
        )
        .unwrap();
        assert_eq!(
            rule_for(Some(&path)),
            Rule::PullShadowsDemosaicProfilesLinearDarkGreen
        );
        assert_eq!(
            stamped(&sidecar).unwrap(),
            word(Rule::PullShadowsDemosaicProfilesLinearDarkGreen)
        );
        // And one made since the tone rule keeps that.
        std::fs::write(
            &sidecar,
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic-profiles-linear-dark-green-tone"}"#,
        )
        .unwrap();
        assert_eq!(
            rule_for(Some(&path)),
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenTone
        );
        assert_eq!(
            stamped(&sidecar).unwrap(),
            word(Rule::PullShadowsDemosaicProfilesLinearDarkGreenTone)
        );
        // And one made since the lens rule keeps that.
        std::fs::write(
            &sidecar,
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic-profiles-linear-dark-green-tone-lens"}"#,
        )
        .unwrap();
        assert_eq!(
            rule_for(Some(&path)),
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLens
        );
        assert_eq!(
            stamped(&sidecar).unwrap(),
            word(Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLens)
        );
        // And one made since the baseline rule keeps v0.11.0's Shadows and Highlights.
        std::fs::write(
            &sidecar,
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines"}"#,
        )
        .unwrap();
        assert_eq!(
            rule_for(Some(&path)),
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselines
        );
        assert_eq!(
            stamped(&sidecar).unwrap(),
            word(Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselines)
        );
        // A value this version does not know keeps today's.
        std::fs::write(&sidecar, r#"{"version":1,"agHighlights":"later"}"#).unwrap();
        assert_eq!(rule_for(Some(&path)), Rule::Rebuild);
    }

    /// Through `write_sidecar`, which every save goes through: a new photo's
    /// sidecar is stamped, an older one is not, whatever the edit written
    /// carries, and a virtual copy's never is.
    #[test]
    fn a_save_stamps_from_the_sidecar_it_replaces() {
        use crate::image_processing::ImageMetadata;
        let tmp = scratch();
        let dir = tmp.path();
        let photo = dir.join("IMG_4.CR3");
        let own = crate::file_management::sidecar_for(&photo, None);
        let edit = ImageMetadata {
            rating: 2,
            adjustments: serde_json::json!({ "exposure": 0.5 }),
            ..Default::default()
        };
        let mark = |sidecar: &Path| {
            let text = std::fs::read_to_string(sidecar).unwrap();
            serde_json::from_str::<serde_json::Value>(&text).unwrap()[KEY].clone()
        };

        crate::exif_processing::write_sidecar(&own, &photo, &edit).unwrap();
        assert_eq!(
            mark(&own),
            "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze-blacks-framing-whites-white-roll-fringe-mask-tone-gamut",
            "a new photo"
        );
        crate::exif_processing::write_sidecar(&own, &photo, &edit).unwrap();
        assert_eq!(
            mark(&own),
            "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats-dehaze-blacks-framing-whites-white-roll-fringe-mask-tone-gamut",
            "and it stays"
        );

        std::fs::write(
            &own,
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats"}"#,
        )
        .unwrap();
        crate::exif_processing::write_sidecar(&own, &photo, &edit).unwrap();
        assert_eq!(
            mark(&own),
            "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies-floats",
            "an edit made before the dehaze rule keeps RapidRAW's Dehaze"
        );

        std::fs::write(
            &own,
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies"}"#,
        )
        .unwrap();
        crate::exif_processing::write_sidecar(&own, &photo, &edit).unwrap();
        assert_eq!(
            mark(&own),
            "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines-skies",
            "an edit made at the skies rule keeps its mark"
        );

        std::fs::write(
            &own,
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines"}"#,
        )
        .unwrap();
        crate::exif_processing::write_sidecar(&own, &photo, &edit).unwrap();
        assert_eq!(
            mark(&own),
            "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens-baselines",
            "an edit made before the skies rule keeps v0.11.0's Shadows and Highlights"
        );

        std::fs::write(
            &own,
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic-profiles-linear-dark-green-tone-lens"}"#,
        )
        .unwrap();
        crate::exif_processing::write_sidecar(&own, &photo, &edit).unwrap();
        assert_eq!(
            mark(&own),
            "pull-shadows-demosaic-profiles-linear-dark-green-tone-lens",
            "an edit made before the baseline rule keeps its exposure offsets"
        );

        std::fs::write(
            &own,
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic-profiles-linear-dark-green-tone"}"#,
        )
        .unwrap();
        crate::exif_processing::write_sidecar(&own, &photo, &edit).unwrap();
        assert_eq!(
            mark(&own),
            "pull-shadows-demosaic-profiles-linear-dark-green-tone",
            "an edit made before the lens rule keeps its crop"
        );

        std::fs::write(
            &own,
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic-profiles-linear-dark-green"}"#,
        )
        .unwrap();
        crate::exif_processing::write_sidecar(&own, &photo, &edit).unwrap();
        assert_eq!(
            mark(&own),
            "pull-shadows-demosaic-profiles-linear-dark-green",
            "an edit made before the tone rule keeps RapidRAW's Shadows and Highlights"
        );

        std::fs::write(
            &own,
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic-profiles-linear"}"#,
        )
        .unwrap();
        crate::exif_processing::write_sidecar(&own, &photo, &edit).unwrap();
        assert_eq!(
            mark(&own),
            "pull-shadows-demosaic-profiles-linear",
            "an edit made before the dark-green rule keeps 1.7.0's green"
        );

        std::fs::write(
            &own,
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic-profiles"}"#,
        )
        .unwrap();
        crate::exif_processing::write_sidecar(&own, &photo, &edit).unwrap();
        assert_eq!(
            mark(&own),
            "pull-shadows-demosaic-profiles",
            "an edit made before the linear rule keeps its look"
        );

        std::fs::write(
            &own,
            r#"{"version":1,"agHighlights":"pull-shadows-demosaic"}"#,
        )
        .unwrap();
        crate::exif_processing::write_sidecar(&own, &photo, &edit).unwrap();
        assert_eq!(
            mark(&own),
            "pull-shadows-demosaic",
            "an edit made before the profile rule keeps its look"
        );

        std::fs::write(&own, r#"{"version":1,"agHighlights":"pull-shadows"}"#).unwrap();
        crate::exif_processing::write_sidecar(&own, &photo, &edit).unwrap();
        assert_eq!(
            mark(&own),
            "pull-shadows",
            "an edit made before the demosaic rule keeps rawler's"
        );

        std::fs::write(&own, r#"{"version":1,"agHighlights":"pull"}"#).unwrap();
        crate::exif_processing::write_sidecar(&own, &photo, &edit).unwrap();
        assert_eq!(mark(&own), "pull", "an edit made with the pull keeps it");

        std::fs::write(&own, r#"{"version":1,"rating":2,"adjustments":{}}"#).unwrap();
        let carried = ImageMetadata {
            ag_highlights: serde_json::to_value(Rule::LATEST).ok(),
            ..edit.clone()
        };
        crate::exif_processing::write_sidecar(&own, &photo, &carried).unwrap();
        assert!(mark(&own).is_null(), "an older edit keeps its rule");
        assert_eq!(rule_for(Some(&photo.to_string_lossy())), Rule::Rebuild);

        let copy = crate::file_management::sidecar_for(&photo, Some("abc123"));
        crate::exif_processing::write_sidecar(&copy, &photo, &carried).unwrap();
        assert!(mark(&copy).is_null(), "a virtual copy's sidecar");
    }

    /// Another process holding `path` so that nothing can read it, as a
    /// virus scanner or a sync client does for a moment. Windows: open with
    /// no read sharing (delete is shared, so a replace can still land, as it
    /// does for a scanner that lets go). Unix has no share modes: the file's
    /// read permission is taken away instead. Let go when dropped.
    struct Held {
        #[cfg(windows)]
        _file: std::fs::File,
        #[cfg(unix)]
        path: std::path::PathBuf,
    }

    impl Held {
        /// None where the hold cannot stop a read (a Unix test run as root).
        fn on(path: &Path) -> Option<Held> {
            #[cfg(windows)]
            let held = {
                use std::os::windows::fs::OpenOptionsExt;
                const FILE_SHARE_DELETE: u32 = 4;
                Held {
                    _file: std::fs::OpenOptions::new()
                        .read(true)
                        .share_mode(FILE_SHARE_DELETE)
                        .open(path)
                        .expect("hold"),
                }
            };
            #[cfg(unix)]
            let held = {
                use std::os::unix::fs::PermissionsExt;
                std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o000))
                    .expect("hold");
                Held {
                    path: path.to_path_buf(),
                }
            };
            std::fs::read(path).is_err().then_some(held)
        }

        /// Let go after `ms`, from another thread.
        fn release_after(self, ms: u64) -> std::thread::JoinHandle<()> {
            std::thread::spawn(move || {
                std::thread::sleep(std::time::Duration::from_millis(ms));
                drop(self);
            })
        }
    }

    #[cfg(unix)]
    impl Drop for Held {
        fn drop(&mut self) {
            use std::os::unix::fs::PermissionsExt;
            let _ = std::fs::set_permissions(&self.path, std::fs::Permissions::from_mode(0o644));
        }
    }

    /// A save while the sidecar is held for a moment waits the moment out and
    /// keeps the photo's rule, rather than reading nothing and writing the
    /// edit without its mark (which would put it on the rebuild for good).
    #[test]
    fn a_sidecar_held_for_a_moment_keeps_its_mark() {
        use crate::image_processing::ImageMetadata;
        let tmp = scratch();
        let dir = tmp.path();
        let photo = dir.join("IMG_5.CR3");
        let own = crate::file_management::sidecar_for(&photo, None);
        std::fs::write(&own, r#"{"version":1,"rating":1,"agHighlights":"pull"}"#).unwrap();
        let Some(held) = Held::on(&own) else {
            eprintln!("this user reads any file: nothing to hold");
            return;
        };
        let released = held.release_after(60);
        let edit = ImageMetadata {
            rating: 4,
            ..Default::default()
        };
        let saved = crate::exif_processing::write_sidecar(&own, &photo, &edit);
        released.join().unwrap();
        saved.unwrap();
        let text = std::fs::read_to_string(&own).unwrap();
        let written: serde_json::Value = serde_json::from_str(&text).unwrap();
        assert_eq!(written["rating"], 4);
        assert_eq!(written[KEY], "pull", "the edit keeps its rule");
    }

    /// A sidecar that cannot be read at all fails the save and stays as it
    /// was: what it says is not known, so no mark can be written for it.
    #[test]
    fn a_sidecar_that_cannot_be_read_fails_the_save_and_stays() {
        use crate::image_processing::ImageMetadata;
        let tmp = scratch();
        let dir = tmp.path();
        let photo = dir.join("IMG_6.CR3");
        let own = crate::file_management::sidecar_for(&photo, None);
        let before = r#"{"version":1,"rating":1,"agHighlights":"pull-shadows"}"#;
        std::fs::write(&own, before).unwrap();
        let Some(held) = Held::on(&own) else {
            eprintln!("this user reads any file: nothing to hold");
            return;
        };
        let edit = ImageMetadata {
            rating: 4,
            ..Default::default()
        };
        let saved = crate::exif_processing::write_sidecar(&own, &photo, &edit);
        assert!(
            read_rule(&own).is_err(),
            "unreadable now is not unparseable"
        );
        drop(held);
        assert!(saved.is_err(), "the save fails");
        assert_eq!(std::fs::read_to_string(&own).unwrap(), before);
        assert_eq!(rule_for(Some(&photo.to_string_lossy())), Rule::PullShadows);
    }

    /// An export or a thumbnail keeps what it renders, so it gets no guess:
    /// an error while the sidecar cannot be read, where a live render takes
    /// the rebuild. Once read, the photo's renders have that rule, held or not.
    #[test]
    fn a_kept_result_gets_an_error_not_the_rebuild() {
        let tmp = scratch();
        let dir = tmp.path();
        let photo = dir.join("IMG_10.CR3");
        let own = crate::file_management::sidecar_for(&photo, None);
        let path = photo.to_string_lossy().to_string();
        let copy = format!("{path}{}abc123", crate::file_management::VIRTUAL_COPY);
        std::fs::write(&own, r#"{"version":1,"agHighlights":"pull-shadows"}"#).unwrap();
        let Some(held) = Held::on(&own) else {
            eprintln!("this user reads any file: nothing to hold");
            return;
        };
        assert!(kept_rule_for(&path).is_err());
        assert!(kept_rule_for(&copy).is_err());
        assert_eq!(rule_for(Some(&path)), Rule::Rebuild, "a live render");
        drop(held);
        assert_eq!(kept_rule_for(&copy).unwrap(), Rule::PullShadows);
        let Some(_held) = Held::on(&own) else { return };
        assert_eq!(rule_for(Some(&path)), Rule::PullShadows);
    }

    /// A mark a newer release wrote survives this one's saves as it was, so
    /// the photo is back on its own rule there. This release renders it by
    /// the rebuild.
    #[test]
    fn a_save_keeps_a_mark_this_version_does_not_know() {
        let tmp = scratch();
        let dir = tmp.path();
        let photo = dir.join("IMG_8.CR3");
        let own = crate::file_management::sidecar_for(&photo, None);
        let written = || {
            let text = std::fs::read_to_string(&own).unwrap();
            serde_json::from_str::<serde_json::Value>(&text).unwrap()[KEY].clone()
        };
        for newer in [
            serde_json::json!("later"),
            serde_json::json!({ "rule": 12 }),
        ] {
            std::fs::write(
                &own,
                format!(
                    r#"{{"version":1,"rating":1,"adjustments":{{"exposure":1}},"{KEY}":{newer}}}"#
                ),
            )
            .unwrap();
            let mut edit = crate::exif_processing::load_sidecar(&own);
            assert_eq!(edit.rating, 1, "the sidecar still reads");
            edit.rating = 4;
            crate::exif_processing::write_sidecar(&own, &photo, &edit).unwrap();
            assert_eq!(written(), newer, "a save of the edit");
            crate::exif_processing::save_primary_metadata(&photo, &edit).unwrap();
            assert_eq!(written(), newer, "the other writer of a photo's sidecar");
            assert_eq!(rule_for(Some(&photo.to_string_lossy())), Rule::Rebuild);
        }
    }

    /// A render asks for the rule several times over: the sidecar is read
    /// once for as long as it stays as it is, and again once it is saved.
    #[test]
    fn a_sidecar_is_read_once_until_it_is_saved() {
        let tmp = scratch();
        let dir = tmp.path();
        let photo = dir.join("IMG_9.CR3");
        let own = crate::file_management::sidecar_for(&photo, None);
        let path = photo.to_string_lossy().to_string();
        std::fs::write(&own, r#"{"version":1,"agHighlights":"pull"}"#).unwrap();
        let before = READS.get();
        for _ in 0..5 {
            assert_eq!(rule_for(Some(&path)), Rule::Pull);
        }
        assert_eq!(READS.get() - before, 1, "kept, not read again");

        let edit = crate::image_processing::ImageMetadata {
            rating: 3,
            adjustments: serde_json::json!({ "exposure": 1 }),
            ..Default::default()
        };
        crate::exif_processing::write_sidecar(&own, &photo, &edit).unwrap();
        let before = READS.get();
        for _ in 0..5 {
            assert_eq!(rule_for(Some(&path)), Rule::Pull);
        }
        assert_eq!(READS.get() - before, 1, "the saved sidecar, once");

        // Saved with another rule, and gone: both seen at once.
        std::fs::write(&own, r#"{"version":1,"agHighlights":"pull-shadows"}"#).unwrap();
        assert_eq!(rule_for(Some(&path)), Rule::PullShadows);
        std::fs::remove_file(&own).unwrap();
        assert_eq!(rule_for(Some(&path)), Rule::LATEST);
    }

    /// What can be read but not understood was still an edit, saved before
    /// or by something else: the rebuild, and the save goes ahead.
    #[test]
    fn an_unparseable_sidecar_is_the_rebuild_not_an_error() {
        let tmp = scratch();
        let dir = tmp.path();
        let sidecar = dir.join("IMG_7.CR3.agdata");
        std::fs::write(&sidecar, "{ not json agHighlights").unwrap();
        assert_eq!(read_rule(&sidecar).unwrap(), Rule::Rebuild);
        std::fs::write(&sidecar, [0xffu8, 0xfe, 0x00, 0x41]).unwrap();
        assert_eq!(read_rule(&sidecar).unwrap(), Rule::Rebuild, "not UTF-8");
        assert_eq!(stamped(&sidecar).unwrap(), None);
        std::fs::remove_file(&sidecar).unwrap();
        assert_eq!(
            read_rule(&sidecar).unwrap(),
            Rule::LATEST,
            "none: a new photo"
        );
    }

    #[test]
    fn the_marks_are_stored_as_the_words_read_back() {
        for rule in [
            Rule::Pull,
            Rule::PullShadows,
            Rule::PullShadowsDemosaic,
            Rule::PullShadowsDemosaicProfiles,
            Rule::PullShadowsDemosaicProfilesLinear,
            Rule::PullShadowsDemosaicProfilesLinearDarkGreen,
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenTone,
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLens,
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselines,
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkies,
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehaze,
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacks,
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFraming,
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhites,
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRoll,
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringe,
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskTone,
            Rule::PullShadowsDemosaicProfilesLinearDarkGreenToneLensBaselinesSkiesFloatsDehazeBlacksFramingWhitesWhiteRollFringeMaskToneGamut,
        ] {
            let word = serde_json::to_value(rule).unwrap();
            assert_eq!(Rule::of_mark(word.as_str().unwrap()), Some(rule));
        }
        assert_eq!(serde_json::to_value(Rule::Pull).unwrap(), "pull");
        assert_eq!(
            serde_json::to_value(Rule::PullShadows).unwrap(),
            "pull-shadows"
        );
        assert_eq!(
            serde_json::to_value(Rule::PullShadowsDemosaic).unwrap(),
            "pull-shadows-demosaic"
        );
    }

    /// A sidecar holding only a rating, flag, colour label or tags: with no
    /// adjustments, with the editor's starting values, marked by an old rule
    /// or by none.
    fn rated_only() -> Vec<String> {
        let colour = crate::tagging::COLOR_TAG_PREFIX;
        vec![
            r#"{"version":1,"rating":3,"adjustments":null,"agHighlights":"pull"}"#.to_string(),
            r#"{"version":1,"rating":0,"flag":"pick","adjustments":null}"#.to_string(),
            format!(
                r#"{{"version":1,"rating":0,"adjustments":{{"baselineExposure":true}},"tags":["{colour}red","trip"],"agHighlights":"pull-shadows-demosaic"}}"#
            ),
        ]
    }

    /// DEC-45: a photo that is only rated, flagged, labelled or tagged has no
    /// look to keep and renders like an untouched one, by the latest rule,
    /// whatever mark its sidecar carries; and so do its virtual copies while
    /// none of them holds an edit (`an_edit_on_a_virtual_copy_keeps_the_photos_rule`).
    #[test]
    fn a_rated_only_photo_takes_the_latest_rule() {
        let tmp = scratch();
        let dir = tmp.path();
        let photo = dir.join("IMG_10.CR3");
        let own = crate::file_management::sidecar_for(&photo, None);
        let path = photo.to_string_lossy().to_string();
        let copy = format!("{path}{}abc123", crate::file_management::VIRTUAL_COPY);
        // A copy that is only rated holds no edit either.
        std::fs::write(
            crate::file_management::sidecar_for(&photo, Some("abc123")),
            r#"{"version":1,"rating":2,"adjustments":{"baselineExposure":true}}"#,
        )
        .unwrap();
        for text in rated_only() {
            std::fs::write(&own, &text).unwrap();
            assert_eq!(rule_for(Some(&path)), Rule::LATEST, "{text}");
            assert_eq!(rule_for(Some(&copy)), Rule::LATEST, "{text}");
            assert_eq!(kept_rule_for(&copy).unwrap(), Rule::LATEST, "{text}");
            assert_eq!(kept_rule_for(&path).unwrap(), Rule::LATEST, "{text}");
            assert_eq!(read_rule(&own).unwrap(), Rule::LATEST, "{text}");
            // An edit made on it now is made, and kept, by the rule it was shown by.
            assert_eq!(stamped(&own).unwrap(), word(Rule::LATEST), "{text}");
        }
    }

    /// A photo edited only on a virtual copy, its own sidecar holding just a
    /// rating: the copy's edit keeps the rule the photo's sidecar was stored
    /// with, on the photo and on the copy, in a render, a kept result, a
    /// thumbnail's key and a save of the photo.
    #[test]
    fn an_edit_on_a_virtual_copy_keeps_the_photos_rule() {
        let tmp = scratch();
        let dir = tmp.path();
        let photo = dir.join("IMG_14.CR3");
        let own = crate::file_management::sidecar_for(&photo, None);
        let path = photo.to_string_lossy().to_string();
        let copy = format!("{path}{}abc123", crate::file_management::VIRTUAL_COPY);
        let copy_sidecar = crate::file_management::sidecar_for(&photo, Some("abc123"));
        std::fs::write(
            &own,
            r#"{"version":1,"rating":3,"adjustments":null,"agHighlights":"pull"}"#,
        )
        .unwrap();
        std::fs::write(
            &copy_sidecar,
            r#"{"version":1,"rating":0,"adjustments":{"baselineExposure":true,"exposure":0.5}}"#,
        )
        .unwrap();
        for photo in [&path, &copy] {
            assert_eq!(rule_for(Some(photo)), Rule::Pull, "{photo}");
            assert_eq!(kept_rule_for(photo).unwrap(), Rule::Pull, "{photo}");
            assert_eq!(thumbnail_key(photo).unwrap(), "", "{photo}");
        }
        assert_eq!(stamped(&own).unwrap(), word(Rule::Pull));
        // Unmarked, as a sidecar a virtual copy made beside an untouched
        // photo before: the rebuild, as an unmarked edit.
        std::fs::write(&own, r#"{"version":1,"rating":0,"adjustments":null}"#).unwrap();
        assert_eq!(rule_for(Some(&copy)), Rule::Rebuild);
        assert_eq!(stamped(&own).unwrap(), None);
        // Unparseable is an edit, as the photo's own.
        std::fs::write(
            &own,
            r#"{"version":1,"rating":3,"adjustments":null,"agHighlights":"pull"}"#,
        )
        .unwrap();
        std::fs::write(&copy_sidecar, "{ not json").unwrap();
        assert_eq!(rule_for(Some(&copy)), Rule::Pull, "unparseable");
    }

    /// Whether a copy holds an edit is seen as soon as it changes (made,
    /// edited, reset, deleted), while a render that asks again reads nothing
    /// again: the folder is listed once while it stays as it is, each copy's
    /// sidecar read once while it does.
    #[test]
    fn a_copys_edit_is_seen_at_once_and_read_once() {
        let tmp = scratch();
        let dir = tmp.path();
        let photo = dir.join("IMG_15.CR3");
        let own = crate::file_management::sidecar_for(&photo, None);
        let path = photo.to_string_lossy().to_string();
        let copy_sidecar = crate::file_management::sidecar_for(&photo, Some("def456"));
        let edited =
            r#"{"version":1,"rating":0,"adjustments":{"baselineExposure":true,"exposure":0.5}}"#;
        let reset = r#"{"version":1,"rating":0,"adjustments":{"baselineExposure":true}}"#;
        // Another photo's edited copy does not count.
        std::fs::write(
            crate::file_management::sidecar_for(&dir.join("IMG_16.CR3"), Some("abc123")),
            edited,
        )
        .unwrap();
        std::fs::write(
            &own,
            r#"{"version":1,"rating":3,"adjustments":null,"agHighlights":"pull"}"#,
        )
        .unwrap();
        assert_eq!(rule_for(Some(&path)), Rule::LATEST, "no copy");

        // A folder's modified time ticks coarsely on some file systems.
        let tick = || std::thread::sleep(std::time::Duration::from_millis(30));
        tick();
        std::fs::write(&copy_sidecar, edited).unwrap();
        assert_eq!(rule_for(Some(&path)), Rule::Pull, "made");
        let before = READS.get();
        for _ in 0..5 {
            assert_eq!(rule_for(Some(&path)), Rule::Pull);
            assert_eq!(thumbnail_key(&path).unwrap(), "");
        }
        assert_eq!(READS.get() - before, 0, "kept, not read again");

        std::fs::write(&copy_sidecar, reset).unwrap();
        assert_eq!(rule_for(Some(&path)), Rule::LATEST, "reset");
        std::fs::write(&copy_sidecar, edited).unwrap();
        assert_eq!(rule_for(Some(&path)), Rule::Pull, "edited");
        std::fs::remove_file(&copy_sidecar).unwrap();
        assert_eq!(rule_for(Some(&path)), Rule::LATEST, "deleted");
        tick();
        std::fs::write(&copy_sidecar, edited).unwrap();
        assert_eq!(rule_for(Some(&path)), Rule::Pull, "made again");

        // One saved again that cannot be read now is not known: as the
        // photo's own.
        std::fs::write(&copy_sidecar, reset).unwrap();
        let Some(held) = Held::on(&copy_sidecar) else {
            eprintln!("this user reads any file: nothing to hold");
            return;
        };
        assert!(kept_rule_for(&path).is_err());
        assert_eq!(rule_for(Some(&path)), Rule::Rebuild, "a live render");
        assert!(stamped(&own).is_err(), "a save");
        drop(held);
        assert_eq!(kept_rule_for(&path).unwrap(), Rule::LATEST);
    }

    /// The first edit saved on a virtual copy of a photo that holds none is
    /// kept by the rule it was shown by, the latest: the photo's sidecar is
    /// stamped with it. Later edits, and a copy's edit already there, leave
    /// the photo's mark as it is.
    #[test]
    fn a_copys_first_edit_keeps_the_look_it_was_shown_with() {
        use crate::image_processing::ImageMetadata;
        let tmp = scratch();
        let dir = tmp.path();
        let photo = dir.join("IMG_17.CR3");
        let own = crate::file_management::sidecar_for(&photo, None);
        let path = photo.to_string_lossy().to_string();
        let copy = format!("{path}{}abc123", crate::file_management::VIRTUAL_COPY);
        let first = crate::file_management::sidecar_for(&photo, Some("abc123"));
        let second = crate::file_management::sidecar_for(&photo, Some("def456"));
        let mark = || mark_of_text(&std::fs::read_to_string(&own).unwrap());
        let unedited = r#"{"version":1,"rating":3,"adjustments":null,"agHighlights":"pull"}"#;
        let edit = ImageMetadata {
            adjustments: serde_json::json!({ "baselineExposure": true, "exposure": 0.5 }),
            ..Default::default()
        };
        std::fs::write(&own, unedited).unwrap();
        std::fs::write(&first, r#"{"version":1,"rating":0,"adjustments":null}"#).unwrap();
        std::fs::write(&second, r#"{"version":1,"rating":0,"adjustments":null}"#).unwrap();
        assert_eq!(rule_for(Some(&copy)), Rule::LATEST, "shown by");

        // A rating saved on a copy is not an edit.
        let rated = ImageMetadata {
            rating: 2,
            ..Default::default()
        };
        crate::exif_processing::write_sidecar(&first, &photo, &rated).unwrap();
        assert_eq!(mark(), word(Rule::Pull));

        crate::exif_processing::write_sidecar(&first, &photo, &edit).unwrap();
        assert_eq!(mark(), word(Rule::LATEST), "stamped");
        assert_eq!(
            crate::exif_processing::load_sidecar(&own).rating,
            3,
            "the rest as it was"
        );
        assert_eq!(rule_for(Some(&copy)), Rule::LATEST, "and kept");

        // A copy's edit already there: the photo keeps its mark.
        std::fs::write(&own, unedited).unwrap();
        crate::exif_processing::write_sidecar(&second, &photo, &edit).unwrap();
        assert_eq!(mark(), word(Rule::Pull));
        assert_eq!(rule_for(Some(&copy)), Rule::Pull);
    }

    /// A real edit keeps the rule it was stored with, however small: one
    /// slider, a crop, a mask, a look, a snapshot, or a key a newer release wrote.
    #[test]
    fn a_real_edit_keeps_its_rule() {
        let tmp = scratch();
        let dir = tmp.path();
        let photo = dir.join("IMG_11.CR3");
        let own = crate::file_management::sidecar_for(&photo, None);
        let path = photo.to_string_lossy().to_string();
        let base = r#""version":1,"rating":3,"agHighlights":"pull""#;
        let starting = r#""adjustments":{"baselineExposure":true}"#;
        for text in [
            format!(r#"{{{base},"adjustments":{{"baselineExposure":true,"exposure":0.5}}}}"#),
            format!(
                r#"{{{base},"adjustments":{{"baselineExposure":true,"crop":{{"x":0,"y":0,"width":10,"height":10}}}}}}"#
            ),
            format!(
                r#"{{{base},"adjustments":{{"baselineExposure":true,"masks":[{{"id":"m1"}}]}}}}"#
            ),
            format!(
                r#"{{{base},"adjustments":{{"baselineExposure":true,"lutPath":"film.cube"}}}}"#
            ),
            format!(
                r#"{{{base},{starting},"agSnapshots":[{{"id":"s1","name":"A","at":1,"adjustments":{{"exposure":1}}}}]}}"#
            ),
            format!(r#"{{{base},{starting},"agNewer":{{"look":1}}}}"#),
            // Saved before the starting values carried baselineExposure: an edit.
            format!(r#"{{{base},"adjustments":{{}}}}"#),
        ] {
            std::fs::write(&own, &text).unwrap();
            assert_eq!(rule_for(Some(&path)), Rule::Pull, "{text}");
            assert_eq!(stamped(&own).unwrap(), word(Rule::Pull), "{text}");
            assert_eq!(thumbnail_key(&path).unwrap(), "", "{text}");
        }
    }

    /// Only a rated-only photo's thumbnail key carries the rule, so its
    /// thumbnail (cached under a key of its edit's bytes, which did not
    /// change) is drawn again once by the latest rule, and kept after: the
    /// key is the same every time it is asked. An edited photo's and a new
    /// one's keys are as they were.
    #[test]
    fn only_a_rated_only_thumbnail_is_drawn_again_and_once() {
        let tmp = scratch();
        let dir = tmp.path();
        let photo = dir.join("IMG_12.CR3");
        let own = crate::file_management::sidecar_for(&photo, None);
        let path = photo.to_string_lossy().to_string();
        assert_eq!(thumbnail_key(&path).unwrap(), "", "no sidecar");
        for text in rated_only() {
            std::fs::write(&own, &text).unwrap();
            let key = thumbnail_key(&path).unwrap();
            assert!(key.contains(&format!("{:?}", Rule::LATEST)), "{text}");
            assert_eq!(thumbnail_key(&path).unwrap(), key, "kept: {text}");
        }
        std::fs::write(
            &own,
            r#"{"version":1,"rating":3,"adjustments":{"exposure":1},"agHighlights":"pull"}"#,
        )
        .unwrap();
        assert_eq!(thumbnail_key(&path).unwrap(), "", "an edit");
    }

    /// The first edit on a rated-only photo is saved with the latest rule,
    /// so the look does not change as it is edited; it keeps that rule after.
    #[test]
    fn editing_a_rated_only_photo_keeps_the_look_it_was_shown_with() {
        let tmp = scratch();
        let dir = tmp.path();
        let photo = dir.join("IMG_13.CR3");
        let own = crate::file_management::sidecar_for(&photo, None);
        let path = photo.to_string_lossy().to_string();
        std::fs::write(
            &own,
            r#"{"version":1,"rating":3,"adjustments":null,"agHighlights":"pull"}"#,
        )
        .unwrap();
        let mut edit = crate::exif_processing::load_sidecar(&own);
        edit.adjustments = serde_json::json!({ "baselineExposure": true, "exposure": 0.5 });
        crate::exif_processing::write_sidecar(&own, &photo, &edit).unwrap();
        assert_eq!(rule_for(Some(&path)), Rule::LATEST);
        let text = std::fs::read_to_string(&own).unwrap();
        assert_eq!(mark_of_text(&text), word(Rule::LATEST));
        assert_eq!(thumbnail_key(&path).unwrap(), "", "an edit now");
    }
}
