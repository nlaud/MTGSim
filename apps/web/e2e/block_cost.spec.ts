import { expect, test } from '@playwright/test';
import {
  CARD,
  moveCard,
  passUntil,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const DECK = 'Block Cost Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    [
      '10 Synthetic Squire',
      '10 Synthetic Toll Gate',
      '10 Synthetic Forest',
      '10 Synthetic Sage',
    ].join('\n'),
  );
});

test('blocking under a block tax shows the cost and taps a land for it', async ({ page }) => {
  test.setTimeout(150_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [CARD.squire, CARD.tollGate, CARD.forest],
  });
  await moveCard(page, CARD.squire, 'hand', 'battlefield', me);
  await moveCard(page, CARD.squire, 'hand', 'battlefield', 1 - me);
  await moveCard(page, CARD.tollGate, 'hand', 'battlefield', 1 - me);
  await moveCard(page, CARD.forest, 'hand', 'battlefield', 1 - me);
  await takeSeat(page, me);

  await passUntil(page, (view) => view.step === 'declareAttackers');
  await page
    .locator('.viewer-seat-area .bf-tile.legal-attacker', { hasText: 'Synthetic Squire' })
    .click();
  await page.getByRole('button', { name: /^Attack/ }).click();

  await passUntil(page, (view) => view.step === 'declareBlockers');
  await expect(page.getByRole('button', { name: 'No blockers' })).toBeVisible({ timeout: 10000 });
  await page
    .locator('.viewer-seat-area .bf-tile.legal-blocker', { hasText: 'Synthetic Squire' })
    .click();
  await page.locator('.other-seats .bf-tile.attacking').first().click();
  await expect(page.locator('.pass-status')).toHaveText('Declare blockers (pay 1)');
  const confirm = page.getByRole('button', { name: 'Block (1) and pay 1' });
  await expect(confirm).toBeVisible();
  await takeScreenshot(page, 'block-cost.png');
  await confirm.click();
  await expect(page.locator('.pass-status')).not.toHaveText('Declare blockers (pay 1)');
  await expect(page.getByRole('button', { name: '1 Synthetic Forest, tapped' })).toBeVisible();
});
