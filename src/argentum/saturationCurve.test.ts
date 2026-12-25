/**
 * The Colour range group in Basic: folded until opened, kept with the Edit panel's other groups.
 */

import { describe, expect, it } from 'vitest';

import { isSubSectionCollapsed, toggledSubSection } from '../components/adjustments/AdjustmentSubSection';
import { EDIT_SECTION_KEYS } from './editSections';
import { SATURATION_CURVE_GROUP, SATURATION_CURVE_KEYS } from './saturationCurve';

describe('the Colour range group', () => {
  it('starts folded, opens on a click and folds on the next, in the list the other groups use', () => {
    const stored = ['grain'];
    expect(isSubSectionCollapsed(stored, SATURATION_CURVE_GROUP, true)).toBe(true);
    const opened = toggledSubSection(stored, SATURATION_CURVE_GROUP, true);
    expect(opened).toEqual(['grain', SATURATION_CURVE_GROUP]);
    expect(isSubSectionCollapsed(opened, SATURATION_CURVE_GROUP, true)).toBe(false);
    expect(toggledSubSection(opened, SATURATION_CURVE_GROUP, true)).toEqual(stored);
  });

  it('leaves a group that starts open as it was: listed when folded, and opening one folds its siblings', () => {
    expect(isSubSectionCollapsed([], 'grain')).toBe(false);
    expect(toggledSubSection([], 'grain')).toEqual(['grain']);
    expect(toggledSubSection(['grain', 'hue'], 'grain')).toEqual(['hue']);
    expect(toggledSubSection(['grain'], 'grain', false, ['grain', 'vignette', 'lut'])).toEqual(['vignette', 'lut']);
  });

  it('holds two sliders that Basic resets, copies and hides with its eye', () => {
    for (const key of SATURATION_CURVE_KEYS) expect(EDIT_SECTION_KEYS.basic).toContain(key);
  });
});
