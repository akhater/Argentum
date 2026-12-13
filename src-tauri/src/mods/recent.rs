//! The few last positions of a slider, kept so a drag back over them finds its
//! map again: the one way the local-tone caches (`local_tone`, `dehaze`,
//! `blacks`, `whites`) hold their newest entries.

/// How many entries a cache keeps: a slider's few last positions.
const KEEP: usize = 4;

/// Puts `entry` first in `all`, dropping any entry `same` calls the same one
/// and anything past the newest [`KEEP`].
pub fn remember<T>(all: &mut Vec<T>, entry: T, same: impl Fn(&T) -> bool) {
    all.retain(|kept| !same(kept));
    all.insert(0, entry);
    all.truncate(KEEP);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newest_four_are_kept_and_a_repeat_moves_to_the_front() {
        let mut all: Vec<(u32, char)> = Vec::new();
        for (key, value) in [(1, 'a'), (2, 'b'), (3, 'c'), (4, 'd'), (5, 'e')] {
            remember(&mut all, (key, value), |(k, _)| *k == key);
        }
        assert_eq!(all, [(5, 'e'), (4, 'd'), (3, 'c'), (2, 'b')]);
        remember(&mut all, (3, 'z'), |(k, _)| *k == 3);
        assert_eq!(all, [(3, 'z'), (5, 'e'), (4, 'd'), (2, 'b')]);
    }
}
