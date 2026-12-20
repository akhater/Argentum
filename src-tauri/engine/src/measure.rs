//! What a per-pixel tool measures once from the photo and reads on every
//! slider tick: kept by a key, within a memory budget, least recently used
//! first out.
//!
//! A tool asks through `Context::measured`; the pipeline (and
//! `app_params_measured`, for the app's own render path) lends it the
//! picture the measurement is taken on and this cache. The key is built here,
//! not by each tool: the tool's id, the input's key, the [`Anchor`] and
//! whatever else the tool says its measurement depends on. Settings it does
//! not name never move the key.
//!
//! Memory is counted in bytes, from what the value says it holds, and a value
//! bigger than the whole budget is handed back without being kept.

use std::any::Any;
use std::collections::HashMap;
use std::hash::{DefaultHasher, Hash, Hasher};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::Rgb;

/// What all measurements may hold together. Measured with every tool in: one photo
/// keeps at most 4.2 MB for Local tone's map (a square copy at 512 px; a 3:2 photo
/// 2.8 MB), 2.1 MB for a rendered file's haze (1.0 MB for a raw file's), 3.1 MB for
/// the measurement copy they are laid out from (`Reduced`; 2.1 MB for a 3:2 photo)
/// and a few hundred bytes each for Blacks and Whites: 9.4 MB at the very most, so
/// 20 MiB holds two photos at their largest, or an Exposure drag's new map beside
/// the last two (`tests/rm_local_tone_tool.rs`).
pub const MEASURED_BUDGET_BYTES: usize = 20 << 20;

/// What a measurement is taken through. The caller owns all of it.
///
/// Only `matrix`, the colour matrix that takes the picture to the space the
/// rule reads (profile, then white balance), is part of every measurement's
/// key: a new one is a new measurement. `exposure` (stops), `sensor_white`
/// (log2, the level at which a neutral clips) and `offset` (stops the raw tone
/// rendering shifts the values) are handed over but not hashed. A tool whose
/// measurement reads one names it in `depends`; one that only uses it to lay
/// out a result from the kept measurement does that per tick, outside
/// `measured`, with `Context::anchor`.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Anchor {
    pub matrix: [[f32; 3]; 3],
    pub exposure: f32,
    pub sensor_white: f32,
    pub offset: f32,
    /// A slider is being dragged: a tool that measures through
    /// `Context::measured_family` is handed the photo's last measurement of its
    /// family instead of one made for this anchor (the app's rule while a slider is
    /// dragged). Not hashed; the render that ends the drag has it `false` and is
    /// measured for its own anchor.
    pub drag: bool,
}

impl Default for Anchor {
    fn default() -> Self {
        Self {
            matrix: [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            exposure: 0.0,
            sensor_white: 0.0,
            offset: 0.0,
            drag: false,
        }
    }
}

impl Anchor {
    fn hash_matrix(&self, h: &mut impl Hasher) {
        for v in self.matrix.iter().flatten() {
            v.to_bits().hash(h);
        }
    }
}

/// The picture a measurement is taken on, for `app_params_measured`.
pub struct MeasuredInput<'a> {
    /// Names `rgb` exactly, as `Context::input_key` does: the same key is the
    /// same pixels. It is also what drops the photo's measurements.
    pub key: u64,
    pub rgb: &'a Rgb,
    pub anchor: Anchor,
    /// The host's GPU local Laplacian filter, when it has one, for the map of
    /// Shadows and Highlights (`rm_local_tone::LaplacianFn`): the CPU's runs when
    /// it is `None` or gives no result.
    pub laplacian: Option<&'a HostLaplacian<'a>>,
}

/// The host's local Laplacian filter (`rm_local_tone::LaplacianFn`) as the engine
/// calls it from any thread while it measures: `Sync`, so the host serialises its
/// own device use.
pub type HostLaplacian<'a> =
    dyn Fn(&[f32], usize, usize, usize, bool) -> Option<Vec<f32>> + Send + Sync + 'a;

