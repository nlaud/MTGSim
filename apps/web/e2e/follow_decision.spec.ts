import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { povSelect, seedDeck, syncCards } from './table_helpers';

const DECK = 'Follow Decision Deck';

/**
 * The full view of each decision reaches the table later than the seat views, as on a busy
 * machine. Each message keeps its order, only later than the table waits for it.
 */
async function delayFullView(page: Page, ms: number) {
  await page.routeWebSocket(/view=full/, (ws) => {
    const server = ws.connectToServer();
    server.onMessage((message) => {
      setTimeout(() => {
        ws.send(message);
      }, ms);
    });
    ws.onMessage((message) => {
      server.send(message);
    });
  });
}

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, ['20 Synthetic Plains', '20 Synthetic Bear'].join('\n'));
});

test('the view follows the seat that decides, also when the full view arrives late', async ({
  page,
}) => {
  test.setTimeout(120_000);
  await delayFullView(page, 400);
  await page.goto('/');
  await page.getByLabel('Seat 1').selectOption({ label: `${DECK} (40 cards)` });
  await page.getByLabel('Seat 2').selectOption({ label: `${DECK} (40 cards)` });
  await page.getByLabel('Seed (optional)').fill('42');
  await page.getByRole('button', { name: 'Start Game' }).click();
  await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
  for (const seat of ['0', '1']) {
    await povSelect(page).selectOption(seat);
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
    const keep = page.getByRole('button', { name: 'Keep', exact: true });
    await expect(keep).toBeVisible();
    await keep.click();
  }
  // Auto pass carries play to Seat 1's Main 1, where it can play a land, and the view goes
  // there even though Seat 2 was on view.
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 15000,
  });
  await expect(page.locator('.viewer-seat-area .who')).toContainText('Seat 1', { timeout: 5000 });
});
