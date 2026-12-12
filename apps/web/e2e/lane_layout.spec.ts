import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import type { TokenDef } from '../src/generated/TokenDef';
import {
  seedDeck,
  sendDecision,
  startSandboxGame,
  switchPov,
  syncCards,
  takeScreenshot,
} from './table_helpers';

const DECK = 'Lane Layout Deck';
const SIZES = [
  { width: 1280, height: 720 },
  { width: 1920, height: 1080 },
] as const;
const COUNTS = [1, 8, 20, 40];

function token(name: string, cardType: 'creature' | 'artifact' | 'land', i: number): TokenDef {
  return {
    name: `${name} ${i.toString()}`,
    cardTypes: [cardType],
    supertypes: [],
    subtypes: [],
    colors: [],
    power: cardType === 'creature' ? 2 : null,
    toughness: cardType === 'creature' ? 2 : null,
    keywords: [],
    abilities: [],
    manaCost: null,
    source: null,
  };
}

async function fillLane(
  page: Page,
  seat: number,
  count: number,
  cardType: 'creature' | 'artifact' | 'land',
  first = 0,
) {
  for (let i = first; i < first + count; i++) {
    await sendDecision(
      page,
      { action: 'createTokens', seat, definition: token('Pawn', cardType, i), qty: '1' },
      true,
    );
  }
}

/** The tiles of a row are on one line: they share a layout top (entry animations move none). */
async function expectOneLine(page: Page, rowSelector: string, expected: number) {
  const tiles = page.locator(`${rowSelector} > .bf-tile`);
  await expect(tiles).toHaveCount(expected, { timeout: 15000 });
  const tops = await tiles.evaluateAll((els) => els.map((el) => (el as HTMLElement).offsetTop));
  expect(new Set(tops).size, `tile tops ${tops.join(',')}`).toBe(1);
}

test.describe('Battlefield lanes stay on one row', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(request, DECK, `40 Synthetic Plains`);
  });

  for (const seats of [2, 3, 4]) {
    for (const size of SIZES) {
      test(`${seats.toString()} seats at ${size.width.toString()}x${size.height.toString()}`, async ({
        page,
      }) => {
        test.setTimeout(240000);
        await page.setViewportSize(size);
        const decks = Array.from({ length: seats }, () => DECK);
        const { me } = await startSandboxGame(page, decks);
        await switchPov(page, 'sandbox');
        const seat = page.locator(`.seat[data-seat="${me.toString()}"]`);
        let made = 0;
        for (const count of COUNTS) {
          await fillLane(page, me, count - made, 'creature', made);
          made = count;
          await expectOneLine(
            page,
            `.seat[data-seat="${me.toString()}"] [data-row="creatures"]`,
            count,
          );
          const row = seat.locator('[data-row="creatures"]');
          const m = await row.evaluate((el) => ({
            clientWidth: el.clientWidth,
            scrollWidth: el.scrollWidth,
            right: el.getBoundingClientRect().right,
            laneRight: el.closest('.lanes')?.getBoundingClientRect().right ?? 0,
          }));
          // A row never reaches past its lanes (so no overlap with the piles or the side panel).
          expect(m.right).toBeLessThanOrEqual(m.laneRight + 1);
          if (count >= 40) {
            // Past the smallest tile, the row scrolls inside itself.
            expect(m.scrollWidth).toBeGreaterThan(m.clientWidth);
            // A plain mouse wheel reaches the far tiles and comes back.
            await row.hover();
            const before = await row.evaluate((el) => el.scrollLeft);
            await page.mouse.wheel(0, 200);
            await expect.poll(() => row.evaluate((el) => el.scrollLeft)).toBeGreaterThan(before);
            await page.mouse.wheel(0, -10000);
            await expect.poll(() => row.evaluate((el) => el.scrollLeft)).toBe(0);
            await page.mouse.move(0, 0);
          }
          if (count === 1) expect(m.scrollWidth).toBeLessThanOrEqual(m.clientWidth);
          // The page does not scroll sideways.
          const page_ = await page.evaluate(() => ({
            sw: document.documentElement.scrollWidth,
            cw: document.documentElement.clientWidth,
          }));
          expect(page_.sw).toBeLessThanOrEqual(page_.cw);
          await takeScreenshot(
            page,
            `lanes-${seats.toString()}seats-${size.width.toString()}-${count.toString()}.png`,
          );
        }
        // The lands lane holds lands and the other permanents in rows that do not wrap either.
        await fillLane(page, me, 20, 'land');
        await fillLane(page, me, 20, 'artifact');
        await expectOneLine(page, `.seat[data-seat="${me.toString()}"] [data-row="lands"]`, 20);
        await expectOneLine(page, `.seat[data-seat="${me.toString()}"] [data-row="others"]`, 20);
        await takeScreenshot(
          page,
          `lanes-${seats.toString()}seats-${size.width.toString()}-edge.png`,
        );
      });
    }
  }
});
