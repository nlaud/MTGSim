import { expect, test } from '@playwright/test';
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

const DECK = 'UI4 Ability Text Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    ['10 Synthetic Spiritcaller', '10 Synthetic Rampart', '20 Synthetic Forest'].join('\n'),
  );
});

test('a "you may" ability shows its rules text when it asks', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [CARD.spiritcaller, CARD.rampart],
  });
  await moveCard(page, CARD.spiritcaller, 'hand', 'battlefield', me);
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  // Casting an Aura triggers the "you may" ability, which asks when it resolves.
  await clickHandCard(page, 'Synthetic Rampart');
  await tile(page, 'viewer', 'Synthetic Spiritcaller').click();
  await passOnce(page);

  const dialog = page.getByRole('dialog', { name: 'Optional: Synthetic Spiritcaller' });
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await expect(dialog.getByLabel('Rules text')).toHaveText(
    'Synthetic SpiritcallerWhenever you cast an Aura spell, you may gain 2 life.',
  );
  await takeScreenshot(page, 'ability-text-optional.png');
  await dialog.getByRole('button', { name: 'Yes' }).click();
  await expect(dialog).toBeHidden();
});
