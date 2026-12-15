// Shift snaps a linear mask, checked in the real frontend (headless browser, stub bridge):
// open a photo, add a Linear mask, draw it with Shift held at a slant, and the stored mask
// must be exactly 90 degrees (src/argentum/linearEdges.ts), with no straighten started.
//
//   node scripts/ui-walk/linear-mask-snap.mjs [--shot <file.png>]
//
// --shot saves the window with the mask and its Angle row, for a pull request.

import { writeFileSync } from 'node:fs';
import { dirname, join } from 'node:path';
import { fileURLToPath } from 'node:url';
import { findBrowser, launchBrowser } from './browser.mjs';
import { EDITOR_READY } from './chapters.mjs';
import { VIEWPORT } from './check-ui.mjs';
import { startServer } from './server.mjs';
import { openSession } from './session.mjs';

const root = join(dirname(fileURLToPath(import.meta.url)), '..', '..');
const SHIFT = 8;

async function check() {
  const shotAt = process.argv.indexOf('--shot');
  const shot = shotAt > 0 ? process.argv[shotAt + 1] : null;
  const server = await startServer(root);
  let browser = null;
  try {
    browser = await launchBrowser({ executable: findBrowser(), ...VIEWPORT });
    const { page } = browser;
    const w = await openSession({ page, url: server.url, keys: { top: [], ag: [] } });
    await w.load('?open', EDITOR_READY);

    // The Masks panel, then a Linear mask, through the buttons a person presses.
    const press = async (label) => {
      const found = (await w.look()).find((c) => c.label === label);
      if (!found)
        throw new Error(`no "${label}" on screen; there are: ${(await w.look()).map((c) => c.label).join(', ')}`);
      await w.click(found, label);
    };
    await press('Masks');
    await press('Linear');

    // Draw from right to left across the photo, slanted, Shift held throughout.
    const box = await w.evaluate(`(() => {
      const r = document.querySelector('.konvajs-content').getBoundingClientRect();
      return { x: r.left, y: r.top, width: r.width, height: r.height };
    })()`);
    const from = { x: box.x + box.width * 0.7, y: box.y + box.height * 0.45 };
    const to = { x: box.x + box.width * 0.35, y: box.y + box.height * 0.53 };
    const mouse = (type, p, extra = {}) =>
      page.send('Input.dispatchMouseEvent', { type, x: p.x, y: p.y, modifiers: SHIFT, button: 'left', ...extra });
    await mouse('mouseMoved', from, { button: 'none' });
    await mouse('mousePressed', from, { buttons: 1, clickCount: 1 });
    for (let i = 1; i <= 8; i += 1) {
      const t = i / 8;
      await mouse('mouseMoved', { x: from.x + (to.x - from.x) * t, y: from.y + (to.y - from.y) * t }, { buttons: 1 });
    }
    await mouse('mouseReleased', to, { buttons: 0, clickCount: 1 });
    await w.settle();

    const result = await w.evaluate(`(async () => {
      const { useEditorStore } = await import('/src/store/useEditorStore.ts');
      const { angleOf } = await import('/src/argentum/linearEdges.ts');
      const { adjustments } = useEditorStore.getState();
      const linear = (adjustments.masks || []).flatMap((c) => c.subMasks).find((sm) => sm.type === 'linear');
      return {
        angle: linear && !linear.parameters.isInitialDraw ? angleOf(linear.parameters) : null,
        rotation: adjustments.rotation || 0,
        shown: [...document.querySelectorAll('input')].map((i) => i.value),
      };
    })()`);
    if (shot) {
      const { data } = await page.send('Page.captureScreenshot', { format: 'png' });
      writeFileSync(shot, Buffer.from(data, 'base64'));
    }
    const problems = [];
    if (result.angle !== 90) problems.push(`the mask is at ${result.angle} degrees, not exactly 90`);
    if (result.rotation !== 0) problems.push(`the press also straightened the photo by ${result.rotation} degrees`);
    if (w.errors.length) problems.push(`errors: ${w.errors.map((e) => e.text.split('\n')[0]).join(' | ')}`);
    if (problems.length) throw new Error(problems.join('; '));
    console.log('Linear mask snap: a slanted Shift-drag stored exactly 90 degrees, no straighten.');
  } finally {
    await browser?.close();
    await server.close();
  }
}

check().then(
  () => (process.exitCode = 0),
  (error) => {
    console.error(error.message);
    process.exitCode = 1;
  },
);
