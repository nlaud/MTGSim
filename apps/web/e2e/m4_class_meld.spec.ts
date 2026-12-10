import { expect, test } from '@playwright/test';
import {
  CARD,
  clickHandCard,
  countCard,
  life,
  moveCard,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const CLASS_DECK = 'M4 Class Deck';
const EPIC_DECK = 'M4 Epic Deck';
const MELD_DECK = 'M4 Meld Deck';

test.describe('M4 table UI: Classes, read ahead and meld', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(request, CLASS_DECK, ['32 Synthetic Forest', '8 Synthetic Pennant'].join('\n'));
    await seedDeck(request, EPIC_DECK, '40 Synthetic Epic');
    await seedDeck(request, MELD_DECK, ['20 Synthetic Hound', '20 Synthetic Hunter'].join('\n'));
  });

  test('a click on a Class levels it up', async ({ page }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [CLASS_DECK, CLASS_DECK], {
      needs: [CARD.pennant, CARD.forest],
    });
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    expect(await countCard(page, 'hand', me, CARD.forest)).toBeGreaterThanOrEqual(3);
    for (let i = 0; i < 3; i++) {
      await moveCard(page, CARD.forest, 'hand', 'battlefield', me);
    }
    await clickHandCard(page, 'Synthetic Pennant');
    await passOnce(page);
    const tile = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Pennant' });
    await expect(tile).toBeVisible({ timeout: 10000 });
    await expect(tile.locator('.badge-class')).toContainText('Level 1/3');

    await tile.click();
    await takeScreenshot(page, 'm4-class-level-up-cost.png');
    await page
      .getByRole('button', { name: /auto.?pay|pay/i })
      .first()
      .click();
    await passOnce(page);
    await expect(tile.locator('.badge-class')).toContainText('Level 2/3', { timeout: 10000 });
    // The level 2 trigger resolves before the Class can go up again, as a sorcery.
    await passOnce(page);
    await expect(page.locator('.stack-empty')).toBeVisible();
    await takeScreenshot(page, 'm4-class-level-2.png');

    // The two Forests still untapped pay for level 3.
    await tile.click();
    await page
      .getByRole('button', { name: /auto.?pay|pay/i })
      .first()
      .click();
    await passOnce(page);
    await expect(tile.locator('.badge-class')).toContainText('Level 3/3', { timeout: 10000 });
    await takeScreenshot(page, 'm4-class-level-3.png');
  });

  test('a Saga with read ahead asks which chapter it starts on', async ({ page }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [EPIC_DECK, EPIC_DECK], { needs: [CARD.epic] });
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    const lifeBefore = Number(await life(page, me));
    await clickHandCard(page, 'Synthetic Epic');
    await passOnce(page);
    const dialog = page.getByRole('dialog', { name: /Choose chapter/ });
    await expect(dialog).toBeVisible({ timeout: 10000 });
    await takeScreenshot(page, 'm4-read-ahead-chapter-choice.png');
    await dialog.getByRole('radio', { name: 'II', exact: true }).click();
    await dialog.getByRole('button', { name: /confirm/i }).click();
    const tile = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Epic' });
    await expect(tile.locator('.badge-lore')).toContainText('Lore 2/3', { timeout: 10000 });
    // Only chapter II triggers: chapter I is skipped (rule 702.155a).
    await passOnce(page);
    await expect
      .poll(async () => Number(await life(page, me)), { timeout: 10000 })
      .toBe(lifeBefore + 10);
    await takeScreenshot(page, 'm4-read-ahead-chapter-2.png');
  });

  test('a melded permanent shows as the combined card on the table', async ({ page }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [MELD_DECK, MELD_DECK], {
      needs: [CARD.hound, CARD.hunter],
    });
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    await clickHandCard(page, 'Synthetic Hound');
    await passOnce(page);
    await clickHandCard(page, 'Synthetic Hunter');
    await passOnce(page);
    const hound = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Hound' });
    await expect(hound).toBeVisible({ timeout: 10000 });
    await expect(
      page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Hunter' }),
    ).toBeVisible();
    await takeScreenshot(page, 'm4-meld-before.png');
    await hound.click();
    await passOnce(page);
    const melded = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Chimera' });
    await expect(melded).toBeVisible({ timeout: 10000 });
    await expect(melded).toContainText('6/6');
    await expect(
      page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Hound' }),
    ).toHaveCount(0);
    await expect(
      page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Hunter' }),
    ).toHaveCount(0);
    await takeScreenshot(page, 'm4-meld-after.png');
  });
});
