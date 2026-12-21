//! How much of the community's preset list is taken. The list is fetched from
//! the internet when the Community page opens and every preset in it is drawn
//! on up to four tiles, so a list or a preset far past anything published is
//! cut here instead of being drawn.

use serde_json::Value;

/// The most presets taken from the list.
pub const MAX_PRESETS: usize = 2_000;

/// The most a preset's adjustments may weigh, as JSON.
pub const MAX_PRESET_BYTES: usize = 256 * 1024;

/// The most masks a preset may carry (the renderer reads 32).
pub const MAX_PRESET_MASKS: usize = 32;

/// Whether a preset's `adjustments` is within the limits.
pub fn is_within(adjustments: &Value) -> bool {
    let masks = adjustments
        .get("masks")
        .and_then(Value::as_array)
        .map_or(0, Vec::len);
    masks <= MAX_PRESET_MASKS
        && serde_json::to_vec(adjustments).is_ok_and(|json| json.len() <= MAX_PRESET_BYTES)
}

/// `presets` cut to the first `MAX_PRESETS` that are within the limits.
pub fn limited<T>(presets: Vec<T>, adjustments: impl Fn(&T) -> &Value) -> Vec<T> {
    presets
        .into_iter()
        .filter(|preset| is_within(adjustments(preset)))
        .take(MAX_PRESETS)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn an_ordinary_preset_is_kept_and_an_oversized_one_or_one_with_many_masks_is_not() {
        let ordinary = json!({ "exposure": 0.5, "masks": [{"id": "a"}] });
        let heavy = json!({ "blob": "x".repeat(MAX_PRESET_BYTES) });
        let many = json!({ "masks": vec![json!({}); MAX_PRESET_MASKS + 1] });
        let kept = limited(vec![ordinary.clone(), heavy, many, ordinary.clone()], |v| v);
        assert_eq!(kept, vec![ordinary.clone(), ordinary]);
    }

    #[test]
    fn only_so_many_presets_are_taken() {
        let presets = vec![json!({ "exposure": 1 }); MAX_PRESETS + 10];
        assert_eq!(limited(presets, |v| v).len(), MAX_PRESETS);
    }
}
