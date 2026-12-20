import fs from 'node:fs';
import path from 'node:path';
import type { APIRequestContext, Locator, Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { seedDeck, syncCards } from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'run-stats';

interface Seed {
  name: string;
  slug: string;
  text: string;
}

const deck = (name: string, text: string): Seed => ({
  name,
  slug: name.toLowerCase().replaceAll(' ', '-'),
  text,
});

const DECKS = {
  dawn: deck('Verify Dawn Guard', '20 Synthetic Plains\n20 Synthetic Warden'),
  tide: deck('Verify Tide Callers', '20 Synthetic Island\n20 Synthetic Counter'),
  crypt: deck('Verify Crypt Rats', '20 Synthetic Swamp\n20 Synthetic Relentless Rat'),
  ember: deck('Verify Ember Giants', '20 Synthetic Mountain\n20 Synthetic Giant'),
  raiders: deck(
    'Verify Ember Raiders',
    '20 Synthetic Mountain\n10 Synthetic Raider\n10 Synthetic Phoenix',
  ),
  grove: deck('Verify Grove Bears', '20 Synthetic Forest\n20 Synthetic Bear'),
  wild: deck('Verify Wild Tramplers', '20 Synthetic Forest\n20 Synthetic Trampler'),
  gold: deck(
    'Verify Gold Mix',
    '10 Synthetic Mountain\n10 Synthetic Forest\n10 Synthetic Giant\n10 Synthetic Bear',
  ),
  steel: deck('Verify Steel Cafe', '20 Synthetic Forest\n20 Synthetic Cafe'),
};

const TWO = {
  name: 'verify-stats-two',
  decks: [DECKS.raiders, DECKS.ember],
  players: 2,
  games: 40,
};
const THREE = {
  name: 'verify-stats-three',
  decks: [DECKS.raiders, DECKS.ember, DECKS.wild],
  players: 3,
  games: 40,
};
const MANY = {
  name: 'verify-stats-many',
  decks: Object.values(DECKS),
  // 2 seats: 3 seat games of these decks mostly reach the turn cap and draw.
  players: 2,
  games: 144,
};

const OLD = { name: 'verify-stats-old' };

const SIZES = [
  { width: 1920, height: 1080 },
  { width: 1600, height: 900 },
  { width: 1024, height: 768 },
];

async function removeRun(request: APIRequestContext, name: string) {
  await request.post(`/api/runs/${name}/stop`);
  for (let i = 0; i < 100; i++) {
    const res = await request.delete(`/api/runs/${name}`);
    if (res.status() !== 409) return;
    await new Promise((r) => setTimeout(r, 200));
  }
}

async function playRun(
  request: APIRequestContext,
  run: { name: string; decks: Seed[]; players: number; games: number },
) {
  await removeRun(request, run.name);
  const response = await request.post('/api/runs', {
    data: {
      name: run.name,
      decks: run.decks.map((d) => d.slug),
      bots: ['heuristic'],
      players: run.players,
      format: 'freeform',
      games: run.games,
      seed: 11,
      keep: 'all',
    },
  });
  expect(response.ok(), await response.text()).toBe(true);
  for (let i = 0; i < 600; i++) {
    const status = (await (await request.get(`/api/runs/${run.name}/status`)).json()) as {
      progress: unknown;
      report: unknown;
    };
    if (!status.progress && status.report) return;
    await new Promise((r) => setTimeout(r, 500));
  }
  throw new Error(`The run ${run.name} did not finish`);
}

async function openStats(page: Page, name: string) {
  await page.goto(`/replays?run=${name}&view=stats`);
  await expect(page.getByRole('tab', { name: 'Statistics' })).toHaveAttribute(
    'aria-selected',
    'true',
    { timeout: 30_000 },
  );
  await expect(page.locator('.pie-slice').first()).toBeVisible();
  await page.mouse.move(5, 5);
}

async function inSlice(page: Page, slice: Locator) {
  const point = await slice.evaluate((path) => {
    const geometry = path as unknown as SVGGeometryElement;
    const svg = geometry.ownerSVGElement;
    const matrix = geometry.getScreenCTM();
    if (!svg || !matrix) throw new Error('slice is not drawn');
    const box = geometry.getBBox();
    const inside: DOMPoint[] = [];
    for (let x = box.x; x <= box.x + box.width; x += 3) {
      for (let y = box.y; y <= box.y + box.height; y += 3) {
        const p = svg.createSVGPoint();
        p.x = x;
        p.y = y;
        if (geometry.isPointInFill(p)) inside.push(p);
      }
    }
    const best = inside.reduce((a, b) => (Math.hypot(a.x, a.y) > Math.hypot(b.x, b.y) ? a : b));
    const target = svg.createSVGPoint();
    target.x = best.x * 0.7;
    target.y = best.y * 0.7;
    const screen = target.matrixTransform(matrix);
    return { x: screen.x, y: screen.y };
  });
  await page.mouse.move(point.x, point.y);
}

/** Waits until the page paints an element at an opacity, once its transition has ended. */
async function expectOpacity(locator: Locator, opacity: number) {
  await expect
    .poll(async () => Number(await locator.evaluate((el) => getComputedStyle(el).opacity)), {
      timeout: 2000,
    })
    .toBe(opacity);
}

async function sizes(page: Page, name: string, caption: string) {
  for (const size of SIZES) {
    await page.setViewportSize(size);
    await page.mouse.move(5, 5);
    await shot(
      page,
      FEATURE,
      `${name}-${size.width.toString()}`,
      `${caption} at ${size.width.toString()} by ${size.height.toString()}.`,
    );
  }
  await page.setViewportSize(SIZES[0] ?? { width: 1920, height: 1080 });
}

/** The matrix at 1920 and at 1024 wide, with the explanation in its corner. */
async function matrixShots(page: Page, name: string, caption: string) {
  const matrix = page.getByRole('region', { name: 'Matchups' }).locator('.matchups');
  for (const size of [SIZES[0], SIZES[2]]) {
    if (!size) continue;
    await page.setViewportSize(size);
    await matrix.scrollIntoViewIfNeeded();
    await page.mouse.move(5, 5);
    await shot(
      page,
      FEATURE,
      `${name}-matrix-${size.width.toString()}`,
      `${caption} at ${size.width.toString()} wide.`,
      matrix,
    );
  }
  await page.setViewportSize(SIZES[0] ?? { width: 1920, height: 1080 });
}

test.beforeAll(async ({ request }) => {
  test.setTimeout(240_000);
  await syncCards(request);
  for (const d of Object.values(DECKS)) await seedDeck(request, d.name, d.text);
  await playRun(request, TWO);
  await playRun(request, THREE);
  await playRun(request, MANY);
});

test.afterAll(async ({ request }) => {
  for (const run of [TWO, THREE, MANY]) await removeRun(request, run.name);
});

test.use({ viewport: { width: 1920, height: 1080 } });

test('a 2 seat run with 2 decks: the charts at three window sizes', async ({ page }) => {
  await openStats(page, TWO.name);
  await sizes(page, 'two-decks', 'The statistics of a 2 seat run with 2 decks');
  await matrixShots(page, 'two-decks', 'The matrix of a 2 seat run with 2 decks');
});

test('a 3 seat run with 3 decks: the place choice, hover states and the games of a deck', async ({
  page,
}) => {
  await openStats(page, THREE.name);
  await sizes(page, 'three-decks', 'The statistics of a 3 seat run with 3 decks');
  await matrixShots(page, 'three-decks', 'The matrix of a 3 seat run with 3 decks');

  const wins = page.getByRole('region', { name: 'Win rates' });
  const place = wins.getByRole('combobox', { name: 'Place' });
  await hoverShot(page, FEATURE, 'place-hover', 'The hover state of the place choice.', place);
  await place.selectOption({ label: '2nd place' });
  await page.mouse.move(5, 5);
  await expect(wins.locator('.key-head-rate')).toHaveText('2nd place');
  await shot(
    page,
    FEATURE,
    'three-second-place',
    'The pie and key for the 2nd places: the column says 2nd place, and the average place stays.',
    wins,
  );
  await place.selectOption({ label: '3rd place' });
  await shot(page, FEATURE, 'three-third-place', 'The pie and key for the 3rd places.', wins);
  await place.selectOption({ label: '1st place' });

  await inSlice(page, wins.locator('.pie-slice').first());
  await expect(wins.locator('.key-entry.active')).toHaveCount(1);
  const keys = wins.locator('.key-entry');
  await expectOpacity(keys.first(), 1);
  await expectOpacity(keys.nth(1), 0.45);
  await expectOpacity(wins.locator('.pie-slice').nth(1), 0.45);
  await shot(
    page,
    FEATURE,
    'slice-hover',
    'Hovering a slice highlights it and its key entry, and dims the other slices and key entries.',
    wins,
  );

  const entry = wins.locator('button.key-entry').nth(1);
  await hoverShot(
    page,
    FEATURE,
    'key-hover',
    'Hovering a key entry highlights its slice, and dims the other slices and key entries.',
    entry,
    wins,
  );
  const order = page.getByRole('region', { name: 'Turn order' });
  await hoverShot(
    page,
    FEATURE,
    'order-hover',
    'Hovering a turn order segment highlights its key entry.',
    order.locator('.order-segment[data-position="1"]'),
    order,
  );
  const tile = page.getByRole('region', { name: 'Matchups' }).locator('button.matrix-tile').first();
  const tooltip = (await tile.getAttribute('title')) ?? '';
  expect(tooltip).toMatch(/ won \d+ of \d+ games with .+ as an opponent\. 95% interval /);
  await hoverShot(
    page,
    FEATURE,
    'tile-hover',
    `Hovering a matchup tile dims the tiles and labels outside its row and column. Its tooltip says: "${tooltip}"`,
    tile,
    page.getByRole('region', { name: 'Matchups' }).locator('.matchups'),
  );

  await entry.focus();
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Tab');
  await expect(wins.locator('.key-entry.active')).toHaveCount(1);
  await expectOpacity(wins.locator('.key-entry').first(), 0.45);
  await shot(
    page,
    FEATURE,
    'key-focus',
    'The keyboard focus on a key entry highlights its slice, and dims the others.',
    wins,
  );

  await tile.focus();
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Tab');
  await expect(page.locator('.matrix-cell.dim')).not.toHaveCount(0);
  await shot(
    page,
    FEATURE,
    'tile-focus',
    'The keyboard focus on a matchup tile shows the same cross as hovering it.',
    page.getByRole('region', { name: 'Matchups' }).locator('.matchups'),
  );

  await entry.click();
  await expect(page).toHaveURL(/view=games/);
  await expect(page.locator('tr[data-game]').first()).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'games-of-deck', 'The Games tab after a click on a key entry.');

  await page.getByRole('tab', { name: 'Statistics' }).click();
  await expect(page.locator('.pie-slice').first()).toBeVisible();
  const first = page
    .getByRole('region', { name: 'Matchups' })
    .locator('button.matrix-tile')
    .first();
  const names = /^(.+) with (.+) as an opponent/.exec(
    (await first.getAttribute('aria-label')) ?? '',
  );
  await first.click();
  await expect(page.locator('tr[data-game]').first()).toBeVisible();
  const games = page.locator('tr[data-game]');
  expect(await games.count()).toBeGreaterThan(0);
  for (const game of await games.all()) {
    await expect(game).toContainText(names?.[1] ?? 'missing');
    await expect(game).toContainText(names?.[2] ?? 'missing');
  }
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'games-of-matchup',
    `The Games tab after a click on the tile of ${names?.[1] ?? ''} with ${names?.[2] ?? ''} as an opponent: every listed game has both decks.`,
  );
});

