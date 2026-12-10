import { expect, test } from '@playwright/test';
import type { SeatView } from '../src/generated/SeatView';
import {
  CARD,
  currentView,
  moveCard,
  passOnce,
  passUntil,
  seedDeck,
  startSandboxGame,
  switchPov,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const DECK = 'F2 Abstinence Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, ['10 Synthetic Abstinence', '30 Synthetic Cub'].join('\n'));
});

test('a player may skip the draw step and take the action instead', async ({ page }) => {
  test.setTimeout(180_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], { needs: [CARD.abstinence] });
  await moveCard(page, CARD.abstinence, 'hand', 'battlefield', me);
  await takeSeat(page, me);

  // The question comes before the draw step of the next turn of this seat.
  const dialog = page.getByRole('dialog', { name: 'Optional: Synthetic Abstinence' });
  await passUntil(page, (view) => view.turnNumber >= 3 && view.step === 'upkeep');
  // The helper can leave the table on the other seat's view, so it goes back first.
  await switchPov(page, me.toString());
  await passOnce(page);
  await expect(dialog).toBeVisible({ timeout: 15000 });
  await expect(dialog).toContainText('You may skip this step before it begins.');
  await expect(dialog.getByLabel('Rules text')).toContainText('skip that draw step instead');
  await takeScreenshot(page, 'step-skip-offer.png');

  const before = (await currentView(page)) as SeatView;
  await dialog.getByRole('button', { name: 'Yes' }).click();
  await expect(dialog).toBeHidden();
  await expect
    .poll(async () => {
      const view = (await currentView(page)) as SeatView;
      return [view.step, view.players[me]?.life, view.players[me]?.handCount];
    })
    .toEqual(['preCombatMain', '23', before.players[me]?.handCount]);
});
