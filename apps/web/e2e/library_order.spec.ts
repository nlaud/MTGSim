import { expect, test } from './fixtures';
import {
  CARD,
  clickHandCard,
  moveCard,
  passOnce,
  seedDeck,
  sendDecision,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const DECK = 'UI6 Library Order Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    [
      '10 Synthetic Squire',
      '5 Synthetic Spiritcaller',
      '10 Synthetic Reshelf',
      '10 Synthetic Crystal',
      '5 Synthetic Forest',
    ].join('\n'),
  );
});

test('two cards put on the library together are arranged with drag and keyboard', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [CARD.squire, CARD.spiritcaller, CARD.reshelf],
  });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await moveCard(page, CARD.squire, 'hand', 'graveyard', me);
  await moveCard(page, CARD.spiritcaller, 'hand', 'graveyard', me);
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Reshelf');
  const targets = page.locator('.card-target-dialog');
  for (const name of ['Synthetic Squire', 'Synthetic Spiritcaller']) {
    await expect(targets).toBeVisible({ timeout: 10000 });
    await targets.getByRole('radio', { name: new RegExp(name) }).click();
    await targets.getByRole('button', { name: /^Choose/ }).click();
  }
  const dialog = page.getByRole('dialog', { name: 'Arrange the cards' });
  await passOnce(page);
  await sendDecision(page, { action: 'passPriority' }, true);
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await expect(page.locator('.pass-status')).toContainText(
    'arranges the cards put into the library',
  );
  await takeScreenshot(page, 'library-order.png');

  const cards = dialog.locator('.library-card-slot');
  const second = (await cards.nth(1).getAttribute('aria-label'))?.split(',')[0] ?? '';
  await cards.nth(1).focus();
  await page.keyboard.press('Alt+ArrowLeft');
  await expect(cards.nth(0)).toHaveAttribute('aria-label', `${second}, Top 1`);
  await dialog.getByRole('button', { name: 'Confirm' }).click();
  await expect(dialog).toBeHidden();
});

test('a library with its top card revealed shows that card face up on the table', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], { needs: [CARD.crystal] });
  await takeSeat(page, me);
  await expect(page.locator('.revealed-top')).toHaveCount(0);

  await moveCard(page, CARD.crystal, 'hand', 'battlefield', me);
  const revealed = page.locator('.viewer-seat-area .revealed-top');
  await expect(revealed).toBeVisible({ timeout: 10000 });
  await expect(revealed).toHaveAttribute('aria-label', /revealed: Synthetic/);
  await takeScreenshot(page, 'library-top-revealed.png');
});
