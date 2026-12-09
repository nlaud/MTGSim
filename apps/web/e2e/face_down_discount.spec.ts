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

const DECK = 'Face Down Discount Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    ['10 Synthetic Rager', '10 Synthetic Maskling', '20 Synthetic Forest'].join('\n'),
  );
});

test('an attack discount lowers the cost of a spell cast face down, and the choice says so', async ({
  page,
}) => {
  test.setTimeout(180_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [CARD.rager, CARD.maskling, [CARD.forest, 2]],
  });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);
  await moveCard(page, CARD.forest, 'hand', 'battlefield', me, '2');
  await clickHandCard(page, 'Synthetic Rager');
  await passOnce(page);
  const rager = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Rager' });
  await expect(rager).toBeVisible({ timeout: 10000 });
  const noAttackers = page.getByRole('button', { name: 'No attackers' });
  await expect(async () => {
    if (!(await noAttackers.isVisible())) await passOnce(page);
    await expect(noAttackers).toBeVisible({ timeout: 1000 });
  }).toPass({ timeout: 20000 });
  await rager.click();
  await page.getByRole('button', { name: 'Attack (1)' }).click();
  await expect(page.locator('.stack-panel')).toContainText('Synthetic Rager', { timeout: 10000 });
  for (let i = 0; i < 12; i++) {
    const phase = await page.locator('.second-bar .phase > .on').first().innerText();
    if (phase.includes('Main 2')) break;
    await passOnce(page);
    await page.waitForTimeout(600);
  }
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 2');
  await clickHandCard(page, 'Synthetic Maskling');
  const dialog = page.getByRole('dialog', { name: /Choose face/ });
  await expect(dialog).toBeVisible({ timeout: 10000 });
  // The face-down cast costs {3} less the {1} of the discount.
  const faceDown = dialog.getByRole('radio', { name: /Face down/ });
  await expect(faceDown.locator('.face-option-printed')).toHaveText('{3}');
  await expect(faceDown.locator('.face-option-cost')).toHaveText('{3}{2}');
  await takeScreenshot(page, 'face-down-discount-choice.png');
  await faceDown.click();
  await dialog
    .getByRole('button', { name: /confirm|choose|cast/i })
    .first()
    .click();
  await expect(page.getByLabel('Cost left to pay')).toHaveText('{2}');
  await page.getByRole('button', { name: /auto.?pay/i }).click();
  await passOnce(page);
  await expect(page.locator('.viewer-seat-area .bf-tile.face-down')).toBeVisible({
    timeout: 10000,
  });
});
