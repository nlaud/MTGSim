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

const DECK = 'R3 Graveyard Exile Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    ['10 Synthetic Ghoul', '10 Synthetic Cub', '20 Synthetic Forest'].join('\n'),
  );
});

test('a creature that exiles cards from your graveyard as it enters asks which ones', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [CARD.ghoul, CARD.cub],
  });
  // A creature card in the graveyard, for the Ghoul to exile.
  await moveCard(page, CARD.cub, 'hand', 'graveyard', me);
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Ghoul');
  await passOnce(page);
  const dialog = page.locator('.graveyard-cards-dialog');
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await expect(dialog).toContainText('Synthetic Ghoul');
  await expect(dialog).toContainText('Synthetic Cub');
  await expect(dialog.getByRole('button', { name: /Exile none/ })).toBeVisible();
  await takeScreenshot(page, 'graveyard-exile-choice.png');
  await dialog.getByRole('checkbox', { name: 'Synthetic Cub' }).click();
  await expect(dialog.getByRole('button', { name: /Exile 1 card/ })).toBeVisible();
  await takeScreenshot(page, 'graveyard-exile-chosen.png');
  await dialog.getByRole('button', { name: /Exile 1 card/ }).click();
  await expect(dialog).toBeHidden();
  await expect(
    page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Ghoul' }),
  ).toBeVisible({ timeout: 10000 });
  await expect.poll(() => countCard(page, 'graveyard', me, CARD.cub)).toBe(0);
});
