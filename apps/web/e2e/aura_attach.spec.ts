import { expect, test } from '@playwright/test';
import {
  CARD,
  moveCard,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const DECK = 'UI4 Aura Attach Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    [
      '10 Synthetic Squire',
      '10 Synthetic Spiritcaller',
      '10 Synthetic Rampart',
      '10 Synthetic Forest',
    ].join('\n'),
  );
});

test('an Aura entering without being cast asks on the table which permanent it enchants', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [CARD.squire, CARD.spiritcaller, CARD.rampart],
  });
  await moveCard(page, CARD.squire, 'hand', 'battlefield', me);
  await moveCard(page, CARD.spiritcaller, 'hand', 'battlefield', me);
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });

  // Moving the Aura straight onto the battlefield without casting it asks what it enchants.
  await moveCard(page, CARD.rampart, 'hand', 'battlefield', me);
  await takeSeat(page, me);

  const status = page.locator('.pass-status');
  await expect(status).toHaveText('Choose what the Aura enchants', { timeout: 10000 });

  const legal = page.locator('.viewer-seat-area .bf-tile.target-legal');
  await expect(legal).toHaveCount(2);
  await takeScreenshot(page, 'aura-attach.png');

  const squire = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Squire' });
  await squire.click();

  await expect(status).not.toHaveText('Choose what the Aura enchants');
  await expect(squire.locator('.pt')).toHaveText('4/4', { timeout: 10000 });
});
