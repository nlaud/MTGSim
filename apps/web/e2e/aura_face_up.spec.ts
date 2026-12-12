import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import {
  CARD,
  clickHandCard,
  countCard,
  makeTokens,
  moveCard,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const DECK = 'F2 Veil Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, ['24 Synthetic Forest', '16 Synthetic Veil'].join('\n'));
});

/** Casts the Aura face down for {3}, then turns it face up, which asks what it enchants. */
async function turnVeilFaceUp(page: Page): Promise<number> {
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [CARD.veil, [CARD.forest, 3]],
  });
  await makeTokens(page, 'Synthetic Squire', me, '1');
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);
  for (let i = 0; i < 3; i++) {
    await moveCard(page, CARD.forest, 'hand', 'battlefield', me);
  }

  await clickHandCard(page, 'Synthetic Veil');
  const dialog = page.getByRole('dialog', { name: /Choose face/ });
  await expect(dialog).toBeVisible({ timeout: 10000 });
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

  const faceDown = page.locator('.viewer-seat-area .bf-tile.face-down');
  await expect(faceDown).toBeVisible({ timeout: 10000 });
  await faceDown.click();
  await expect(page.locator('.pass-status')).toHaveText('Choose what the Aura enchants', {
    timeout: 10000,
  });
  await expect(page.locator('.viewer-seat-area .bf-tile.target-legal')).toHaveCount(1);
  return me;
}

const squireTile = (page: Page) =>
  page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Squire' });

test('an Aura turned face up may be left unattached', async ({ page }) => {
  test.setTimeout(120_000);
  const me = await turnVeilFaceUp(page);
  const decline = page.getByRole('button', { name: "Don't attach" });
  await expect(decline).toBeVisible();
  await takeScreenshot(page, 'aura-face-up-may-attach.png');
  await decline.click();
  await expect(page.locator('.pass-status')).not.toHaveText('Choose what the Aura enchants');
  await passOnce(page);
  await expect.poll(() => countCard(page, 'graveyard', me, CARD.veil)).toBe(1);
  await expect(squireTile(page).locator('.pt')).toHaveText('2/2');
});

test('an Aura turned face up is attached by a click on a creature', async ({ page }) => {
  test.setTimeout(120_000);
  await turnVeilFaceUp(page);
  await squireTile(page).click();
  await expect(page.locator('.pass-status')).not.toHaveText('Choose what the Aura enchants');
  await expect(squireTile(page).locator('.pt')).toHaveText('4/4', { timeout: 10000 });
  await takeScreenshot(page, 'aura-face-up-attached.png');
});
