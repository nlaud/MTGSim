import { expect, test } from '@playwright/test';
import {
  CARD,
  clickHandCard,
  countCard,
  moveCard,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const MASK_DECK = 'M3 Mask Deck';
const LEVEL_DECK = 'M3 Level Deck';

test.describe('M3 table UI: face-down permanents and levelers', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(request, MASK_DECK, ['32 Synthetic Forest', '8 Synthetic Maskling'].join('\n'));
    await seedDeck(request, LEVEL_DECK, '40 Synthetic Trainee');
  });

  test('a card is cast face down by a choice, and a click on it turns it face up', async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [MASK_DECK, MASK_DECK], {
      needs: [CARD.maskling, CARD.forest],
    });
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    const forests = await countCard(page, 'hand', me, CARD.forest);
    expect(forests).toBeGreaterThanOrEqual(4);
    for (let i = 0; i < 4; i++) {
      await moveCard(page, CARD.forest, 'hand', 'battlefield', me);
    }

    await clickHandCard(page, 'Synthetic Maskling');
    const dialog = page.getByRole('dialog', { name: /Choose face/ });
    await expect(dialog).toBeVisible({ timeout: 10000 });
    await takeScreenshot(page, 'm3-cast-face-down-choice.png');
    await dialog.getByRole('radio', { name: /Face down/ }).click();
    await dialog
      .getByRole('button', { name: /confirm|choose|cast/i })
      .first()
      .click();
    await page
      .getByRole('button', { name: /auto.?pay|pay/i })
      .first()
      .click();
    await passOnce(page);

    const tile = page.locator('.viewer-seat-area .bf-tile.face-down');
    await expect(tile).toBeVisible({ timeout: 10000 });
    await expect(tile).toHaveClass(/can-activate/);
    await expect(tile.getByRole('button')).toHaveCount(0);
    await expect(tile.locator('.facedown-back')).toBeVisible();
    // The card back fills the tile like the art of any other permanent.
    const back = await tile.locator('.facedown-back').boundingBox();
    expect(back?.height ?? 0).toBeGreaterThan(50);
    await expect(tile.locator('.face img')).toHaveCount(0);
    await expect(tile.locator('.nm')).toHaveText('Face-down 2/2');
    // The controller still gets the real card in the zoom.
    await expect(tile).toHaveAttribute('data-zoom', /.+/);
    await tile.hover();
    await expect(page.locator('.zoom-notes')).toContainText('Turns face up for {1}');
    await takeScreenshot(page, 'm3-face-down-permanent.png');

    await tile.click();
    await expect(page.locator('.viewer-seat-area .bf-tile.face-down')).toHaveCount(0, {
      timeout: 10000,
    });
    await expect(
      page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Maskling' }),
    ).toBeVisible();
    await takeScreenshot(page, 'm3-turned-face-up.png');
  });

  test('a leveler shows its level on the tile after level up', async ({ page }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [LEVEL_DECK, LEVEL_DECK], {
      needs: [CARD.trainee],
    });
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    await clickHandCard(page, 'Synthetic Trainee');
    await passOnce(page);
    const tile = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Trainee' });
    await expect(tile).toBeVisible({ timeout: 10000 });
    await tile.click();
    await passOnce(page);
    await expect(tile.locator('.badge-level')).toContainText('Level 1', { timeout: 10000 });
    await takeScreenshot(page, 'm3-leveler-level-badge.png');
  });
});
