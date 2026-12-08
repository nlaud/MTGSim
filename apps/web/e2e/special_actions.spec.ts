import { expect, test } from '@playwright/test';
import { openHand } from './hand';
import {
  CARD,
  clickHandCard,
  moveCard,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
  tile,
} from './table_helpers';

const DECK = 'Special Actions Deck';
// The opponent has nothing to do at instant speed, so they pass by themselves.
const OPPONENT_DECK = 'Special Actions Opponent Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    [
      '8 Synthetic Vulture',
      '8 Synthetic Barrier',
      '8 Synthetic Clinger',
      '8 Synthetic Page // Synthetic Boon',
      '8 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(request, OPPONENT_DECK, '20 Synthetic Barrier\n20 Synthetic Forest');
});

test('a card in hand with a discard action asks whether to cast or discard it', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, OPPONENT_DECK], { needs: [CARD.vulture] });
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Vulture');
  const dialog = page.getByRole('dialog', { name: 'Synthetic Vulture' });
  await expect(dialog.getByRole('button', { name: 'Cast it' })).toBeVisible();
  // The enlarged card of the hover does not stay open behind the dialog.
  await expect(page.locator('.zoom.show')).toHaveCount(0);
  await takeScreenshot(page, 'special-discard.png');
  await dialog.getByRole('button', { name: 'Discard it' }).click();
  await expect(dialog).toBeHidden();
  await expect(page.locator('.viewer-seat-area .graveyard-zone')).toContainText('Graveyard 1');
});

test('a click on the permanent of another player pays to ignore its ability', async ({ page }) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [DECK, OPPONENT_DECK], {
    needs: [CARD.vulture, CARD.forest],
    otherNeeds: [CARD.barrier],
  });
  await moveCard(page, CARD.barrier, 'hand', 'battlefield', opp);
  await moveCard(page, CARD.forest, 'hand', 'battlefield', me);
  await takeSeat(page, me);

  const barrier = tile(page, 'other', 'Synthetic Barrier');
  await barrier.click();
  const entry = page.locator('.ability-menu .ability-item', { hasText: 'ignore' });
  await expect(entry).toContainText('{1}');
  await takeScreenshot(page, 'special-ignore-static.png');
  await entry.click();
  await expect(page.locator('.ability-menu')).toBeHidden();

  // The seat that paid may put creatures onto the battlefield this turn.
  await clickHandCard(page, 'Synthetic Vulture');
  await page.getByRole('button', { name: 'Cast it' }).click();
  await passOnce(page);
  await expect(tile(page, 'viewer', 'Synthetic Vulture')).toBeVisible({ timeout: 10000 });
});

test('a creature that became an Aura goes back for the cost in its menu', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, OPPONENT_DECK], {
    needs: [CARD.clinger, CARD.vulture, CARD.forest],
  });
  await moveCard(page, CARD.clinger, 'hand', 'battlefield', me);
  await moveCard(page, CARD.vulture, 'hand', 'battlefield', me);
  await moveCard(page, CARD.forest, 'hand', 'battlefield', me);
  await takeSeat(page, me);

  await tile(page, 'viewer', 'Synthetic Clinger').click();
  await page.locator('.ability-menu .ability-item', { hasText: '{T}' }).click();
  const vulture = tile(page, 'viewer', 'Synthetic Vulture');
  await vulture.click();
  await passOnce(page);
  await expect(vulture).toContainText('3/3', { timeout: 10000 });

  const attached = page.getByRole('button', { name: /Synthetic Clinger, attached to/ });
  await expect(attached).toHaveClass(/can-activate/);
  await takeScreenshot(page, 'special-attached-glow.png');
  await attached.click();
  const entry = page.locator('.ability-menu .ability-item', { hasText: 'End the effect' });
  await expect(entry).toContainText('{1}');
  await takeScreenshot(page, 'special-end-effect.png');
  await entry.click();
  await expect(vulture).toContainText('1/1');
});

test('a prepared creature shows its badge until the copy of its spell is cast', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, OPPONENT_DECK], { needs: [CARD.page] });
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Page');
  await passOnce(page);
  const creature = tile(page, 'viewer', 'Synthetic Page');
  await expect(creature).toContainText('Prepared', { timeout: 10000 });
  const copy = page.locator('.hand-card[data-zone="exile"]');
  await expect(copy).toBeVisible();
  await takeScreenshot(page, 'prepared-creature.png');
  await openHand(page, 'second');
  await copy.click();
  await passOnce(page);
  await expect(creature).not.toContainText('Prepared', { timeout: 10000 });
});
