import type { Locator, Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import type { SeatView } from '../src/generated/SeatView';
import {
  CARD,
  clickHandCard,
  currentView,
  passButton,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeSeat,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'dungeon';
const DECK = 'Verify Dungeon Deck';
/** Ventures with no dungeon card in its list, so the player picks one of all the dungeons. */
const PLAIN_DECK = 'Verify Venture Deck';

/** Passes with Space, the pass key, as a player does, until the target shows. */
async function passUntilShown(page: Page, target: Locator) {
  for (let i = 0; i < 8; i++) {
    if (await target.isVisible()) return;
    await expect(passButton(page)).toBeEnabled({ timeout: 10000 });
    await page.keyboard.press('Space');
    await page.waitForTimeout(500);
  }
  await expect(target).toBeVisible();
}

async function resolveStack(page: Page) {
  for (let i = 0; i < 6; i++) {
    const view = (await currentView(page)) as SeatView | null;
    if (!view || view.stack.length === 0) return;
    await passOnce(page);
    await page.waitForTimeout(500);
  }
}

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    ['20 Synthetic Delver', '19 Synthetic Forest', 'Sideboard', '1 Synthetic Warren'].join('\n'),
  );
  await seedDeck(request, PLAIN_DECK, ['20 Synthetic Delver', '20 Synthetic Forest'].join('\n'));
});

test('picking a dungeon: the dialog, its hover state, and the dungeon it brings in', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [PLAIN_DECK, PLAIN_DECK], {
    needs: [[CARD.delver, 1]],
  });
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Delver');
  const dialog = page.getByRole('dialog', { name: 'Venture into the dungeon' });
  await passUntilShown(page, dialog);
  // Nothing in the dialog looks hovered or picked until the pointer is over a card.
  await page.mouse.move(5, 5);
  // The pass key opened the dialog, so a focused card would show the keyboard focus ring.
  await expect(dialog.locator(':focus-visible')).toHaveCount(0);
  await shot(
    page,
    FEATURE,
    'pick-dialog',
    'The dungeon pick dialog as it opens: no card is outlined.',
    dialog,
  );
  const burrow = dialog.getByRole('button', { name: 'Synthetic Burrow' });
  await hoverShot(
    page,
    FEATURE,
    'pick-hover',
    'Hover on a dungeon card in the pick dialog.',
    burrow,
    dialog,
  );
  await burrow.click();

  const badge = page.locator('.viewer-seat-area .dungeon-badge');
  await expect(badge).toHaveAttribute(
    'aria-label',
    'Synthetic Burrow, the venture marker is in Synthetic Mouth',
    { timeout: 10000 },
  );
  await shot(
    page,
    FEATURE,
    'badge',
    'The picked dungeon in the command zone, with the marker on its top room.',
    badge,
  );
});

test('venturing: the badge, its zoom, and picking the next room on the card', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], { needs: [[CARD.delver, 2]] });
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Delver');
  const badge = page.locator('.viewer-seat-area .dungeon-badge');
  await passUntilShown(page, badge);
  await resolveStack(page);

  const zoom = page.locator('.zoom-wrap .dungeon-face');
  await hoverShot(
    page,
    FEATURE,
    'badge-hover-zoom',
    'Hover on the dungeon badge shows the large card.',
    badge,
    page.locator('.zoom-wrap'),
  );
  await expect(zoom).toBeVisible();
  await page.mouse.move(5, 5);

  await clickHandCard(page, 'Synthetic Delver');
  const status = page.locator('.pass-status');
  await passUntilShown(page, status.filter({ hasText: 'Choose the next room' }));
  const card = page.locator('.viewer-seat-area .dungeon-card');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'room-pick',
    'Choosing the next room: the rooms the marker can go to are outlined on the card.',
    card,
  );
  const right = card.getByRole('button', { name: /^Synthetic Right Wing/ });
  await hoverShot(
    page,
    FEATURE,
    'room-pick-hover',
    'Hover on a room the marker can go to.',
    right,
    card,
  );
  await right.click();
  await expect(badge).toHaveAttribute(
    'aria-label',
    'Synthetic Warren, the venture marker is in Synthetic Right Wing',
    { timeout: 10000 },
  );
});

for (const seats of [3, 4]) {
  test(`venturing at ${seats.toString()} seats: the dungeon card opens over the table`, async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const decks = Array.from({ length: seats }, () => DECK);
    const { me } = await startSandboxGame(page, decks, { needs: [[CARD.delver, 2]] });
    await takeSeat(page, me);
    await clickHandCard(page, 'Synthetic Delver');
    const badge = page.locator('.viewer-seat-area .dungeon-badge');
    await passUntilShown(page, badge);
    await resolveStack(page);
    await clickHandCard(page, 'Synthetic Delver');
    const status = page.locator('.pass-status');
    await passUntilShown(page, status.filter({ hasText: 'Choose the next room' }));
    const card = page.locator('.viewer-seat-area .dungeon-card');
    await expect(card).toBeVisible();
    await page.mouse.move(5, 5);
    await shot(
      page,
      FEATURE,
      `room-pick-${seats.toString()}-seats`,
      `Choosing the next room at ${seats.toString()} seats: the card opens over the table, in front of the log.`,
    );
    // Nothing covers the card: the point at the middle of each room belongs to the card.
    for (const room of await card.locator('.dungeon-room, .dungeon-spot').all()) {
      const box = await room.boundingBox();
      if (!box) continue;
      const onTop = await page.evaluate(
        ({ x, y }) => document.elementFromPoint(x, y)?.closest('.dungeon-card') !== null,
        { x: box.x + box.width / 2, y: box.y + box.height / 2 },
      );
      expect(onTop, 'a room of the dungeon card is covered').toBe(true);
    }
  });
}
