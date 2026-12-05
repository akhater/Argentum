import { describe, expect, it } from 'vitest';
import { getOriginalAdjustments } from '../hooks/useEditorActions';
import { INITIAL_ADJUSTMENTS, type Adjustments } from '../utils/adjustments';

// RapidRAW ad0b36370: src/hooks/useEditorActions.ts - Show Original keeps the frame, guided perspective included.
describe('Show Original', () => {
  const edited: Adjustments = {
    ...INITIAL_ADJUSTMENTS,
    exposure: 1.2,
    rotation: 4,
    crop: { unit: 'px', x: 10, y: 20, width: 300, height: 200 },
    guidedPerspective: { ...INITIAL_ADJUSTMENTS.guidedPerspective, enabled: true },
  };

  it('keeps the guided perspective, so the frame does not jump', () => {
    expect(getOriginalAdjustments(edited).guidedPerspective).toEqual(edited.guidedPerspective);
  });

  it('keeps the crop and rotation and drops the edits', () => {
    const original = getOriginalAdjustments(edited);
    expect(original.crop).toEqual(edited.crop);
    expect(original.rotation).toBe(4);
    expect(original.exposure).toBe(INITIAL_ADJUSTMENTS.exposure);
  });
});
