import fs from 'node:fs';
import path from 'node:path';
import { expect, test } from '@playwright/test';

test('mute toggle works, persists across reload, and clicking around produces no console errors', async ({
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

  // 2. Toggle mute: sound is now muted, button offers to unmute sounds
  await muteBtn.click();
  const unmuteBtn = page.getByRole('button', { name: 'Unmute sounds' });
  await expect(unmuteBtn).toBeVisible();

  // Take screenshot of top bar in muted state
  await topBar.screenshot({
    path: path.join(screenshotDir, 'topbar-muted.png'),
  });

  // 3. Persist across reload: reload the page and verify it remains muted
  await page.reload();
  await expect(page.getByRole('button', { name: 'Unmute sounds' })).toBeVisible();

  // 4. Unmute again and verify persistence
  await page.getByRole('button', { name: 'Unmute sounds' }).click();
  await expect(page.getByRole('button', { name: 'Mute sounds' })).toBeVisible();
  await page.reload();
  await expect(page.getByRole('button', { name: 'Mute sounds' })).toBeVisible();

  // 5. Click around navigation and buttons: produces no console errors
  await page.getByRole('link', { name: 'Decks' }).click();
  await expect(page).toHaveURL(/\/decks/);

  await page.getByRole('link', { name: 'Table' }).click();
  await expect(page).toHaveURL('/');

  const seat3Btn = page.getByRole('button', { name: '3 seats' });
  if (await seat3Btn.isVisible()) {
    await seat3Btn.click();
    await page.getByRole('button', { name: '2 seats' }).click();
  }

  // Hover and click mute toggle once more
  await page.getByRole('button', { name: 'Mute sounds' }).hover();
  await page.getByRole('button', { name: 'Mute sounds' }).click();
  await page.getByRole('button', { name: 'Unmute sounds' }).click();

  expect(consoleErrors).toEqual([]);
});
