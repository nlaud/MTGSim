import { expect, type Page } from '@playwright/test';

const WRAPPER = {
  hand: '.hand-wrapper:not(.outside-hand)',
  second: '.hand-wrapper.outside-hand',
} as const;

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