test('a run with 9 decks: colors, the matrix and the window sizes', async ({ page }) => {
  await openStats(page, MANY.name);
  await sizes(page, 'many-decks', 'The statistics of a 2 seat run with 9 decks');
  await matrixShots(page, 'many-decks', 'The matrix of a 2 seat run with 9 decks');

  await expect(page.locator('.win-rates button.key-entry .place-value')).toHaveCount(9);
  await expect(page.locator('.win-rates .key-entry .place-value').first()).toHaveText(
    /^\d\.\d\d ± \d\.\d\d$/,
  );

  const colors = await page
    .locator('.win-rates .key-entry .swatch:not(.hatched)')
    .evaluateAll((swatches) => swatches.map((s) => (s as HTMLElement).style.background));
  expect(new Set(colors).size).toBe(9);

  const wins = page.getByRole('region', { name: 'Win rates' });
  await wins.getByRole('combobox', { name: 'Place' }).selectOption({ label: '2nd place' });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'many-second-place',
    'The pie and key for the 2nd places of 9 decks.',
    wins,
  );
  await wins.getByRole('combobox', { name: 'Place' }).selectOption({ label: '1st place' });

  const matrix = page.getByRole('region', { name: 'Matchups' }).locator('.matchups');
  await hoverShot(
    page,
    FEATURE,
    'many-tile-hover',
    'Hovering a tile of the 9 deck matrix dims the tiles and labels outside its row and column.',
    matrix.locator('button.matrix-tile').nth(12),
    matrix,
  );
});

