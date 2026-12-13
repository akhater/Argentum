import { beforeEach, describe, expect, it } from 'vitest';
import { Panel, type SelectedImage } from '../components/ui/AppProperties';
import { useEditorStore } from '../store/useEditorStore';
import { useUIStore } from '../store/useUIStore';
import { INITIAL_ADJUSTMENTS, type Adjustments } from '../utils/adjustments';
import { cancelCrop, CROP_CANCEL_KEYS, withGeometry } from './cropCancel';

const cropA = { unit: 'px', x: 10, y: 10, width: 100, height: 80 } as Adjustments['crop'];
const cropB = { unit: 'px', x: 40, y: 30, width: 50, height: 50 } as Adjustments['crop'];

/** What the editor's setAdjustments does with a change; records whether each was its own step. */
let steps: boolean[] = [];
const setAdjustments = (change: (prev: Adjustments) => Adjustments, ownStep = false) => {
  const prev = useEditorStore.getState().adjustments;
  const next = change(prev);
  if (next === prev) return;
  steps.push(ownStep);
  useEditorStore.setState({ adjustments: next });
};

const edit = (over: Partial<Adjustments>) => setAdjustments((prev) => ({ ...prev, ...over }));
const open = (path: string, adjustments: Adjustments) => {
  useEditorStore.setState({ selectedImage: { path } as SelectedImage });
  useEditorStore.getState().resetHistory(adjustments);
};
const openCrop = () => useUIStore.setState({ activeView: 'editor', activePanel: Panel.Crop });

describe('Escape in the Crop tool', () => {
  beforeEach(() => {
    steps = [];
    useUIStore.setState({ activeView: 'editor', activePanel: Panel.Adjustments });
    open('a.raf', { ...INITIAL_ADJUSTMENTS, crop: cropA, rotation: 1.5, exposure: 0.3 });
  });

  it('puts back the crop, straighten and flips from when Crop opened, as one step, and leaves the tool', () => {
    openCrop();
    edit({ crop: cropB, rotation: -3, flipHorizontal: true, orientationSteps: 1, aspectRatio: 1 });
    cancelCrop(setAdjustments);
    const now = useEditorStore.getState().adjustments;
    expect([now.crop, now.rotation, now.flipHorizontal, now.orientationSteps, now.aspectRatio]).toEqual([
      cropA,
      1.5,
      false,
      0,
      INITIAL_ADJUSTMENTS.aspectRatio,
    ]);
    expect(steps).toEqual([false, true]);
    expect(useUIStore.getState().activePanel).toBe(Panel.Adjustments);
  });

  it('puts back no crop when the photo had none', () => {
    open('b.raf', { ...INITIAL_ADJUSTMENTS });
    openCrop();
    edit({ crop: cropB });
    cancelCrop(setAdjustments);
    expect(useEditorStore.getState().adjustments.crop).toEqual(INITIAL_ADJUSTMENTS.crop);
  });

  it('leaves everything outside geometry alone, lens corrections included', () => {
    openCrop();
    edit({ crop: cropB, exposure: 1, lensDistortionAmount: 42 } as Partial<Adjustments>);
    cancelCrop(setAdjustments);
    const now = useEditorStore.getState().adjustments as Adjustments & { lensDistortionAmount: number };
    expect([now.crop, now.exposure, now.lensDistortionAmount]).toEqual([cropA, 1, 42]);
  });

  it('makes no step when nothing in the crop changed', () => {
    openCrop();
    cancelCrop(setAdjustments);
    expect(steps).toEqual([]);
    expect(useUIStore.getState().activePanel).toBe(Panel.Adjustments);
  });

  it("takes the edit that loads after Crop opened, and the next photo's when the photo changes", () => {
    openCrop();
    open('a.raf', { ...INITIAL_ADJUSTMENTS, crop: cropB }); // the saved edit arrives late
    edit({ crop: cropA });
    cancelCrop(setAdjustments);
    expect(useEditorStore.getState().adjustments.crop).toEqual(cropB);

    openCrop();
    open('c.raf', { ...INITIAL_ADJUSTMENTS, rotation: 2 });
    edit({ rotation: 0 });
    cancelCrop(setAdjustments);
    expect(useEditorStore.getState().adjustments.rotation).toBe(2);
  });

  it('keeps what Enter applied: the next Escape goes back to that, not the crop before it', () => {
    openCrop();
    edit({ crop: cropB });
    useUIStore.getState().setPanel(Panel.Adjustments); // Enter or a double-click
    openCrop();
    edit({ crop: cropA });
    cancelCrop(setAdjustments);
    expect(useEditorStore.getState().adjustments.crop).toEqual(cropB);
  });
});

describe('withGeometry', () => {
  it('is the same object when the geometry is unchanged', () => {
    const adjustments: Adjustments = { ...INITIAL_ADJUSTMENTS, crop: cropA };
    const all = Object.fromEntries(CROP_CANCEL_KEYS.map((k) => [k, adjustments[k]]));
    expect(withGeometry(adjustments, all)).toBe(adjustments);
  });

  it('covers crop, ratio, straighten, rotation, flips and perspective', () => {
    for (const key of ['crop', 'aspectRatio', 'rotation', 'flipHorizontal', 'flipVertical', 'orientationSteps']) {
      expect(CROP_CANCEL_KEYS).toContain(key);
    }
    expect(CROP_CANCEL_KEYS).toContain('guidedPerspective');
    expect(CROP_CANCEL_KEYS).not.toContain('lensDistortionAmount');
  });
});
