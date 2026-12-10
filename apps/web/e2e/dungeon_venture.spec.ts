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
/** Ventures without any dungeon card in its list, as a normal deck does. */
const PLAIN_DECK = 'UI5 Venture Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  // The dungeon card waits in the sideboard, which is outside the game.
  await seedDeck(
    request,
    DECK,
    ['20 Synthetic Delver', '19 Synthetic Forest', 'Sideboard', '1 Synthetic Warren'].join('\n'),
  );
  await seedDeck(request, PLAIN_DECK, ['20 Synthetic Delver', '20 Synthetic Forest'].join('\n'));
});

test('a deck that lists no dungeon picks one of all the dungeons by its card', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [PLAIN_DECK, PLAIN_DECK], {
    needs: [[CARD.delver, 1]],
  });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Delver');
  const dialog = page.getByRole('dialog', { name: 'Venture into the dungeon' });
  await passUntilShown(page, dialog);
  await expect(dialog.locator('.card-choice-name')).toHaveText([
    'Synthetic Warren',
    'Synthetic Burrow',
  ]);
  await takeScreenshot(page, 'dungeon-choice.png');
  await dialog.getByRole('button', { name: 'Synthetic Burrow' }).click();

  const badge = page.locator('.viewer-seat-area .dungeon-badge');
  await expect(badge).toHaveAttribute(
    'aria-label',
    'Synthetic Burrow, the venture marker is in Synthetic Mouth',
    { timeout: 10000 },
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
  const badge = page.locator('.viewer-seat-area .dungeon-badge');
  await passUntilShown(page, badge);
  await expect(badge).toHaveAttribute(
    'aria-label',
    'Synthetic Warren, the venture marker is in Synthetic Entry',
    { timeout: 10000 },
  );
  await expect(badge.locator('.dungeon-room.current .dungeon-marker')).toHaveCount(1);
  await resolveStack(page);

  // The pointer on the small copy shows the large card where any card zoom shows.
  await badge.hover();
  const zoom = page.locator('.zoom-wrap .dungeon-face');
  await expect(zoom).toBeVisible();
  await expect(zoom.locator('.dungeon-room.current .dungeon-room-name')).toHaveText(
    'Synthetic Entry',
  );
  await expect(zoom.locator('.dungeon-room.current .dungeon-room-text')).toHaveText(
    'You gain 1 life.',
  );
  await takeScreenshot(page, 'dungeon-zoom.png');
  await page.mouse.move(0, 0);
  await expect(zoom).toHaveCount(0);

  // The second venture has two rooms to go to: the player clicks one on the dungeon card.
  await clickHandCard(page, 'Synthetic Delver');
  const status = page.locator('.pass-status');
  await passUntilShown(page, status.filter({ hasText: 'Choose the next room' }));
  await expect(status).toHaveText('Choose the next room of the dungeon', { timeout: 10000 });
  const card = page.locator('.viewer-seat-area .dungeon-card');
  await expect(card).toBeVisible();
  await expect(card.locator('.dungeon-room.current .dungeon-room-name')).toHaveText(
    'Synthetic Entry',
  );
  await expect(card.locator('button.dungeon-room.pickable')).toHaveCount(2);
  await takeScreenshot(page, 'dungeon-venture.png');

  await card.getByRole('button', { name: /^Synthetic Right Wing/ }).click();
  await expect(status).not.toHaveText('Choose the next room of the dungeon');
  await expect(badge).toHaveAttribute(
    'aria-label',
    'Synthetic Warren, the venture marker is in Synthetic Right Wing',
    { timeout: 10000 },
  );
  await expect(card).toHaveCount(0);
});
