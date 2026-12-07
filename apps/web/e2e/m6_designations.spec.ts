import { expect, test } from '@playwright/test';
import {
  CARD,
  clickHandCard,
  keepEveryHand,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const M6_DECK = 'M6 Designation Deck';
const RESTART_DECK = 'M6 Restart Deck';

test.describe('M6 table UI: the monarch and day and night', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(
      request,
      M6_DECK,
      [
        '8 Synthetic Crown',
        '8 Synthetic Dayfall',
        '8 Synthetic Nightfall',
        '16 Synthetic Scout',
      ].join('\n'),
    );
    await seedDeck(request, RESTART_DECK, ['8 Synthetic Reset', '32 Synthetic Scout'].join('\n'));
  });

  test('restarting the game sends every player back to the opening hands', async ({ page }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [RESTART_DECK, RESTART_DECK], {
      needs: [CARD.reset],
    });
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    await clickHandCard(page, 'Synthetic Reset');
    await passOnce(page);
    await expect(page.locator('.second-bar .turn-label')).toContainText('Mulligans', {
      timeout: 10000,
    });
    await expect(page.getByRole('button', { name: 'Keep', exact: true })).toBeVisible();
    await takeScreenshot(page, 'm6-restart-mulligan.png');
    await keepEveryHand(page);
    await expect(page.locator('.second-bar .turn-label')).toContainText('Turn 1');
    await takeScreenshot(page, 'm6-restart-first-turn.png');
  });

  test('the monarch has a crown tag in the seat header', async ({ page }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [M6_DECK, M6_DECK], { needs: [CARD.crown] });
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    await expect(page.locator('.seat-tag.monarch')).toHaveCount(0);
    await clickHandCard(page, 'Synthetic Crown');
    await passOnce(page);
    const crown = page.locator('.viewer-seat-area .seat-tag.monarch');
    await expect(crown).toBeVisible({ timeout: 10000 });
    await expect(crown).toContainText('Monarch');
    await takeScreenshot(page, 'm6-monarch-crown.png');
  });

  test('the turn bar shows day or night once the game has either', async ({ page }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [M6_DECK, M6_DECK], {
      needs: [CARD.dayfall, CARD.nightfall],
    });
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    await expect(page.locator('.second-bar .day-night')).toHaveCount(0);
    await clickHandCard(page, 'Synthetic Dayfall');
    await passOnce(page);
    const indicator = page.locator('.second-bar .day-night');
    await expect(indicator).toContainText('Day', { timeout: 10000 });
    await takeScreenshot(page, 'm6-day.png');
    await clickHandCard(page, 'Synthetic Nightfall');
    await passOnce(page);
    await expect(indicator).toContainText('Night', { timeout: 10000 });
    await expect(indicator).toHaveClass(/night/);
    await takeScreenshot(page, 'm6-night.png');
  });
});
