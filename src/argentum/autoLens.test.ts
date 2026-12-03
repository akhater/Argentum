// Auto lens correction on the open photo is one editor step, found as the backend finds it
// (argentum/autoLens.ts, RapidRAW 0570602f).
import { beforeEach, describe, expect, it, vi } from 'vitest';

const backend = vi.hoisted(() => ({
  lens: null as [string, string] | null,
  calls: [] as string[],
}));

vi.mock('@tauri-apps/api/core', () => ({
  invoke: (command: string) => {
    backend.calls.push(command);
    if (command === 'autodetect_lens') return Promise.resolve(backend.lens);
    if (command === 'get_lens_distortion_params') return Promise.resolve({ k1: 0.01 });
    return Promise.reject(new Error(`unexpected ${command}`));
  },
}));

import { applyAutoLensToOpenPhoto } from './autoLens';
import { useEditorStore } from '../store/useEditorStore';
import type { Adjustments } from '../utils/adjustments';

const exif = { Make: 'Canon', Model: 'Canon EOS R6m3', LensModel: 'RF24-105mm F4 L IS USM' };
const before = {
  exposure: 0.7,
  lensCorrectionMode: 'manual',
  lensMaker: 'Old',
  lensModel: 'Old lens',
  lensDistortionParams: null,
  lensDistortionEnabled: false,
  lensTcaEnabled: false,
  lensVignetteEnabled: false,
} as unknown as Adjustments;

/** Runs it on the open photo and returns every edit step it made. */
async function run(path = '/p/a.CR3', open = '/p/a.CR3') {
  useEditorStore.setState({ selectedImage: { path: open } as never });
  const steps: Adjustments[] = [];
  await applyAutoLensToOpenPhoto({ path, exif }, (update) => steps.push(update(before)));
  return steps;
}

describe('auto lens correction on the open photo', () => {
  beforeEach(() => {
    backend.calls = [];
    backend.lens = null;
  });

  it('puts the matched lens and its parameters on in one step, keeping the rest of the edit', async () => {
    backend.lens = ['Canon', 'Canon RF 24-105mm F4L IS USM'];
    const steps = await run();
    expect(steps).toHaveLength(1);
    expect(steps[0]).toMatchObject({
      exposure: 0.7,
      lensCorrectionMode: 'auto',
      lensMaker: 'Canon',
      lensModel: 'Canon RF 24-105mm F4L IS USM',
      lensDistortionParams: { k1: 0.01 },
      lensDistortionEnabled: true,
      lensTcaEnabled: true,
      lensVignetteEnabled: true,
    });
    expect(backend.calls).not.toContain('apply_auto_lens_correction_to_paths');
  });

  it('with no match, switches auto on with no lens, as the backend leaves such a photo', async () => {
    const steps = await run();
    expect(steps).toHaveLength(1);
    expect(steps[0]).toMatchObject({ lensCorrectionMode: 'auto', lensMaker: null, lensModel: null });
  });

  it('writes nothing once another photo is open', async () => {
    backend.lens = ['Canon', 'Canon RF 24-105mm F4L IS USM'];
    expect(await run('/p/a.CR3', '/p/b.CR3')).toEqual([]);
    backend.lens = null;
    expect(await run('/p/a.CR3', '/p/b.CR3')).toEqual([]);
  });
});
