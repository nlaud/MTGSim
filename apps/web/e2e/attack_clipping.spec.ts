import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import type { KeywordId } from '../src/generated/KeywordId';
import type { TokenDef } from '../src/generated/TokenDef';
import {
  currentView,
  passUntil,
  seedDeck,
  sendDecision,
  startSandboxGame,
  switchPov,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const DECK = 'Attack Clipping Deck';

function creature(name: string, keywords: KeywordId[] = ['haste']): TokenDef {
  return {
    name,
    cardTypes: ['creature'],
    supertypes: [],
    subtypes: [],
    colors: [],
    power: 2,
    toughness: 2,
    keywords,
    abilities: [],
    manaCost: null,
    source: null,
  };
}

/**
 * How far each attacking tile reaches past the box its row clips to, in pixels. A tile
 * counts its front card, the copies behind it in a pile, and its count badge.
 */
async function attackerOverflow(page: Page, area: string): Promise<number[]> {
  return page.evaluate((selector) => {
    const tiles = Array.from(document.querySelectorAll(`${selector} .bf-tile.attacking`));
    return tiles.map((tile) => {
      const row = tile.closest('.row');
      if (!row) return -1;
      const clip = row.getBoundingClientRect();
      const parts = Array.from(tile.querySelectorAll('.face, .ly, .count'));
      let worst = 0;
      for (const part of parts) {
        const r = part.getBoundingClientRect();
        worst = Math.max(worst, clip.top - r.top, r.bottom - clip.bottom);
      }
      return Math.round(worst * 10) / 10;
    });
  }, area);
}

test.describe('An attacking card stays whole', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(request, DECK, '40 Synthetic Plains');
  });

  for (const size of [
    { width: 1280, height: 720 },
    { width: 1920, height: 1080 },
  ]) {
    test(`at ${size.width.toString()}x${size.height.toString()}, on both sides of the table`, async ({
      page,
    }) => {
      test.setTimeout(120_000);
      await page.setViewportSize(size);
      const { me, opp } = await startSandboxGame(page, [DECK, DECK]);
      // A single creature and a pile of three, both with haste so they attack this turn.
      await sendDecision(
        page,
        { action: 'createTokens', seat: me, definition: creature('Lone Raider'), qty: '1' },
        true,
      );
      await sendDecision(
        page,
        { action: 'createTokens', seat: me, definition: creature('Raider Pack'), qty: '3' },
        true,
      );
      await takeSeat(page, me);
      await passUntil(page, (view) => view.step === 'declareAttackers');
      const mine = '.viewer-seat-area';
      await page.locator(`${mine} .bf-tile`, { hasText: 'Lone Raider' }).click();
      await page.locator(`${mine} .bf-tile`, { hasText: 'Raider Pack' }).click();
      // The whole pile attacks, so it stays one tile with copies behind it.
      await page.getByRole('button', { name: 'Attack with 3' }).click();
      const attack = page.getByRole('button', { name: /^Attack \(/ });
      await expect(attack).toBeVisible({ timeout: 5000 });
      await attack.click();
      await expect
        .poll(async () => ((await currentView(page))?.log ?? []).join(' | '), { timeout: 10000 })
        .toContain('attacks Seat');
      await expect(page.locator(`${mine} .bf-tile.attacking`)).toHaveCount(2);
      // Let the attack move and the quarter turn finish.
      await page.waitForTimeout(600);
      expect(await attackerOverflow(page, mine)).toEqual([0, 0]);
      await takeScreenshot(page, `attack-clip-mine-${size.width.toString()}.png`);

      // The defender sees the attackers move toward it, and they stay whole there too.
      await switchPov(page, opp.toString());
      const theirs = '.other-seats';
      await expect(page.locator(`${theirs} .bf-tile.attacking`)).toHaveCount(2);
      await page.waitForTimeout(600);
      expect(await attackerOverflow(page, theirs)).toEqual([0, 0]);
      await takeScreenshot(page, `attack-clip-theirs-${size.width.toString()}.png`);
    });
  }
});
