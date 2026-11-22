import fs from 'node:fs';
import path from 'node:path';
import { expect, test } from '@playwright/test';

interface RecordedSound {
  type: OscillatorType;
  frequencies: number[];
  duration: number;
}

test('sound behavior: hover makes no sound, click plays tick, confirm plays confirm, mute works', async ({
  page,
}) => {
  const consoleErrors: string[] = [];
  page.on('console', (msg) => {
    if (msg.type() === 'error') {
      consoleErrors.push(msg.text());
    }
  });
  page.on('pageerror', (err) => {
    consoleErrors.push(err.message);
  });

  // Intercept Web Audio API oscillators to record played sounds
  await page.addInitScript(`
    window.__recordedSounds = [];
    const origCreateOscillator = AudioContext.prototype.createOscillator;
    AudioContext.prototype.createOscillator = function () {
      const osc = origCreateOscillator.call(this);
      const frequencies = [];
      let startTime = 0;
      let stopTime = 0;

      const origSetValueAtTime = osc.frequency.setValueAtTime;
      osc.frequency.setValueAtTime = function (val, time) {
        frequencies.push(val);
        return origSetValueAtTime.call(this, val, time);
      };

      const origStart = osc.start;
      osc.start = function (time) {
        startTime = time ?? 0;
        return origStart.call(this, time);
      };

      const origStop = osc.stop;
      osc.stop = function (time) {
        stopTime = time ?? 0;
        const duration = stopTime - startTime;
        window.__recordedSounds.push({
          type: osc.type,
          frequencies: [...frequencies],
          duration,
        });
        return origStop.call(this, time);
      };

      return osc;
    };
  `);

  // Ensure screenshot output directory exists at workspace root
  const screenshotDir = path.resolve(import.meta.dirname, '../../../target/screenshots');
  try {
    fs.mkdirSync(screenshotDir, { recursive: true });
  } catch {
    // Ignore error if exists
  }

  await page.goto('/');

  const topBar = page.locator('.top-bar');
  await expect(topBar).toBeVisible();

  // 1. Initial state: sound is on by default, button offers to mute sounds
  const muteBtn = page.getByRole('button', { name: 'Mute sounds' });
  await expect(muteBtn).toBeVisible();

  // Take screenshot of top bar in unmuted state
  await topBar.screenshot({
    path: path.join(screenshotDir, 'topbar-unmuted.png'),
  });

  // 2. Hovering makes no sound
  await page.evaluate(() => {
    (window as unknown as { __recordedSounds: RecordedSound[] }).__recordedSounds = [];
  });
  await muteBtn.hover();
  await page.getByRole('link', { name: 'Decks' }).hover();
  const seat3Btn = page.getByRole('button', { name: '3 seats' });
  if (await seat3Btn.isVisible()) {
    await seat3Btn.hover();
  }
  const hoverSounds = await page.evaluate(
    () => (window as unknown as { __recordedSounds: RecordedSound[] }).__recordedSounds,
  );
  expect(hoverSounds).toHaveLength(0);

  // 3. Clicking plays the soft tick (~25 ms sine wave, ~1200 Hz)
  await page.evaluate(() => {
    (window as unknown as { __recordedSounds: RecordedSound[] }).__recordedSounds = [];
  });
  if (await seat3Btn.isVisible()) {
    await seat3Btn.click();
    const clickSounds = await page.evaluate(
      () => (window as unknown as { __recordedSounds: RecordedSound[] }).__recordedSounds,
    );
    expect(clickSounds).toHaveLength(1);
    const tick = clickSounds[0];
    expect(tick).toBeDefined();
    if (!tick) throw new Error('Expected tick to be defined');
    expect(tick.type).toBe('sine');
    // Base duration 0.025s with variation +-10% (0.0225 - 0.0275s)
    expect(tick.duration).toBeGreaterThanOrEqual(0.02);
    expect(tick.duration).toBeLessThanOrEqual(0.035);
    // Base pitch 1200 Hz with variation +-5% (1140 - 1260 Hz)
    expect(tick.frequencies).toHaveLength(1);
    const pitch = tick.frequencies[0];
    expect(pitch).toBeDefined();
    if (pitch !== undefined) {
      expect(pitch).toBeGreaterThanOrEqual(1100);
      expect(pitch).toBeLessThanOrEqual(1300);
    }
  }

  // 4. Confirm plays the confirm sound (two rising notes, ~180 ms) and not the tick
  await page.evaluate(() => {
    const btn = document.createElement('button');
    btn.setAttribute('data-sound', 'confirm');
    btn.id = 'e2e-confirm-test-btn';
    btn.textContent = 'Confirm action';
    document.body.appendChild(btn);
    (window as unknown as { __recordedSounds: RecordedSound[] }).__recordedSounds = [];
  });
  await page.locator('#e2e-confirm-test-btn').click();
  const confirmSounds = await page.evaluate(
    () => (window as unknown as { __recordedSounds: RecordedSound[] }).__recordedSounds,
  );
  expect(confirmSounds).toHaveLength(1);
  const confirmSound = confirmSounds[0];
  expect(confirmSound).toBeDefined();
  if (!confirmSound) throw new Error('Expected confirmSound to be defined');
  expect(confirmSound.type).toBe('sine');
  // Confirm duration: ~180 ms base with +-10% variation (0.162 - 0.198s)
  expect(confirmSound.duration).toBeGreaterThanOrEqual(0.15);
  expect(confirmSound.duration).toBeLessThanOrEqual(0.22);
  // Confirm has two rising notes (note 2 > note 1)
  expect(confirmSound.frequencies).toHaveLength(2);
  const f0 = confirmSound.frequencies[0];
  const f1 = confirmSound.frequencies[1];
  expect(f0).toBeDefined();
  expect(f1).toBeDefined();
  if (f0 !== undefined && f1 !== undefined) {
    expect(f1).toBeGreaterThan(f0);
  }
  // Confirm is not the tick
  expect(confirmSound.duration).toBeGreaterThan(0.1);
  await page.evaluate(() => {
    document.getElementById('e2e-confirm-test-btn')?.remove();
  });

  // 5. Toggle mute: sound is now muted, button offers to unmute sounds
  await muteBtn.click();
  const unmuteBtn = page.getByRole('button', { name: 'Unmute sounds' });
  await expect(unmuteBtn).toBeVisible();

  // Take screenshot of top bar in muted state
  await topBar.screenshot({
    path: path.join(screenshotDir, 'topbar-muted.png'),
  });

  // 6. When muted, clicking interactive elements produces no sound
  await page.evaluate(() => {
    (window as unknown as { __recordedSounds: RecordedSound[] }).__recordedSounds = [];
  });
  const seat2Btn = page.getByRole('button', { name: '2 seats' });
  if (await seat2Btn.isVisible()) {
    await seat2Btn.click();
  }
  const mutedSounds = await page.evaluate(
    () => (window as unknown as { __recordedSounds: RecordedSound[] }).__recordedSounds,
  );
  expect(mutedSounds).toHaveLength(0);

  // 7. Persist across reload: reload the page and verify it remains muted
  await page.reload();
  await expect(page.getByRole('button', { name: 'Unmute sounds' })).toBeVisible();

  // 8. Unmute again and verify persistence
  await page.getByRole('button', { name: 'Unmute sounds' }).click();
  await expect(page.getByRole('button', { name: 'Mute sounds' })).toBeVisible();
  await page.reload();
  await expect(page.getByRole('button', { name: 'Mute sounds' })).toBeVisible();

  // 9. Click around navigation and buttons: produces no console errors
  await page.getByRole('link', { name: 'Decks' }).click();
  await expect(page).toHaveURL(/\/decks/);

  await page.getByRole('link', { name: 'Table' }).click();
  await expect(page).toHaveURL('/');

  if (await seat3Btn.isVisible()) {
    await seat3Btn.click();
    await page.getByRole('button', { name: '2 seats' }).click();
  }

  // Hover and toggle mute once more
  await page.getByRole('button', { name: 'Mute sounds' }).hover();
  await page.getByRole('button', { name: 'Mute sounds' }).click();
  await page.getByRole('button', { name: 'Unmute sounds' }).click();

  expect(consoleErrors).toEqual([]);
});
