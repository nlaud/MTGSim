import { expect, test } from '@playwright/test';
import {
  CARD,
  clickHandCard,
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

const DECK = 'Attack Target Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    [
      '10 Synthetic Squire',
      '10 Synthetic Ambusher',
      '10 Synthetic Sage',
      '10 Synthetic Forest',
    ].join('\n'),
  );
});

test('a creature that enters attacking asks the table what it attacks', async ({ page }) => {
  test.setTimeout(150_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [CARD.squire, CARD.ambusher, CARD.sage],
  });
  await moveCard(page, CARD.squire, 'hand', 'battlefield', me);
  await moveCard(page, CARD.sage, 'hand', 'battlefield', 1 - me);
  await takeSeat(page, me);

  // Attack the player with the Squire, then cast the Ambusher with the attackers declared.
  await passUntil(page, (view) => view.step === 'declareAttackers');
  await page
    .locator('.viewer-seat-area .bf-tile.legal-attacker', { hasText: 'Synthetic Squire' })
    .click();
  // The creature waits for its target: the opponent lights up, and a click aims it.
  await page.locator('.who.attack-target').first().click();
  await page.getByRole('button', { name: /^Attack/ }).click();
  await clickHandCard(page, 'Synthetic Ambusher');
  // Both seats let it resolve.
  await passOnce(page);
  await switchPov(page, String(1 - me));
  await passOnce(page);
  await switchPov(page, String(me));

  const status = page.locator('.pass-status');
  await expect(status).toHaveText('Choose a player or permanent for the creature to attack', {
    timeout: 15000,
  });
  await expect(page.locator('.bf-tile.attack-target', { hasText: 'Synthetic Sage' })).toBeVisible();
  await takeScreenshot(page, 'attack-target.png');

  // Clicking the planeswalker makes the new Goblin attack it.
  await page.locator('.bf-tile.attack-target', { hasText: 'Synthetic Sage' }).click();
  await expect(status).not.toHaveText('Choose a player or permanent for the creature to attack');
  await expect(page.locator('.bf-tile[aria-label*="Goblin"]')).toBeVisible();
  await takeScreenshot(page, 'attack-target-chosen.png');
});
