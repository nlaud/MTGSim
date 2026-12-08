import { expect, test } from '@playwright/test';
import { seedDeck, startSandboxGame, syncCards, takeScreenshot, takeSeat } from './table_helpers';

const DECK = 'F1 Refusal Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, '40 Synthetic Forest');
});

test('an action the server refuses says why and leaves the game on the table', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK]);
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  // No card has this id, so the server refuses to play it.
  await page.evaluate(() => {
    window.__sendDecision?.({ action: 'playLand', groupId: 999999 });
  });
  const notice = page.locator('.refusal-notice');
  await expect(notice).toBeVisible({ timeout: 10000 });
  await expect(page.locator('.table-screen')).toBeVisible();
  await takeScreenshot(page, 'refusal-notice.png');

  await notice.getByRole('button', { name: 'Dismiss' }).click();
  await expect(notice).toHaveCount(0);
});
