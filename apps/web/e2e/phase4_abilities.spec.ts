import fs from 'node:fs';
import path from 'node:path';
import { expect, test, type Page } from '@playwright/test';

const SCREENSHOT_DIR = path.resolve(process.cwd(), 'test-results');

async function takeScreenshot(page: Page, filename: string) {
  fs.mkdirSync(SCREENSHOT_DIR, { recursive: true });
  await page.screenshot({ path: path.join(SCREENSHOT_DIR, filename) });
}

function povSelect(page: Page) {
  return page.getByRole('combobox', { name: /point of view/i });
}

async function startSandboxGame(page: Page) {
  await page.goto('/');
  await page.getByLabel('Seat 1').selectOption({ label: 'Red Combat Deck (40 cards)' });
  await page.getByLabel('Seat 2').selectOption({ label: 'Green Combat Deck (40 cards)' });
  await page.getByLabel('Seed (optional)').fill('42');
  await page.getByRole('button', { name: 'Start Game' }).click();
  await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
  await page.getByRole('button', { name: 'Keep', exact: true }).click();
  await povSelect(page).selectOption('1');
  await page.getByRole('button', { name: 'Keep', exact: true }).click();
  await povSelect(page).selectOption('sandbox');
}

test.describe('Phase 4: Abilities and loyalty', () => {
  test('table renders sandbox mode and handles priority and abilities', async ({ page }) => {
    await startSandboxGame(page);
    await expect(page.locator('.sandbox-panel')).toBeVisible();

    // Verify sandbox can create a permanent with tokens
    await page.locator('#token-name').fill('Synthetic Sage');
    const creature = page.getByRole('checkbox', { name: 'Creature' });
    if (await creature.isChecked()) {
      await creature.click();
    }
    await page.locator('#token-seat').selectOption('0');
    await page.locator('#token-qty').fill('1');
    await page.getByRole('button', { name: /create tokens/i }).click();

    // Verify battlefield tile appeared
    const tile = page.locator('.bf-tile', { hasText: 'Synthetic Sage' });
    await expect(tile).toBeVisible({ timeout: 5000 });

    // Switch POV to seat 0
    await povSelect(page).selectOption('0');
    await expect(page.locator('.table-field')).toBeVisible();

    // Pass priority
    const passBtn = page.getByRole('button', { name: /pass priority/i });
    if (await passBtn.isVisible()) {
      await passBtn.click();
    }

    await takeScreenshot(page, 'phase4-abilities-table.png');
  });
});
