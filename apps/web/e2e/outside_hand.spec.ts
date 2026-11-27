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

const DECK = 'Outside Hand Adventure Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    ['20 Synthetic Wanderer // Synthetic Detour', '20 Synthetic Forest'].join('\n'),
  );
});

test('an Adventure card is cast as its creature from the second hand', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], { needs: [CARD.wanderer] });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  // Go on the adventure: cast the sorcery half from the hand.
  await clickHandCard(page, 'Synthetic Wanderer');
  const faces = page.getByRole('dialog', { name: /Choose face/ });
  await faces.getByRole('radio', { name: /Synthetic Detour/ }).click();
  await faces.getByRole('button', { name: /Confirm/ }).click();
  await passOnce(page);
  await expect
    .poll(async () => ((await currentView(page)) as SeatView | null)?.players[me]?.life, {
      timeout: 10000,
    })
    .toBe('24');

  // The card waits in exile, and the second hand offers its creature.
  const secondHand = page.getByRole('list', { name: 'Cards you can cast from other zones' });
  const wanderer = secondHand.getByRole('button', {
    name: /^Synthetic Wanderer.*, in Exile \(click to cast spell\)$/,
  });
  await expect(wanderer).toBeVisible({ timeout: 10000 });
  await expect(wanderer).toContainText('Exile');
  // Folded, the second hand still shows which zone each card is in.
  await page.mouse.move(400, 200);
  await takeScreenshot(page, 'outside-hand-folded.png');
  await openHand(page, 'second');
  await takeScreenshot(page, 'outside-hand-adventure.png');

  await openHand(page, 'second');
  await wanderer.click();
  await expect(page.locator('.stack-panel .stk', { hasText: 'Synthetic Wanderer' })).toBeVisible({
    timeout: 5000,
  });
  await passOnce(page);
  await expect(
    page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Wanderer' }),
  ).toBeVisible({ timeout: 10000 });
  await expect(page.locator('.outside-hand')).toHaveCount(0);
});
