import { expect, type Page } from '@playwright/test';

/** The hand, and the second hand next to it with the cards to cast from other zones. */
const WRAPPER = {
  hand: '.hand-wrapper:not(.outside-hand)',
  second: '.hand-wrapper.outside-hand',
} as const;

/**
 * Opens the folded hand the way a player does: the pointer comes over the top of it, the part
 * that shows over the foot of the battlefield. A hand that folded for a card just played
 * opens once the pointer moves over it again, so the pointer moves until the hand is open.
 * `which` picks the hand or the second hand.
 */
export async function openHand(page: Page, which: keyof typeof WRAPPER = 'hand'): Promise<void> {
  const selector = WRAPPER[which];
  const hand = page.locator(selector);
  let nudge = 0;
  await expect(async () => {
    nudge = (nudge + 1) % 2;
    await hand.hover({ position: { x: 24 + nudge * 4, y: 6 } });
    await page.waitForFunction(
      (sel) => {
        const el = document.querySelector(sel);
        return el !== null && getComputedStyle(el).transform === 'none';
      },
      selector,
      { timeout: 400 },
    );
  }).toPass({ timeout: 10000 });
}
