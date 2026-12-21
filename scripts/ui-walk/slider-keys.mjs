// Slider Keys, checked in the real frontend (headless browser, stub bridge): open a photo, turn the
// mode on with Shift+K, hold E (Exposure) and press Up four times, then drag up on the photo. While E
// is down the slider and its value show over the photo and nothing else moved; letting go of E makes
// one History step (src/argentum/sliderKeys.ts).
//
//   node scripts/ui-walk/slider-keys.mjs [--shot <file.png>]
//
// --shot saves the window while E is held, with the overlay, for a pull request.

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

    const key = (type, code, key, keyCode, modifiers = 0) =>
      page.send('Input.dispatchKeyEvent', {
        type,
        code,
        key,
        modifiers,
        windowsVirtualKeyCode: keyCode,
        nativeVirtualKeyCode: keyCode,
      });
    const state = () =>
      w.evaluate(`(async () => {
        const { useEditorStore } = await import('/src/store/useEditorStore.ts');
        const { useSettingsStore } = await import('/src/store/useSettingsStore.ts');
        const s = useEditorStore.getState();
        const held = document.querySelector('[data-slider-keys-held]');
        const on = document.querySelector('[data-slider-keys-on]');
        return {
          mode: useSettingsStore.getState().appSettings?.sliderKeysOn === true,
          exposure: s.adjustments.exposure || 0,
          steps: s.history.length - 1,
          dragging: s.isSliderDragging,
          held: held ? held.textContent : null,
          badge: on ? on.textContent : null,
          panelOpen: document.querySelector('[data-argentum-export]') !== null,
        };
      })()`);

    const problems = [];
    const expect = (ok, what) => ok || problems.push(what);

    const before = await state();
    expect(!before.mode && before.badge === null, 'the mode starts off, with nothing drawn');

    // Shift+K turns it on.
    await key('rawKeyDown', 'KeyK', 'K', 75, SHIFT);
    await key('keyUp', 'KeyK', 'K', 75, SHIFT);
    await w.settle();
    const on = await state();
    expect(on.mode, 'Shift+K turned Slider Keys on');
    expect(on.badge === 'Slider Keys On', `the status reads "${on.badge}"`);

    // Hold E, press Up four times: Exposure +0.4, drawn over the photo, no History step yet.
    await key('rawKeyDown', 'KeyE', 'e', 69);
    for (let i = 0; i < 4; i += 1) {
      await key('rawKeyDown', 'ArrowUp', 'ArrowUp', 38);
      await key('keyUp', 'ArrowUp', 'ArrowUp', 38);
    }
    await w.settle();
    const held = await state();
    expect(Math.abs(held.exposure - 0.4) < 1e-6, `Exposure is ${held.exposure}, not 0.4`);
    expect(held.held === 'Exposure +0.40', `the overlay reads "${held.held}"`);
    expect(held.steps === before.steps, 'a History step was made while the letter was still down');
    if (shot) {
      const { data } = await page.send('Page.captureScreenshot', { format: 'png' });
      writeFileSync(shot, Buffer.from(data, 'base64'));
    }

    // Drag up on the photo: 16 pixels a step, 0.1 each.
    const box = await w.evaluate(`(() => {
      const svg = [...document.querySelectorAll('svg')].find(
        (s) => s.style.position === 'absolute' && s.style.width.endsWith('px'),
      );
      const r = svg.getBoundingClientRect();
      return { x: r.left, y: r.top, width: r.width, height: r.height };
    })()`);
    const at = { x: box.x + box.width / 2, y: box.y + box.height / 2 };
    const mouse = (type, y, extra = {}) =>
      page.send('Input.dispatchMouseEvent', { type, x: at.x, y, button: 'left', ...extra });
    await mouse('mouseMoved', at.y, { button: 'none' });
    await mouse('mousePressed', at.y, { buttons: 1, clickCount: 1 });
    for (let i = 1; i <= 4; i += 1) await mouse('mouseMoved', at.y - 8 * i, { buttons: 1 });
    await mouse('mouseReleased', at.y - 32, { buttons: 0, clickCount: 1 });
    await w.settle();
    const dragged = await state();
    expect(Math.abs(dragged.exposure - 0.6) < 1e-6, `after the drag Exposure is ${dragged.exposure}, not 0.6`);

    // Let go of E: one History step for all of it.
    await key('keyUp', 'KeyE', 'e', 69);
    await w.settle();
    const done = await state();
    expect(done.steps === before.steps + 1, `${done.steps - before.steps} History steps, not one`);
    expect(done.held === null, 'the overlay stayed after E was let go');

    // With the mode still on, a letter typed into a text field reaches the field and moves nothing.
    await w.evaluate(`(() => {
      const box = document.createElement('input');
      box.id = 'slider-keys-probe';
      box.type = 'text';
      document.body.appendChild(box);
      box.focus();
    })()`);
    const exposureBefore = (await state()).exposure;
    await page.send('Input.dispatchKeyEvent', {
      type: 'keyDown',
      code: 'KeyE',
      key: 'e',
      text: 'e',
      windowsVirtualKeyCode: 69,
      nativeVirtualKeyCode: 69,
    });
    await key('keyUp', 'KeyE', 'e', 69);
    await key('rawKeyDown', 'ArrowUp', 'ArrowUp', 38);
    await key('keyUp', 'ArrowUp', 'ArrowUp', 38);
    await w.settle();
    const typed = await w.evaluate(`(() => {
      const box = document.getElementById('slider-keys-probe');
      const value = box.value;
      box.remove();
      return value;
    })()`);
    const afterTyping = await state();
    expect(typed === 'e', `the text field got "${typed}", not "e"`);
    expect(afterTyping.exposure === exposureBefore, 'typing "e" into a text field moved Exposure');
    expect(afterTyping.held === null, 'the overlay showed for a letter typed into a field');

    // V is Vibrance's letter and also the Black & White switch (BlackWhite.tsx, a window listener outside the
    // shortcut list). With the mode on, holding V moves Vibrance and the switch does not fire, down or up.
    const bw = () =>
      w.evaluate(`(async () => {
        const { useEditorStore } = await import('/src/store/useEditorStore.ts');
        const { isBlackWhite } = await import('/src/argentum/BlackWhite.tsx');
        const a = useEditorStore.getState().adjustments;
        return { blackWhite: isBlackWhite(a), vibrance: a.vibrance || 0 };
      })()`);
    await key('rawKeyDown', 'KeyV', 'v', 86);
    await key('rawKeyDown', 'ArrowUp', 'ArrowUp', 38);
    await key('keyUp', 'ArrowUp', 'ArrowUp', 38);
    await w.settle();
    const heldV = await bw();
    expect(
      heldV.vibrance === 5 && !heldV.blackWhite,
      `V held: vibrance ${heldV.vibrance}, black and white ${heldV.blackWhite}`,
    );
    await key('keyUp', 'KeyV', 'v', 86);
    await w.settle();
    expect(!(await bw()).blackWhite, 'letting go of V switched to Black & White');

    // E on its own is Export's again once the letter is up and the mode is off.
    await key('rawKeyDown', 'KeyK', 'K', 75, SHIFT);
    await key('keyUp', 'KeyK', 'K', 75, SHIFT);
    await w.settle();
    const off = await state();
    expect(!off.mode && off.badge === null, 'Shift+K did not turn it off');
    expect(w.errors.length === 0, `errors with the mode on: ${w.errors.map((e) => e.text.split('\n')[0]).join(' | ')}`);
    const quiet = w.errors.length;
    // With the mode off V does what it always did: the Black & White switch, and Vibrance stays where it was.
    await key('rawKeyDown', 'KeyV', 'v', 86);
    await key('keyUp', 'KeyV', 'v', 86);
    await w.settle();
    const offV = await bw();
    expect(
      offV.blackWhite && offV.vibrance === 5,
      `mode off, V: black and white ${offV.blackWhite}, vibrance ${offV.vibrance}`,
    );
    // The Black & White switch asks for an automatic mix, which the walk's stub does not answer: only that, and only now.
    const later = w.errors.slice(quiet);
    expect(
      later.every((e) => /black_white_auto/.test(e.text)),
      `errors: ${later.map((e) => e.text.split('\n')[0]).join(' | ')}`,
    );

    if (problems.length) throw new Error(problems.join('; '));
    console.log('Slider Keys: Shift+K, E held, four Up presses and a drag moved Exposure to +0.60, one History step.');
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
