import { describe, expect, it } from 'vitest';
import { markTruncated, type LabelBox } from './truncatedLabel';

const label = (scrollWidth: number, clientWidth: number): LabelBox => ({
  scrollWidth,
  clientWidth,
  textContent: 'Highlight recovery strength',
  dataset: {},
});

describe('markTruncated', () => {
  it('gives a cut label its full text as a tooltip', () => {
    const cut = label(220, 120);
    markTruncated(cut);
    expect(cut.dataset.tooltip).toBe('Highlight recovery strength');
  });

  it('takes the tooltip away once the label fits', () => {
    const box = label(220, 120);
    markTruncated(box);
    box.clientWidth = 240;
    markTruncated(box);
    expect(box.dataset.tooltip).toBeUndefined();
  });
});
