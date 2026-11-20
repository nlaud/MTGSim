import { expect, type Page } from '@playwright/test';

/**
 * Opens the folded hand the way a player does: the pointer comes over the top of it, the part
 * that shows over the foot of the battlefield. A hand that folded for a card just played
 * opens once the pointer moves over it again, so the pointer moves until the hand is open.
 */
export async function openHand(page: Page): Promise<void> {
  const hand = page.locator('.hand-wrapper');
  let nudge = 0;
  await expect(async () => {
    nudge = (nudge + 1) % 2;
    await hand.hover({ position: { x: 24 + nudge * 4, y: 6 } });
    await page.waitForFunction(
      () => {
        const el = document.querySelector('.hand-wrapper');
        return el !== null && getComputedStyle(el).transform === 'none';
      },
      undefined,
      { timeout: 400 },
    );
  }).toPass({ timeout: 10000 });
}
