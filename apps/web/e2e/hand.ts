import type { Page } from '@playwright/test';

/**
 * Opens the folded hand the way a player does: the pointer comes over the top of it, the part
 * that shows over the foot of the battlefield. Resolves once the hand has opened.
 */
export async function openHand(page: Page): Promise<void> {
  await page.locator('.hand-wrapper').hover({ position: { x: 24, y: 6 } });
  await page.waitForFunction(() => {
    const hand = document.querySelector('.hand-wrapper');
    return hand !== null && getComputedStyle(hand).transform === 'none';
  });
}
