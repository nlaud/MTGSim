import { expect, test } from '@playwright/test';
import {
  CARD,
  clickHandCard,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const DECK = 'Twinflame Deck';

test.describe('Ordering simultaneous triggers', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(request, DECK, '20 Synthetic Twinflame\n20 Synthetic Rampart');
  });

  test('each entry shows the text of its own ability next to the source', async ({ page }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [DECK, DECK], { needs: [CARD.twinflame] });
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);

    await clickHandCard(page, 'Synthetic Twinflame');
    await passOnce(page);

    const dialog = page.locator('.trigger-order-dialog');
    await expect(dialog).toBeVisible({ timeout: 5000 });
    const items = dialog.locator('.trigger-order-item');
    await expect(items).toHaveCount(2);
    await expect(items.nth(0).locator('.trigger-order-name')).toHaveText('Synthetic Twinflame');
    await expect(items.nth(1).locator('.trigger-order-name')).toHaveText('Synthetic Twinflame');
    await expect(items.nth(0).locator('.trigger-order-text')).toHaveText(
      'When Synthetic Twinflame enters, you gain 2 life.',
    );
    await expect(items.nth(1).locator('.trigger-order-text')).toHaveText(
      'When Synthetic Twinflame enters, draw a card and you gain 3 life.',
    );

    // Long texts wrap inside the dialog.
    const box = await dialog.boundingBox();
    expect(box).not.toBeNull();
    for (let i = 0; i < 2; i++) {
      const itemBox = await items.nth(i).boundingBox();
      expect(itemBox).not.toBeNull();
      expect((itemBox?.x ?? 0) + (itemBox?.width ?? 0)).toBeLessThanOrEqual(
        (box?.x ?? 0) + (box?.width ?? 0),
      );
    }
    const overflow = await dialog.evaluate((el) => el.scrollWidth > el.clientWidth);
    expect(overflow).toBe(false);

    await takeScreenshot(page, 'trigger-order-text-dialog.png');
    await page.keyboard.press('Space');
    await expect(dialog).toBeHidden({ timeout: 5000 });
  });
});
