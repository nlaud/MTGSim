import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { expect, test, type APIRequestContext } from '@playwright/test';
import { seedDeck, syncCards } from './table_helpers';

const SERVER_PORT = process.env.E2E_SERVER_PORT ?? '7898';
const ROOT = path.resolve(import.meta.dirname, '../../..');
const SCREENSHOT_DIR = path.resolve(process.cwd(), 'test-results');
const RUNS_DIR = path.join(ROOT, 'target', 'e2e-runs');
const RUN_NAME = 'e2e-run';
const DECK_NAME = 'Run Replay Deck';
const SEAT_COUNTS = [2, 3, 4];
/** The pack holds the three games (2, 3 and 4 seats) this many times: game n has n % 3 + 2 seats. */
const REPEAT = 40;
const GAMES = SEAT_COUNTS.length * REPEAT;

/** Plays a game on the server with passes only and returns its replay as a JSON file. */
async function playReplay(
  request: APIRequestContext,
  seats: number,
  decisions: number,
): Promise<string> {
  const res = await request.post('/api/games', {
    data: {
      deckSlugs: Array(seats).fill('run-replay-deck') as string[],
      seed: 100 + seats,
      config:
        seats === 2
          ? null
          : { startingLife: '20', startingHandSize: 7, maxHandSize: 7, playerCount: seats },
    },
  });
  expect(res.ok()).toBeTruthy();
  const { gameId } = (await res.json()) as { gameId: string };
  const ws = new WebSocket(
    `ws://127.0.0.1:${SERVER_PORT}/api/games/${encodeURIComponent(gameId)}/ws?view=full`,
  );
  await new Promise<void>((resolve, reject) => {
    let count = 0;
    const timeout = setTimeout(() => {
      ws.close();
      reject(new Error(`Timed out after ${count.toString()} decisions`));
    }, 30000);
    ws.onmessage = (event) => {
      const msg = JSON.parse(event.data as string) as {
        type: string;
        decisionRequest?: { kind: string } | null;
      };
      if (msg.type !== 'fullView' || !msg.decisionRequest) return;
      const kind = msg.decisionRequest.kind;
      if (count >= decisions || (kind !== 'mulligan' && kind !== 'priority')) {
        clearTimeout(timeout);
        ws.close();
        resolve();
        return;
      }
      count++;
      const decision = kind === 'mulligan' ? { action: 'keep' } : { action: 'passPriority' };
      ws.send(JSON.stringify({ type: 'decision', decision }));
    };
    ws.onerror = () => {
      clearTimeout(timeout);
      reject(new Error('WebSocket connection error'));
    };
  });
  await new Promise((r) => setTimeout(r, 300));
  const replay = await request.get(`/api/games/${encodeURIComponent(gameId)}/replay`);
  expect(replay.ok()).toBeTruthy();
  fs.mkdirSync(SCREENSHOT_DIR, { recursive: true });
  const file = path.join(SCREENSHOT_DIR, `run-replay-${seats.toString()}seat.json`);
  fs.writeFileSync(file, await replay.text(), 'utf-8');
  return file;
}

const shot = async (page: import('@playwright/test').Page, name: string) => {
  await page.screenshot({ path: path.join(SCREENSHOT_DIR, name) });
};

test.describe('Runs and packs in the replay viewer', () => {
  let packPath: string;

  test.beforeAll(async ({ request }) => {
    test.setTimeout(240_000);
    await syncCards(request);
    await seedDeck(request, DECK_NAME, ['20 Synthetic Plains', '20 Synthetic Bear'].join('\n'));
    const files = [];
    for (const seats of SEAT_COUNTS) files.push(await playReplay(request, seats, 30));

    // The fixture tool packs the games: a run folder in the server's runs folder, and one
    // pack file to upload. The folder has no summary, like a run that ended before it wrote one.
    const runDir = path.join(RUNS_DIR, RUN_NAME);
    fs.rmSync(runDir, { recursive: true, force: true });
    fs.mkdirSync(runDir, { recursive: true });
    const cargo = ['run', '--quiet', '--target-dir', 'target/e2e', '-p', 'mtg-server'];
    const tool = ['--example', 'pack_replays', '--'];
    execFileSync(
      'cargo',
      [
        ...cargo,
        ...tool,
        path.join(runDir, 'replays.mtgpack'),
        '--repeat',
        REPEAT.toString(),
        ...files,
      ],
      { cwd: ROOT, stdio: 'inherit' },
    );
    packPath = path.join(SCREENSHOT_DIR, 'upload.mtgpack');
    execFileSync('cargo', [...cargo, ...tool, packPath, '--repeat', '2', ...files], {
      cwd: ROOT,
      stdio: 'inherit',
    });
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
    // Game 0 has 2 seats and game 1 has 3: the header shows the widest count of the run.
    await expect(rows.first()).toContainText('#0');
    await shot(page, 'runs-02-game-list.png');

    await page.getByRole('button', { name: 'Next' }).click();
    await expect(page.locator('.pager-count')).toContainText(`51 - 100 of ${GAMES.toString()}`);
    await expect(rows.first()).toContainText('#50');
    await page.getByRole('button', { name: 'Previous' }).click();
    await expect(rows.first()).toContainText('#0');

    // Winner: seat 1 wins the games whose number is 0 mod the seat count.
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
    // Game 1 is the 3 seat game.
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

    // Take over continues the game by hand.
    await page.getByRole('button', { name: 'Take over here' }).click();
    await expect(page).toHaveURL(/\/\?game=/);
    await expect(page.locator('.table-screen[data-seats="3"]')).toBeVisible({ timeout: 10000 });

    // Back from the game goes to the list of the run.
    await page.goto(`/replays?run=${RUN_NAME}&game=1`);
    await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 15000 });
    await page.getByRole('button', { name: 'Back to the games' }).click();
    await expect(page).toHaveURL(/\/replays\?run=e2e-run&view=games$/);
    await expect(page.locator('tr[data-game]').first()).toBeVisible();
  });

  test('the controls bar with the back button stays on one line at 1024 wide', async ({ page }) => {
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

    await page.locator('tr[data-game="1"]').getByRole('button', { name: 'Open' }).click();
    await expect(page.locator('.table-screen[data-seats="3"]')).toBeVisible({ timeout: 15000 });
    const next = page.getByRole('button', { name: 'Next decision' });
    for (let i = 0; i < 4; i++) await next.click();
    await expect(page.locator('.replay-step-info')).toContainText('Step 4 /');
    await shot(page, 'runs-09-pack-game-stepped.png');

    await page.getByRole('button', { name: 'Back to the games' }).click();
    await expect(page.locator('tr[data-game]').first()).toBeVisible();
    await page.getByRole('button', { name: 'Open another' }).click();
    await expect(page.getByRole('heading', { name: 'Open a replay file' })).toBeVisible();
  });

  test('a .json file still opens', async ({ page }) => {
    await page.goto('/replays');
    await page
      .locator('input[type="file"]')
      .setInputFiles(path.join(SCREENSHOT_DIR, 'run-replay-2seat.json'));
    await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 15000 });
    await expect(page.locator('.table-screen[data-seats="2"]')).toBeVisible();
    await page.getByRole('button', { name: 'Back to the file picker' }).click();
    await expect(page.getByRole('heading', { name: 'Open a replay file' })).toBeVisible();
  });
});