struct Entry {
    value: Arc<dyn Any + Send + Sync>,
    bytes: usize,
    /// The photo it was measured on.
    photo: u64,
    used: u64,
    /// The family it was made as (`Context::measured_family`), 0 for none, and
    /// when it was made: a drag reads the newest of its family.
    family: u64,
    made: u64,
}

struct Inner {
    entries: HashMap<u64, Entry>,
    budget_bytes: usize,
    used_bytes: usize,
    clock: u64,
}

/// Measurements by key within a byte budget.
pub struct Measurements {
    inner: Mutex<Inner>,
}

impl Default for Measurements {
    fn default() -> Self {
        Self::new(MEASURED_BUDGET_BYTES)
    }
}

impl Measurements {
    pub fn new(budget_bytes: usize) -> Self {
        Self {
            inner: Mutex::new(Inner {
                entries: HashMap::new(),
                budget_bytes,
                used_bytes: 0,
                clock: 0,
            }),
        }
    }

    fn lock(&self) -> MutexGuard<'_, Inner> {
        self.inner.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// The memory the kept measurements hold now.
    pub fn used_bytes(&self) -> usize {
        self.lock().used_bytes
    }

    /// How many are kept.
    pub fn len(&self) -> usize {
        self.lock().entries.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    pub fn set_budget_bytes(&self, bytes: usize) {
        let mut inner = self.lock();
        inner.budget_bytes = bytes;
        inner.evict(0);
    }

    /// Let go of every measurement of `photo`.
    pub fn forget(&self, photo: u64) {
        let mut inner = self.lock();
        let gone: Vec<u64> = inner
            .entries
            .iter()
            .filter(|(_, e)| e.photo == photo)
            .map(|(&k, _)| k)
            .collect();
        for key in gone {
            if let Some(e) = inner.entries.remove(&key) {
                inner.used_bytes -= e.bytes;
            }
        }
    }

    /// The value kept under `key`, or what `make` measures, kept. `make`
    /// returns the value and the bytes it holds, and runs without the lock
    /// held, so a measurement does not stop another tool's.
    pub(crate) fn get_or_make<T: Send + Sync + 'static>(
        &self,
        photo: u64,
        key: u64,
        make: impl FnOnce() -> (T, usize),
    ) -> Arc<T> {
        self.get_or_make_in(photo, key, 0, false, make)
    }

    /// [`Self::get_or_make`] for a measurement of a `family` (not 0): when `key`
    /// is not kept and `drag` is set, the newest-made kept measurement of the
    /// family on `photo` is handed back instead, and nothing is made or kept.
    pub(crate) fn get_or_make_in<T: Send + Sync + 'static>(
        &self,
        photo: u64,
        key: u64,
        family: u64,
        drag: bool,
        make: impl FnOnce() -> (T, usize),
    ) -> Arc<T> {
        {
            let mut inner = self.lock();
            inner.clock += 1;
            let clock = inner.clock;
            if let Some(e) = inner.entries.get_mut(&key)
                && let Ok(value) = e.value.clone().downcast::<T>()
            {
                e.used = clock;
                return value;
            }
            if drag
                && family != 0
                && let Some(e) = inner
                    .entries
                    .values_mut()
                    .filter(|e| e.family == family && e.photo == photo)
                    .max_by_key(|e| e.made)
                && let Ok(value) = e.value.clone().downcast::<T>()
            {
                e.used = clock;
                return value;
            }
        }
        let (value, bytes) = make();
        let value = Arc::new(value);
        let mut inner = self.lock();
        inner.clock += 1;
        if bytes > inner.budget_bytes {
            return value;
        }
        if let Some(old) = inner.entries.remove(&key) {
            inner.used_bytes -= old.bytes;
        }
        inner.evict(bytes);
        let used = inner.clock;
        inner.used_bytes += bytes;
        inner.entries.insert(
            key,
            Entry {
                value: value.clone(),
                bytes,
                photo,
                used,
                family,
                made: used,
            },
        );
        value
    }
}