test('a run saved before the matrix counted wins by games shows it muted, with a note', async ({
  page,
  serverDir,
}) => {
  const runs = path.join(serverDir, 'runs');
  const saved = path.join(runs, OLD.name);
  fs.rmSync(saved, { recursive: true, force: true });
  fs.cpSync(path.join(runs, THREE.name), saved, { recursive: true });
  const summary = path.join(saved, 'summary.json');
  const report = JSON.parse(fs.readFileSync(summary, 'utf8')) as {
    stats: { matrix: { wins?: number[][] } | null };
  };
  if (report.stats.matrix) delete report.stats.matrix.wins;
  fs.writeFileSync(summary, JSON.stringify(report));
  try {
    await openStats(page, OLD.name);
    const matrix = page.getByRole('region', { name: 'Matchups' }).locator('.matchups');
    await expect(matrix.locator('.matrix-note')).toBeVisible();
    await expect(matrix.locator('button.matrix-tile.muted').first()).toBeVisible();
    await matrix.scrollIntoViewIfNeeded();
    await page.mouse.move(5, 5);
    await shot(
      page,
      FEATURE,
      'old-run-matrix',
      'The matrix of a run saved before the wins were counted by games: muted tiles and a note.',
      matrix,
    );
  } finally {
    fs.rmSync(saved, { recursive: true, force: true });
  }
});

