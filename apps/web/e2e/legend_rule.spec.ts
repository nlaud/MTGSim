import { expect, test } from '@playwright/test';
import {
  CARD,
  clickHandCard,
  countCard,
  moveCard,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const DECK = 'UI4 Legend Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, ['20 Synthetic Groundskeeper', '20 Synthetic Forest'].join('\n'));
});

test('the legend rule asks which legendary permanent to keep', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [
      [CARD.groundskeeper, 2],
      [CARD.forest, 2],
    ],
  });
  await moveCard(page, CARD.forest, 'hand', 'battlefield', me, '2');
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  // Cast the first one and use its +1, so it has more loyalty than a new one.
  await clickHandCard(page, 'Synthetic Groundskeeper');
  await passOnce(page);
  const walker = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Groundskeeper' });
  await expect(walker).toBeVisible({ timeout: 10000 });
  await walker.click();
  await page.locator('.ability-menu .ability-item', { hasText: '[+1]' }).click();
  const forest = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Forest' });
  await forest.first().click();
  await forest.first().click();
  await passOnce(page);
  await expect(walker.locator('.badge-loyalty')).toHaveText('Loyalty 4', { timeout: 10000 });

  // The second one breaks the legend rule: its controller keeps one of the two.
  await moveCard(page, CARD.groundskeeper, 'hand', 'battlefield', me);
  // Both glow on the table, and a click on one keeps it.
  const status = page.locator('.pass-status');
  await expect(status).toHaveText('Legend rule: choose the Synthetic Groundskeeper to keep', {
    timeout: 10000,
  });
  const both = page.locator('.viewer-seat-area .bf-tile.target-legal', {
    hasText: 'Synthetic Groundskeeper',
  });
  await expect(both).toHaveCount(2);
  await takeScreenshot(page, 'legend-rule.png');
  await both.filter({ has: page.locator('.badge-loyalty', { hasText: 'Loyalty 4' }) }).click();
  await expect(status).not.toHaveText(/Legend rule/);
  await expect.poll(() => countCard(page, 'battlefield', me, CARD.groundskeeper)).toBe(1);
  await expect.poll(() => countCard(page, 'graveyard', me, CARD.groundskeeper)).toBe(1);
  await expect(walker.locator('.badge-loyalty')).toHaveText('Loyalty 4');
});
