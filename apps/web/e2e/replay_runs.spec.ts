import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { expect, test } from './fixtures';
import { binary } from './servers';
import { playReplay } from './replay_setup';
import { seedDeck, syncCards } from './table_helpers';

const SCREENSHOT_DIR = path.resolve(process.cwd(), 'test-results');
const RUN_NAME = 'e2e-run';
const DECK_NAME = 'Run Replay Deck';
const SEAT_COUNTS = [2, 3, 4];
const REPEAT = 40;
const GAMES = SEAT_COUNTS.length * REPEAT;

const shot = async (page: import('@playwright/test').Page, name: string) => {
  await page.screenshot({ path: path.join(SCREENSHOT_DIR, name) });
};

test.describe('Runs and packs in the replay viewer', () => {
  let packPath: string;

  test.beforeAll(async ({ request, serverUrl, serverDir }) => {
    test.setTimeout(240_000);
    await syncCards(request);
    await seedDeck(request, DECK_NAME, ['20 Synthetic Plains', '20 Synthetic Bear'].join('\n'));
    const files = [];
    for (const seats of SEAT_COUNTS)
      files.push(await playReplay(serverUrl, serverDir, request, 'run-replay-deck', seats, 30));

    const runDir = path.join(serverDir, 'runs', RUN_NAME);
    fs.rmSync(runDir, { recursive: true, force: true });
    fs.mkdirSync(runDir, { recursive: true });
    const pack = binary('pack_replays');
    execFileSync(
      pack,
      [path.join(runDir, 'replays.mtgpack'), '--repeat', REPEAT.toString(), ...files],
      { stdio: 'inherit' },
    );
    packPath = path.join(serverDir, 'upload.mtgpack');
    execFileSync(pack, [packPath, '--repeat', '2', ...files], { stdio: 'inherit' });
  });

  test('the Replays screen lists the runs of the server', async ({ page }) => {
    await page.goto('/replays');
    const row = page.locator(`tr[data-run="${RUN_NAME}"]`);
    await expect(row).toBeVisible();
    await expect(row.getByText('Unfinished')).toBeVisible();
    await expect(row).toContainText(GAMES.toString());
    await expect(page.getByRole('heading', { name: 'Open a replay file' })).toBeVisible();
    await shot(page, 'runs-01-run-list.png');

    await row.getByRole('link', { name: RUN_NAME }).click();
    await expect(page).toHaveURL(/\/replays\?run=e2e-run$/);
    await expect(page.getByRole('region', { name: 'Games' })).toBeVisible();
  });

  test('the game list pages and filters on the server', async ({ page }) => {
    await page.goto(`/replays?run=${RUN_NAME}`);
    const rows = page.locator('tr[data-game]');
    await expect(rows).toHaveCount(50);
    await expect(page.locator('.pager-count')).toContainText(`1 - 50 of ${GAMES.toString()}`);
    await expect(rows.first()).toContainText('#0');
    await shot(page, 'runs-02-game-list.png');

    await page.getByRole('button', { name: 'Next' }).click();
    await expect(page.locator('.pager-count')).toContainText(`51 - 100 of ${GAMES.toString()}`);
    await expect(rows.first()).toContainText('#50');
    await page.getByRole('button', { name: 'Previous' }).click();
    await expect(rows.first()).toContainText('#0');

    await page.getByLabel('Winner', { exact: true }).selectOption('0');
    await expect(page.locator('.pager-count')).not.toContainText(`of ${GAMES.toString()}`);
    const total = async () => {
      const text = (await page.locator('.pager-count').textContent()) ?? '';
      return Number(/of ([\d,]+)/.exec(text)?.[1]?.replace(',', '') ?? '0');
    };
    const winner0 = await total();
    expect(winner0).toBeGreaterThan(0);
    for (const row of await rows.all()) {
      await expect(row.locator('td[data-seat="0"] .place')).toHaveText('1st');
    }

    await page.getByLabel('Capped').selectOption('true');
    await expect(async () => {
      expect(await total()).toBeLessThan(winner0);
    }).toPass();
    await expect(rows.first().locator('.note')).toContainText('Turn cap');
    await page.getByLabel('Turns at least').fill('5');
    await page.getByLabel('Turns at most').fill('12');
    await shot(page, 'runs-03-filtered.png');
    await expect(async () => {
      expect(await total()).toBeLessThan(winner0);
      for (const row of await rows.all()) {
        const turns = Number(await row.locator('td.num').nth(1).textContent());
        expect(turns).toBeGreaterThanOrEqual(5);
        expect(turns).toBeLessThanOrEqual(12);
      }
    }).toPass();

    await page.getByRole('button', { name: 'Clear filters' }).click();
    await expect(page.locator('.pager-count')).toContainText(`of ${GAMES.toString()}`);

    await page.getByLabel('Turns at least').fill('500');
    await expect(page.locator('.browser-empty')).toContainText('No games match');
    await shot(page, 'runs-04-no-match.png');
  });

  test('a deep link opens a 3 seat game and steps through it from each seat', async ({ page }) => {
    await page.goto(`/replays?run=${RUN_NAME}&game=1`);
    await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 15000 });
    await expect(page.locator('.table-screen[data-seats="3"]')).toBeVisible();
    await expect(page.locator('.replay-perspective-select option')).toHaveCount(4);
    await expect(page.locator('.replay-step-info')).toContainText('Step 0 /');

    await page.getByRole('button', { name: 'Next decision' }).click();
    await page.getByRole('button', { name: 'Next decision' }).click();
    await page.getByRole('button', { name: 'Next decision' }).click();
    await expect(page.locator('.replay-step-info')).toContainText('Step 3 /');
    await expect(page.locator('.replay-decision-pill')).toContainText(/Seat \d: /);
    for (const seat of ['0', '1', '2']) {
      await page.locator('.replay-perspective-select').selectOption(seat);
      await expect(page.locator('.revealed-hand-card')).toHaveCount(0);
    }
    await page.locator('.replay-perspective-select').selectOption('full');
    await shot(page, 'runs-05-deep-link-3-seats.png');

    const scrubber = page.locator('.replay-scrubber');
    const last = Number((await scrubber.getAttribute('max')) ?? '0');
    await scrubber.fill((last - 5).toString());
    await expect(page.locator('.replay-step-info')).toContainText(
      `Step ${(last - 5).toString()} /`,
    );
    await page.getByRole('button', { name: 'Take over here' }).click();
    await expect(page).toHaveURL(/\/\?game=/);
    await expect(page.locator('.table-screen[data-seats="3"]')).toBeVisible({ timeout: 10000 });
  });

  test('the controls bar stays on one line at 1024 wide', async ({ page }) => {
    await page.setViewportSize({ width: 1024, height: 768 });
    await page.goto(`/replays?run=${RUN_NAME}&game=2`);
    const bar = page.locator('.replay-controls-bar');
    await expect(bar).toBeVisible({ timeout: 15000 });
    const box = await bar.boundingBox();
    expect(box?.height).toBeLessThanOrEqual(52);
    expect(await bar.evaluate((el) => el.scrollWidth > el.clientWidth)).toBeFalsy();
    await shot(page, 'runs-06-controls-1024.png');
  });

  test('the list opens a game with the row and the browser back button returns', async ({
    page,
  }) => {
    await page.goto(`/replays?run=${RUN_NAME}`);
    await page.locator('tr[data-game="2"]').click();
    await expect(page).toHaveURL(/game=2/);
    await expect(page.locator('.table-screen[data-seats="4"]')).toBeVisible({ timeout: 15000 });
    await page.goBack();
    await expect(page.locator('tr[data-game]').first()).toBeVisible();
  });

  test('a bad run or game in the address shows an error and a way back', async ({ page }) => {
    await page.goto('/replays?run=missing&game=0');
    await expect(page.locator('.replay-error')).toContainText('404');
    await page.goto(`/replays?run=${RUN_NAME}&game=99999`);
    await expect(page.locator('.replay-error')).toContainText('404');
    await shot(page, 'runs-07-missing-game.png');
    await page.getByRole('link', { name: /Back to the games/ }).click();
    await expect(page.locator('tr[data-game]').first()).toBeVisible();

    await page.goto('/replays?run=..%2Fx&game=0');
    await expect(page.locator('.replay-error')).toBeVisible();
  });

  test('a .mtgpack upload lists its games and steps a 3 seat game', async ({ page }) => {
    await page.goto('/replays');
    await page.locator('input[type="file"]').setInputFiles(packPath);
    await expect(page.getByRole('region', { name: 'Games' })).toBeVisible({ timeout: 15000 });
    await expect(page.locator('.pager-count')).toContainText('of 6 games');
    await shot(page, 'runs-08-pack-upload.png');

    await page.locator('tr[data-game="1"]').click();
    await expect(page.locator('.table-screen[data-seats="3"]')).toBeVisible({ timeout: 15000 });
    const next = page.getByRole('button', { name: 'Next decision' });
    for (let i = 0; i < 4; i++) await next.click();
    await expect(page.locator('.replay-step-info')).toContainText('Step 4 /');
    await shot(page, 'runs-09-pack-game-stepped.png');

    await page.goBack();
    await expect(page.locator('tr[data-game]').first()).toBeVisible();
    await page.getByRole('button', { name: 'Open another' }).click();
    await expect(page.getByRole('heading', { name: 'Open a replay file' })).toBeVisible();
  });

  test('a .json file still opens', async ({ page, serverDir }) => {
    await page.goto('/replays');
    await page
      .locator('input[type="file"]')
      .setInputFiles(path.join(serverDir, 'run-replay-2seat.json'));
    await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 15000 });
    await expect(page.locator('.table-screen[data-seats="2"]')).toBeVisible();
    await page.goBack();
    await expect(page.getByRole('heading', { name: 'Open a replay file' })).toBeVisible();
  });
});