impl Inner {
    /// Least recently used first, until `incoming` more fits.
    fn evict(&mut self, incoming: usize) {
        while self.used_bytes + incoming > self.budget_bytes {
            let Some(oldest) = self
                .entries
                .iter()
                .min_by_key(|(_, e)| e.used)
                .map(|(&k, _)| k)
            else {
                return;
            };
            if let Some(e) = self.entries.remove(&oldest) {
                self.used_bytes -= e.bytes;
            }
        }
    }
}

/// A family of measurements: the tool, the input and what the tool says stays
/// the same through a drag. Never 0.
pub(crate) fn family(tool: &str, input_key: u64, family: u64) -> u64 {
    let mut h = DefaultHasher::new();
    ("family", tool, input_key, family).hash(&mut h);
    h.finish() | 1
}

/// A measurement's key: the tool, the input, the anchor's matrix and what the
/// tool says it depends on.
pub(crate) fn key(tool: &str, input_key: u64, anchor: &Anchor, depends: u64) -> u64 {
    let mut h = DefaultHasher::new();
    ("measured", tool, input_key, depends).hash(&mut h);
    anchor.hash_matrix(&mut h);
    h.finish()
}

/// What a `Context` carries to measure with.
#[derive(Clone, Copy)]
pub(crate) struct Lent<'a> {
    pub measured: &'a Measurements,
    pub input: &'a Rgb,
    pub anchor: Anchor,
    pub photo: u64,
    pub laplacian: Option<&'a HostLaplacian<'a>>,
}

/// The measurement copy of a picture as the app measures it: boxes of whole
/// pixels, 512 px on the long edge (a picture already that small is its own
/// copy), each box's mean linear colour, in three planes. It does not depend on
/// the anchor, so one is made for the photo (`Context::reduced`) and every tool's
/// measurement is laid out from it.
pub struct Reduced {
    pub r: Vec<f32>,
    pub g: Vec<f32>,
    pub b: Vec<f32>,
    pub width: usize,
    pub height: usize,
}

impl Reduced {
    /// The copy of `rgb`.
    pub fn of(rgb: &Rgb) -> Self {
        use crate::rm_local_tone::LocalTone;
        let plane = |k: usize| {
            LocalTone::reduce(rgb.width, rgb.height, |x, y| {
                rgb.pixels[y * rgb.width + x][k]
            })
        };
        let ((r, width, height), (g, ..), (b, ..)) = (plane(0), plane(1), plane(2));
        Self {
            r,
            g,
            b,
            width,
            height,
        }
    }

    /// What it holds: 2.1 MB for a 3:2 picture at 512 px, 3.1 MB for a square one.
    pub fn bytes(&self) -> usize {
        3 * self.width * self.height * std::mem::size_of::<f32>()
    }
}

/// The measurement copy as the app measures it, from `reduced`: each box's mean
/// linear colour taken through the anchor's matrix to linear ProPhoto (`scene`),
/// and the luminance of the same colours before the matrix (`flat`, where flat
/// cells are found, so a white balance drag cannot flip one).
/// `(scene, flat, width, height)`.
pub(crate) fn anchored_copy(
    reduced: &Reduced,
    anchor: &Anchor,
) -> (Vec<[f32; 3]>, Vec<f32>, usize, usize) {
    use crate::colour::{SRGB_TO_PROPHOTO, mul};
    let (r, g, b) = (&reduced.r, &reduced.g, &reduced.b);
    let (w, h) = (reduced.width, reduced.height);
    let mut scene = Vec::with_capacity(w * h);
    let mut flat = Vec::with_capacity(w * h);
    for i in 0..w * h {
        let p = [r[i], g[i], b[i]];
        scene.push(mul(SRGB_TO_PROPHOTO, mul(anchor.matrix, p)));
        flat.push(crate::rm_haze::luminance(mul(SRGB_TO_PROPHOTO, p)));
    }
    (scene, flat, w, h)
}
