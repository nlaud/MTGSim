import { expect, test } from '@playwright/test';
import {
  CARD,
  clickHandCard,
  makeTokens,
  moveCard,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const DECK = 'R3 Division Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    ['20 Synthetic Splitting Flare', '20 Synthetic Mountain'].join('\n'),
  );
});

test('a spell that divides damage asks for the parts while it is cast', async ({ page }) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [DECK, DECK], {
    needs: [CARD.splittingFlare, CARD.mountain],
  });
  await moveCard(page, CARD.mountain, 'hand', 'battlefield', me);
  await makeTokens(page, 'Synthetic Cub', opp, '1', '2', '2');
  await makeTokens(page, 'Synthetic Brute', opp, '1', '4', '4');
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Splitting Flare');
  // Both targets are creatures on the table: a click on each picks it.
  const cub = page.locator('.other-seats .bf-tile.target-legal', { hasText: 'Synthetic Cub' });
  const brute = page.locator('.other-seats .bf-tile.target-legal', {
    hasText: 'Synthetic Brute',
  });
  await cub.click();
  await brute.click();

  // The amount is divided on the target tiles before the cost is paid, and confirmed in the panel.
  await expect(page.locator('.pass-status')).toContainText('Divide 4: all divided');
  await expect(page.getByLabel('Amount for Synthetic Cub')).toHaveText('2');
  await expect(page.getByLabel('Amount for Synthetic Brute')).toHaveText('2');
  await page.getByRole('button', { name: 'Less for Synthetic Brute' }).click();
  await expect(page.locator('.pass-status')).toContainText('Divide 4: 1 left to give');
  await expect(page.getByRole('button', { name: 'Confirm' })).toBeDisabled();
  await page.getByRole('button', { name: 'More for Synthetic Cub' }).click();
  await expect(page.getByLabel('Amount for Synthetic Cub')).toHaveText('3');
  await expect(page.getByLabel('Amount for Synthetic Brute')).toHaveText('1');
  await expect(page.locator('.pass-status')).toContainText('Divide 4: all divided');
  await takeScreenshot(page, 'division-table.png');
  await page.getByRole('button', { name: 'Confirm' }).click();

  await page.getByRole('button', { name: 'Auto pay' }).click();
  await passOnce(page);
  // The Cub took 3 and died, and the Brute took 1 and lives.
  await expect(page.locator('.other-seats .bf-tile', { hasText: 'Synthetic Cub' })).toHaveCount(0);
  await expect(page.locator('.other-seats .bf-tile', { hasText: 'Synthetic Brute' })).toHaveCount(
    1,
  );
});
