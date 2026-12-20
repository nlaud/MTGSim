import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { seedDeck, syncCards } from '../e2e/table_helpers';
import { fillStartForm } from '../e2e/start_form';
import { clip } from './evidence';

const FEATURE = 'mulligan';
const DECKS = ['Verify Mulligan A', 'Verify Mulligan B'];

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  for (const name of DECKS) await seedDeck(request, name, '20 Synthetic Plains\n20 Synthetic Bear');
});

async function startGame(page: Page) {
  await page.goto('/');
  await fillStartForm(page, DECKS, { seed: 42 });
  await page.getByLabel('Seed').blur();
  await page.getByRole('button', { name: 'Start Game' }).click();
  await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
  await expect(page.getByRole('button', { name: 'Keep', exact: true })).toBeVisible();
}

type Answer = 'keep' | 'mulligan';

const decisionIndex = (page: Page) =>
  page.evaluate(
    () => (window.__currentView as { decisionIndex: number } | undefined)?.decisionIndex ?? -1,
  );

async function answered(page: Page, before: number) {
  await expect.poll(() => decisionIndex(page), { timeout: 10000 }).toBeGreaterThan(before);
  await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
}

async function decide(page: Page, answer: Answer) {
  const before = await decisionIndex(page);
  const name = answer === 'keep' ? 'Keep' : 'Mulligan';
  await page.getByRole('button', { name, exact: true }).click();
  await answered(page, before);
}

async function bottom(page: Page) {
  const info = await page.locator('.bottom-controls .pick-info').innerText();
  const count = Number(/Put (\d+) card/.exec(info)?.[1] ?? '1');
  const before = await decisionIndex(page);
  for (let i = 0; i < count; i++) await page.locator('.hand .hand-card').nth(i).click();
  await page.getByRole('button', { name: 'Confirm' }).click();
  await answered(page, before);
}

async function finish(page: Page) {
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 15000,
  });
}

test('both seats take a mulligan', async ({ page }) => {
  test.setTimeout(120_000);
  await startGame(page);
  const table = page.locator('.table-screen');
  await page.mouse.move(5, 5);

  await clip(
    page,
    FEATURE,
    'both-mulligan',
    'Both seats take a mulligan, then keep and put a card on the bottom: the view follows the seat that decides.',
    async () => {
      await decide(page, 'mulligan');
      await decide(page, 'mulligan');
      await decide(page, 'keep');
      await decide(page, 'keep');
      await bottom(page);
      await bottom(page);
      await finish(page);
    },
    1200,
    table,
  );
});

test('one seat takes two mulligans', async ({ page }) => {
  test.setTimeout(120_000);
  await startGame(page);
  const table = page.locator('.table-screen');
  await page.mouse.move(5, 5);

  await clip(
    page,
    FEATURE,
    'two-mulligans',
    'The first seat takes two mulligans and the second keeps its first hand.',
    async () => {
      await decide(page, 'mulligan');
      await decide(page, 'keep');
      await decide(page, 'mulligan');
      await decide(page, 'keep');
      await bottom(page);
      await finish(page);
    },
    1200,
    table,
  );
});
