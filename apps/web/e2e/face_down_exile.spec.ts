import { expect, test } from '@playwright/test';
import type { SeatView } from '../src/generated/SeatView';
import { openHand } from './hand';
import {
  CARD,
  clickHandCard,
  currentView,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

// Every card is the same, so the card on top of the library is known.
const DECK = 'F2 Spyglass Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, '40 Synthetic Spyglass');
});

test('a card exiled face down is cast from the second hand by the player who looked at it', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], { needs: [CARD.spyglass] });
  const other = me === 0 ? 1 : 0;
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  const tiles = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Spyglass' });
  await clickHandCard(page, 'Synthetic Spyglass');
  await passOnce(page);
  await expect(tiles).toBeVisible({ timeout: 10000 });
  await expect(page.locator('.outside-hand')).toHaveCount(0);

  // Its ability exiles the top card face down.
  await tiles.click();
  const ability = page.locator('.ability-menu .ability-item.legal');
  await expect(ability.locator('.ability-effect')).toHaveText(
    'Exile the top card of your library face down and look at it',
  );
  await takeScreenshot(page, 'face-down-exile-ability.png');
  await ability.click();
  await expect(page.locator('.stack-panel .stk')).toBeVisible({ timeout: 10000 });
  await passOnce(page);

  const secondHand = page.getByRole('list', { name: 'Cards you can cast from other zones' });
  const hidden = secondHand.getByRole('button', {
    name: /^Synthetic Spyglass.*, in Exile \(click to cast spell\)$/,
  });
  await expect(hidden).toBeVisible({ timeout: 10000 });
  await openHand(page, 'second');
  await takeScreenshot(page, 'face-down-exile-second-hand.png');

  // The other player is told neither the card nor that it can be cast.
  await takeSeat(page, other);
  await expect(page.locator('.outside-hand')).toHaveCount(0);
  await expect
    .poll(async () => {
      const view = (await currentView(page)) as SeatView | null;
      return view?.exile.map((group) => ({
        hidden: group.state.faceDown,
        kind: group.state.kind,
      }));
    })
    .toEqual([{ hidden: true, kind: null }]);
  await takeScreenshot(page, 'face-down-exile-other-seat.png');

  await takeSeat(page, me);
  await openHand(page, 'second');
  await hidden.click();
  await passOnce(page);
  // The other seat took full control when it was visited, so it passes too.
  await expect(page.getByText(`Seat ${(other + 1).toString()} has priority`)).toBeVisible({
    timeout: 10000,
  });
  await passOnce(page);
  await takeSeat(page, me);
  await expect
    .poll(async () => {
      const view = (await currentView(page)) as SeatView | null;
      return view && [view.exile.length, view.battlefield.reduce((n, g) => n + Number(g.qty), 0)];
    })
    .toEqual([0, 2]);
  await expect(page.locator('.outside-hand')).toHaveCount(0);
  await takeScreenshot(page, 'face-down-exile-cast.png');
});
