import { expect, test } from '@playwright/test';
import {
  CARD,
  clickHandCard,
  makeTokens,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const DECK = 'R3 Text Change Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, ['20 Synthetic Dye', '20 Synthetic Forest'].join('\n'));
});

test('a text-changing spell asks for the word to replace and then the new word', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [CARD.dye],
  });
  await makeTokens(page, 'Synthetic Brute', me, '1', '2', '2');
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Dye');
  // The permanent to change is clicked on the table.
  const brute = page.locator('.viewer-seat-area .bf-tile.target-legal', {
    hasText: 'Synthetic Brute',
  });
  await expect(brute).toBeVisible({ timeout: 10000 });
  await brute.click();
  await passOnce(page);

  const dialog = page.locator('.named-choice-dialog');
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await expect(dialog).toContainText('Synthetic Dye');
  await expect(dialog.getByRole('button', { name: 'Red' })).toBeVisible();
  await expect(dialog.getByRole('button', { name: 'Green' })).toBeVisible();
  await takeScreenshot(page, 'text-change-old-word.png');
  await dialog.getByRole('button', { name: 'Red' }).click();

  // The second answer is the word that takes its place, and it cannot be the first one.
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await expect(dialog.getByRole('button', { name: 'Red' })).toHaveCount(0);
  await takeScreenshot(page, 'text-change-new-word.png');
  await dialog.getByRole('button', { name: 'Blue' }).click();
  await expect(dialog).toBeHidden();
});
