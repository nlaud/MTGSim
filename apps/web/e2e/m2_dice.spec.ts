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
} from './table_helpers';

const COIN_DECK = 'M2 Coin Deck';
const DIE_DECK = 'M2 Die Deck';
const BOOST_DECK = 'M2 Booster Deck';

test.describe('M2 table UI: coin flips and dice', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(request, COIN_DECK, '40 Synthetic Coin Call');
    await seedDeck(request, DIE_DECK, '40 Synthetic Die Cast');
    await seedDeck(
      request,
      BOOST_DECK,
      ['14 Synthetic Forest', '13 Synthetic Die Cast', '13 Synthetic Roll Booster'].join('\n'),
    );
  });

  test('the caster calls a coin by clicking it and everyone sees the result', async ({ page }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [COIN_DECK, COIN_DECK], {
      needs: [CARD.coinCall],
    });
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);

    await clickHandCard(page, 'Synthetic Coin Call');
    await passOnce(page);

    const callDialog = page.getByRole('dialog', { name: 'Call the flip: Synthetic Coin Call' });
    await expect(callDialog).toBeVisible({ timeout: 10000 });
    await takeScreenshot(page, 'm2-call-coin.png');
    await callDialog.getByRole('button', { name: 'Call heads' }).click();

    const result = page.getByRole('status', { name: 'Coin flips and die rolls' });
    await expect(result).toContainText(/flips (heads|tails)/);
    await takeScreenshot(page, 'm2-coin-result.png');
    await expect(page.getByLabel('Game log')).toContainText(/flips a coin: (heads|tails)/);
  });

  test('a die roll shows its result on the table and in the log', async ({ page }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [DIE_DECK, DIE_DECK], {
      needs: [CARD.dieCast],
    });
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);

    await clickHandCard(page, 'Synthetic Die Cast');
    await passOnce(page);

    const result = page.getByRole('status', { name: 'Coin flips and die rolls' });
    await expect(result).toContainText(/rolls a d20: \d+/, { timeout: 10000 });
    await takeScreenshot(page, 'm2-die-result.png');
    await expect(page.getByLabel('Game log')).toContainText(/rolls a d20: \d+/);
  });

  test('a land is tapped for mana while the roll modifier choice is open', async ({ page }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [BOOST_DECK, BOOST_DECK], {
      needs: [CARD.dieCast, CARD.rollBooster, CARD.forest],
    });
    await moveCard(page, CARD.rollBooster, 'hand', 'battlefield', me);
    await moveCard(page, CARD.forest, 'hand', 'battlefield', me);
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);

    await clickHandCard(page, 'Synthetic Die Cast');
    await passOnce(page);

    const dialog = page.getByRole('dialog', { name: /Modify the roll/ });
    await expect(dialog).toBeVisible({ timeout: 10000 });
    const option = dialog.getByRole('button', { name: /add 3/i });
    await expect(dialog).toContainText('Click a land to tap it for mana');
    const forest = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Forest' });
    await forest.click();
    // The land is tapped and the choice is still open.
    await expect(forest).toHaveClass(/tapped/);
    await expect(dialog).toBeVisible();
    await expect(option).toBeEnabled({ timeout: 10000 });
    await takeScreenshot(page, 'm2-roll-modifier-tap-mana.png');
    await option.click();
    await expect(page.getByLabel('Game log')).toContainText(/rolls a d20: \d+/);
  });
});