test('the run list, the games of a run and a replay file use the width of the window', async ({
  page,
  serverDir,
}) => {
  await page.goto('/replays');
  await expect(page.locator(`tr[data-run="${THREE.name}"]`)).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'runs-list-wide', 'The run list at 1920 wide.');
  await page.goto(`/replays?run=${THREE.name}&view=games`);
  await expect(page.locator('tr[data-game]').first()).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'games-wide', 'The Games tab at 1920 wide.');
  await page.setViewportSize({ width: 1024, height: 768 });
  const tabs = page.getByRole('tablist', { name: 'Run views' });
  await shot(
    page,
    FEATURE,
    'tabs-games',
    'The Games tab selected: each label is centered over its underline.',
    tabs,
  );
  await page.getByRole('tab', { name: 'Statistics' }).click();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'tabs-statistics',
    'The Statistics tab selected: its label is centered over its underline too.',
    tabs,
  );
  await page.setViewportSize({ width: 1920, height: 1080 });
  await page.goto('/replays');
  await page
    .locator('input[type="file"]')
    .setInputFiles(path.join(serverDir, 'runs', THREE.name, 'replays.mtgpack'));
  await expect(page.locator('tr[data-game]').first()).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'file-games-wide', 'The game list of a replay file at 1920 wide.');
});
