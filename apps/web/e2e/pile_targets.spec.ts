import { expect, test } from '@playwright/test';
import type { SeatView } from '../src/generated/SeatView';
import {
  CARD,
  clickHandCard,
  currentView,
  enableFullControl,
  findGroup,
  moveCard,
  passOnce,
  seedDeck,
  sendDecision,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const DECK = 'Pile Targets Deck';

/** The Forests of a seat, as tapped and untapped counts. */
async function forests(page: Parameters<typeof currentView>[0]) {
  const view = (await currentView(page)) as SeatView;
  const mine = view.battlefield.filter(
    (g) =>
      g.state.kind?.kind === 'card' &&
      g.state.kind.value.endsWith(CARD.forest.toString().padStart(12, '0')),
  );
  const count = (tapped: boolean) =>
    mine.filter((g) => g.state.tapped === tapped).reduce((sum, g) => sum + Number(g.qty), 0);
  return { tapped: count(true), untapped: count(false) };
}

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, ['20 Synthetic Forest', '20 Synthetic Groundskeeper'].join('\n'));
});

test('two targets of one kind can be two lands of one pile', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [CARD.groundskeeper, [CARD.forest, 3]],
  });
  for (let i = 0; i < 3; i++) await moveCard(page, CARD.forest, 'hand', 'battlefield', me);
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);
  await enableFullControl(page, me);

  // Tap the three Forests for mana, so they are one pile of tapped lands.
  const pile = await findGroup(page, 'battlefield', me, CARD.forest);
  await sendDecision(page, {
    action: 'activateAbility',
    groupId: pile,
    abilityIndex: 0,
    qty: '3',
    colorChoices: null,
  });
  await expect.poll(() => forests(page)).toEqual({ tapped: 3, untapped: 0 });

  // Cast the planeswalker and let it resolve.
  await clickHandCard(page, 'Synthetic Groundskeeper');
  await passOnce(page);
  const walker = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Groundskeeper' });
  await expect(walker).toBeVisible({ timeout: 10000 });

  // +1: Untap two target lands. Both targets come from the one pile of Forests.
  await walker.click();
  await page.locator('.ability-menu .ability-item', { hasText: '[+1]' }).click();
  await expect(page.locator('.pass-status')).toHaveText(/Choose target/);
  const forestTile = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Forest' });
  await forestTile.first().click();
  // The pile still holds a land that no target has taken, so it stays a legal choice.
  await expect(page.locator('.pass-status')).toHaveText(/Choose target/);
  await takeScreenshot(page, 'pile-targets-second-pick.png');
  await forestTile.first().click();
  await expect(
    page.locator('.stack-panel .stk', { hasText: 'Synthetic Groundskeeper' }),
  ).toBeVisible({
    timeout: 5000,
  });
  await passOnce(page);
  await expect.poll(() => forests(page), { timeout: 10000 }).toEqual({ tapped: 1, untapped: 2 });
  await takeScreenshot(page, 'pile-targets-untapped.png');
});
