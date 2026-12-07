import { expect, test } from '@playwright/test';
import type { Locator, Page } from '@playwright/test';
import type { SeatView } from '../src/generated/SeatView';
import {
  CARD,
  currentView,
  clickHandCard,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

/** Passes priority until the locator shows, so the spell and its room ability both resolve. */
async function passUntilShown(page: Page, target: Locator) {
  for (let i = 0; i < 6; i++) {
    if (await target.isVisible()) return;
    await passOnce(page);
    await page.waitForTimeout(500);
  }
}

/** Passes priority while something waits on the stack, so the room ability resolves. */
async function resolveStack(page: Page) {
  for (let i = 0; i < 6; i++) {
    const view = (await currentView(page)) as SeatView | null;
    if (!view || view.stack.length === 0) return;
    await passOnce(page);
    await page.waitForTimeout(500);
  }
}

const DECK = 'UI5 Dungeon Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  // The dungeon card waits in the sideboard, which is outside the game.
  await seedDeck(
    request,
    DECK,
    ['20 Synthetic Delver', '19 Synthetic Forest', 'Sideboard', '1 Synthetic Warren'].join('\n'),
  );
});

test('venturing brings the dungeon to the command zone and the next room is a click on its card', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], { needs: [[CARD.delver, 2]] });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  // The first venture brings the only dungeon card in, with the marker on its top room.
  await clickHandCard(page, 'Synthetic Delver');
  const chip = page.locator('.viewer-seat-area .dungeon-chip');
  await passUntilShown(page, chip);
  await expect(chip).toContainText('Synthetic Warren', { timeout: 10000 });
  await expect(chip).toContainText('Synthetic Entry');
  await resolveStack(page);

  // The second venture has two rooms to go to: the player clicks one on the dungeon card.
  await clickHandCard(page, 'Synthetic Delver');
  const status = page.locator('.pass-status');
  await passUntilShown(page, status.filter({ hasText: 'Choose the next room' }));
  await expect(status).toHaveText('Choose the next room of the dungeon', { timeout: 10000 });
  const card = page.locator('.viewer-seat-area .dungeon-card');
  await expect(card).toBeVisible();
  await expect(card.locator('.dungeon-room.current')).toHaveText('Synthetic Entry');
  await expect(card.locator('button.dungeon-room.pickable')).toHaveCount(2);
  await takeScreenshot(page, 'dungeon-venture.png');

  await card.getByRole('button', { name: 'Synthetic Right Wing' }).click();
  await expect(status).not.toHaveText('Choose the next room of the dungeon');
  await expect(chip).toContainText('Synthetic Right Wing', { timeout: 10000 });
});
