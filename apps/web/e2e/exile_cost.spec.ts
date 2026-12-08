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

const DECK = 'F2 Ghast Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, ['20 Synthetic Ghast', '20 Synthetic Cub'].join('\n'));
});

test('a card exiled to pay for a creature comes back with its ability', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [CARD.ghast, CARD.cub],
  });
  await moveCard(page, CARD.cub, 'hand', 'graveyard', me);
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  const dialog = page.locator('.graveyard-cards-dialog');
  await clickHandCard(page, 'Synthetic Ghast');
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await expect(dialog).toContainText('Up to 1 card.');
  await expect(
    page.getByText(`Seat ${(me + 1).toString()} chooses cards to exile to cast Synthetic Ghast`),
  ).toBeVisible();

  // The cast can be given up while the cost is chosen.
  await dialog.getByRole('button', { name: /Cancel/ }).click();
  await expect(dialog).toBeHidden();
  await expect.poll(() => countCard(page, 'graveyard', me, CARD.cub)).toBe(1);

  await clickHandCard(page, 'Synthetic Ghast');
  await dialog.getByRole('checkbox', { name: 'Synthetic Cub' }).click();
  await takeScreenshot(page, 'exile-cost-choice.png');
  await dialog.getByRole('button', { name: /Exile 1 card/ }).click();
  await expect(dialog).toBeHidden();
  await expect.poll(() => countCard(page, 'graveyard', me, CARD.cub)).toBe(0);
  await passOnce(page);

  const ghast = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Ghast' });
  await expect(ghast).toBeVisible({ timeout: 10000 });
  const cubsInHand = await countCard(page, 'hand', me, CARD.cub);
  await ghast.click();
  const ability = page.locator('.ability-menu .ability-item.legal');
  await expect(ability.locator('.ability-effect')).toHaveText('Return the cards exiled with this');
  await takeScreenshot(page, 'exile-cost-return.png');
  await ability.click();
  await passOnce(page);
  await expect.poll(() => countCard(page, 'hand', me, CARD.cub)).toBe(cubsInHand + 1);
});
