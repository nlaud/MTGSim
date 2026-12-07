import { expect, test } from '@playwright/test';
import {
  CARD,
  clickHandCard,
  moveCard,
  passButton,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const CASE_DECK = 'M5 Case Deck';

test.describe('M5 table UI: Cases and stations', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(
      request,
      CASE_DECK,
      ['10 Synthetic Casebook', '10 Synthetic Gunboat', '20 Synthetic Scout'].join('\n'),
    );
  });

  test('a Case shows a solved badge once its condition holds at the end step', async ({ page }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [CASE_DECK, CASE_DECK], {
      needs: [CARD.casebook, CARD.scout],
    });
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    await clickHandCard(page, 'Synthetic Casebook');
    await passOnce(page);
    await clickHandCard(page, 'Synthetic Scout');
    await passOnce(page);
    const tile = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Casebook' });
    await expect(tile).toBeVisible({ timeout: 10000 });
    await expect(tile.locator('.badge-solved')).toHaveCount(0);
    await takeScreenshot(page, 'm5-case-unsolved.png');
    for (let i = 0; i < 30 && (await tile.locator('.badge-solved').count()) === 0; i++) {
      if (await passButton(page).isEnabled()) await passButton(page).click();
      await page.waitForTimeout(150);
    }
    await expect(tile.locator('.badge-solved')).toContainText('Solved', { timeout: 10000 });
    await takeScreenshot(page, 'm5-case-solved.png');
  });

  test('stationing a Spacecraft taps a creature and shows the charge counters', async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [CASE_DECK, CASE_DECK], {
      needs: [CARD.spacecraft, CARD.scout],
    });
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    await moveCard(page, CARD.spacecraft, 'hand', 'battlefield', me);
    await moveCard(page, CARD.scout, 'hand', 'battlefield', me);
    const ship = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Gunboat' });
    await expect(ship).toBeVisible({ timeout: 10000 });
    await ship.click();
    await page
      .getByRole('button', { name: /ability|station/i })
      .first()
      .click();
    // The creature to tap is picked on the table.
    const scout = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Scout' });
    await scout.click();
    await takeScreenshot(page, 'm5-station-pick.png');
    await page
      .getByRole('button', { name: /^(crew|confirm|tap)/i })
      .first()
      .click();
    await passOnce(page);
    await expect(ship.locator('.badge-charge')).toContainText('Charge 2/2', { timeout: 10000 });
    await takeScreenshot(page, 'm5-station-charged.png');
  });
});
