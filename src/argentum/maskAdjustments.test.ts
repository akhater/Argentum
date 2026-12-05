import { describe, expect, it } from 'vitest';
import { withMaskAdjustments } from './maskAdjustments';
import {
  INITIAL_ADJUSTMENTS,
  INITIAL_MASK_ADJUSTMENTS,
  type Adjustments,
  type MaskContainer,
} from '../utils/adjustments';

const mask = (id: string): MaskContainer => ({
  id,
  adjustments: { ...INITIAL_MASK_ADJUSTMENTS },
  invert: false,
  name: id,
  opacity: 100,
  subMasks: [],
  visible: true,
});

const photo: Adjustments = { ...INITIAL_ADJUSTMENTS, masks: [mask('m1'), mask('m2')] };

describe('withMaskAdjustments', () => {
  it('keeps both of two changes made before a re-render', () => {
    // Both changes are queued against the same render, as a slider tick and an eye toggle are.
    const afterExposure = withMaskAdjustments(photo, 'm1', (cur) => ({ ...cur, exposure: 1 }));
    const afterBoth = withMaskAdjustments(afterExposure, 'm1', (cur) => ({
      ...cur,
      sectionVisibility: { ...cur.sectionVisibility, color: false },
    }));
    const m1 = afterBoth.masks.find((m) => m.id === 'm1')!;
    expect(m1.adjustments.exposure).toBe(1);
    expect(m1.adjustments.sectionVisibility.color).toBe(false);
  });

  it('leaves the other masks untouched', () => {
    const next = withMaskAdjustments(photo, 'm1', (cur) => ({ ...cur, exposure: 1 }));
    expect(next.masks[1]).toBe(photo.masks[1]);
  });

  it('takes a plain value as well as an updater', () => {
    const next = withMaskAdjustments(photo, 'm2', { ...INITIAL_MASK_ADJUSTMENTS, contrast: 20 });
    expect(next.masks[1].adjustments.contrast).toBe(20);
  });
});
