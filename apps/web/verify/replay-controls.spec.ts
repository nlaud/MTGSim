import { readFile } from 'node:fs/promises';
import path from 'node:path';
import type { Page } from '@playwright/test';
import { playReplay } from '../e2e/replay_setup';
import { expect, test } from '../e2e/fixtures';
import { seedDeck, syncCards } from '../e2e/table_helpers';
import { clip, hoverShot, shot } from './evidence';

const FEATURE = 'replay-controls';
const RUN = 'verify-controls';
const DECKS = [
  { name: 'Verify Controls Bears', slug: 'verify-controls-bears', creature: 'Synthetic Bear' },
  {
    name: 'Verify Controls Tramplers',
    slug: 'verify-controls-tramplers',
    creature: 'Synthetic Trampler',
  },
];
const GAMES = 40;

test.beforeAll(async ({ request, serverUrl, serverDir }) => {
  test.setTimeout(240_000);
  await syncCards(request);
  for (const deck of DECKS) {
    await seedDeck(
      request,
      deck.name,
      `20 Synthetic Forest
20 ${deck.creature}`,
    );
  }
  await playReplay(serverUrl, serverDir, request, DECKS[0]?.slug ?? '', 2, 30);
  const started = await request.post('/api/runs', {
    data: {
      name: RUN,
      decks: DECKS.map((d) => d.slug),
      bots: ['heuristic', 'heuristic'],
      players: 2,
      format: 'freeform',
      games: GAMES,
      seed: 7,
      keep: 'all',
    },
  });
  expect(started.ok()).toBeTruthy();
  await expect
    .poll(
      async () => {
        const status = (await (await request.get(`/api/runs/${RUN}/status`)).json()) as {
          report: unknown;
          progress: unknown;
        };
        return status.report !== null && status.progress === null;
      },
      { timeout: 200_000 },
    )
    .toBe(true);
});

const stepText = (page: Page) => page.locator('.replay-step-info strong');

async function openGame(page: Page, game: number) {
  await page.goto(`/replays?run=${RUN}&view=games`);
  await page.locator(`tr[data-game="${game.toString()}"]`).click();
  await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 15000 });
  await expect(page.locator('.table-screen')).toBeVisible();
}

test('the viewer: the bar at the bottom, no footer, no back arrow, Seat 1 first', async ({
  page,
}) => {
  test.setTimeout(120_000);
  await page.goto('/');
  await expect(page.locator('footer.footer')).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'new-game-footer', 'The new game form keeps the footer.');

  await openGame(page, 0);
  const bar = page.locator('.replay-controls-bar');
  await expect(page.locator('footer.footer')).toHaveCount(0);
  await expect(page.locator('.replay-perspective-select')).toHaveValue('0');
  await expect(bar.getByRole('button')).toHaveText(['◀', '▶', 'Take over here']);
  const barBox = await bar.boundingBox();
  expect(barBox).not.toBeNull();
  expect(Math.round((barBox?.y ?? 0) + (barBox?.height ?? 0))).toBe(900);
  expect(barBox?.height).toBeLessThanOrEqual(40);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'viewer-1600',
    'The replay viewer at 1600 by 900: the bar where the footer was, seen from Seat 1.',
  );
  await shot(page, FEATURE, 'bar-1600', 'The bar at 1600 wide.', bar);

  await page.setViewportSize({ width: 1024, height: 768 });
  await expect(page.locator('footer.footer')).toHaveCount(0);
  expect(await bar.evaluate((el) => el.scrollWidth > el.clientWidth)).toBeFalsy();
  expect((await bar.boundingBox())?.height).toBeLessThanOrEqual(40);
  await shot(page, FEATURE, 'viewer-1024', 'The replay viewer at 1024 by 768.');
  await shot(page, FEATURE, 'bar-1024', 'The bar at 1024 wide: still one line.', bar);
  await page.setViewportSize({ width: 1600, height: 900 });

  await page.goBack();
  await expect(page.locator('tr[data-game]').first()).toBeVisible();
  await expect(page.locator('footer.footer')).toBeVisible();
});

test('the bar: Previous and Next by click and by key, and every tooltip', async ({ page }) => {
  test.setTimeout(120_000);
  await openGame(page, 0);
  const bar = page.locator('.replay-controls-bar');
  const prev = bar.getByRole('button', { name: 'Previous decision' });
  const next = bar.getByRole('button', { name: 'Next decision' });
  await expect(prev).toBeDisabled();
  await expect(next).toHaveAttribute(
    'title',
    /Right arrow.*Shift for a phase.*Ctrl\+Shift for a turn/,
  );
  await expect(prev).toHaveAttribute(
    'title',
    /Left arrow.*Shift for a phase.*Ctrl\+Shift for a turn/,
  );

  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'bar-start', 'The bar at step 0: Previous is disabled.', bar);
  await hoverShot(page, FEATURE, 'next-hover', 'The hover state of Next.', next, bar);
  await next.click();
  await hoverShot(page, FEATURE, 'prev-hover', 'The hover state of Previous.', prev, bar);
  await hoverShot(
    page,
    FEATURE,
    'step-hover',
    'The hover state of the step text.',
    bar.locator('.replay-step-info'),
    bar,
  );
  await hoverShot(
    page,
    FEATURE,
    'pill-hover',
    'The hover state of the current decision.',
    bar.locator('.replay-decision-pill'),
    bar,
  );
  await hoverShot(
    page,
    FEATURE,
    'scrubber-hover',
    'The hover state of the progress bar.',
    bar.locator('.replay-scrubber'),
    bar,
  );
  await hoverShot(
    page,
    FEATURE,
    'turn-hover',
    'The hover state of the turn box.',
    bar.locator('.replay-turn-input'),
    bar,
  );
  await hoverShot(
    page,
    FEATURE,
    'perspective-hover',
    'The hover state of the perspective menu.',
    bar.locator('.replay-perspective-select'),
    bar,
  );
  await hoverShot(
    page,
    FEATURE,
    'takeover-hover',
    'The hover state of Take over here.',
    bar.getByRole('button', { name: 'Take over here' }),
    bar,
  );
  // The dark text of every blue button, as on Pass priority.
  await expect(bar.getByRole('button', { name: 'Take over here' })).toHaveCSS(
    'color',
    'rgb(6, 20, 28)',
  );

  await page.mouse.move(5, 5);
  await page.locator('.table-field').click({ position: { x: 50, y: 50 } });
  await expect(stepText(page)).toHaveText('1');
  await page.keyboard.press('ArrowLeft');
  await expect(stepText(page)).toHaveText('0');
  await page.keyboard.press('ArrowLeft');
  await expect(stepText(page)).toHaveText('0');

  const key = async (combo: string) => {
    await page.keyboard.press(combo);
    await page.waitForTimeout(350);
  };
  await clip(
    page,
    FEATURE,
    'keys',
    'Stepping with Right, Shift+Right (a phase), Ctrl+Shift+Right (a turn) and Left.',
    async () => {
      await key('ArrowRight');
      await key('ArrowRight');
      await key('Shift+ArrowRight');
      await key('Shift+ArrowRight');
      await key('Control+Shift+ArrowRight');
      await key('Control+Shift+ArrowRight');
      await key('Control+Shift+ArrowLeft');
      await key('ArrowLeft');
    },
  );
  const afterKeys = Number(await stepText(page).textContent());

  await key('Control+Shift+ArrowLeft');
  await key('Control+Shift+ArrowLeft');
  await key('Control+Shift+ArrowLeft');
  await expect(stepText(page)).toHaveText('0');
  await clip(
    page,
    FEATURE,
    'buttons',
    'The same steps with clicks: Next, Shift+Next, Ctrl+Shift+Next, Ctrl+Shift+Previous, Previous.',
    async () => {
      await next.click();
      await page.waitForTimeout(350);
      await next.click();
      await page.waitForTimeout(350);
      await next.click({ modifiers: ['Shift'] });
      await page.waitForTimeout(350);
      await next.click({ modifiers: ['Shift'] });
      await page.waitForTimeout(350);
      await next.click({ modifiers: ['Control', 'Shift'] });
      await page.waitForTimeout(350);
      await next.click({ modifiers: ['Control', 'Shift'] });
      await page.waitForTimeout(350);
      await prev.click({ modifiers: ['Control', 'Shift'] });
      await page.waitForTimeout(350);
      await prev.click();
    },
    600,
    bar,
  );
  expect(Number(await stepText(page).textContent())).toBe(afterKeys);
});

test('the progress bar: lines centered on the dot, and no glow after a click', async ({ page }) => {
  test.setTimeout(120_000);
  await openGame(page, 0);
  const bar = page.locator('.replay-controls-bar');
  const wrap = bar.locator('.replay-scrubber-wrap');
  const scrubber = bar.locator('.replay-scrubber');
  const marks = bar.locator('.replay-turn-mark');
  const turn = bar.locator('.replay-turn-input');
  const count = await marks.count();
  expect(count).toBeGreaterThan(3);

  const total = Number(await scrubber.getAttribute('max'));
  const markSteps: number[] = [];
  for (let i = 0; i < count; i++) {
    const box = await marks.nth(i).boundingBox();
    const sbox = await scrubber.boundingBox();
    const thumb = 14;
    const ratio =
      ((box?.x ?? 0) + (box?.width ?? 0) / 2 - (sbox?.x ?? 0) - thumb / 2) /
      ((sbox?.width ?? 0) - thumb);
    markSteps.push(Math.round(ratio * total));
  }
  const places: [string, number][] = [
    ['first', 1],
    ['middle', Math.floor(count / 2)],
    ['last', count - 1],
  ];
  for (const [name, index] of places) {
    await turn.fill(String(index));
    await turn.press('Enter');
    await expect(stepText(page)).toHaveText(String(markSteps[index]));
    await page.mouse.move(5, 5);
    await shot(
      page,
      FEATURE,
      `scrubber-${name}-turn`,
      `The progress bar at the first step of the ${name} turn: the dot sits on the line.`,
      wrap,
    );
  }

  await turn.fill(String(count - 1));
  await turn.press('Enter');
  for (const width of [1024, 1920]) {
    await page.setViewportSize({ width, height: 900 });
    await page.mouse.move(5, 5);
    await shot(
      page,
      FEATURE,
      `scrubber-last-turn-${width.toString()}`,
      `The progress bar at the last turn at ${width.toString()} wide: the dot still sits on the line.`,
      wrap,
    );
  }
  await page.setViewportSize({ width: 1600, height: 900 });
  await turn.fill('1');
  await turn.press('Enter');
  const box = await scrubber.boundingBox();
  await page.mouse.click(
    (box?.x ?? 0) + (box?.width ?? 0) * 0.4,
    (box?.y ?? 0) + (box?.height ?? 0) / 2,
  );
  await page.mouse.move(5, 5);
  await expect(scrubber).toBeFocused();
  expect(await scrubber.evaluate((el) => getComputedStyle(el).outlineStyle)).toBe('none');
  expect(await scrubber.evaluate((el) => getComputedStyle(el).boxShadow)).toBe('none');
  await shot(
    page,
    FEATURE,
    'scrubber-after-click',
    'The progress bar after a mouse click: no glow.',
    wrap,
  );

  await page.keyboard.press('ArrowRight');
  await shot(
    page,
    FEATURE,
    'scrubber-keyboard-focus',
    'The progress bar after a key press: a subtle ring on the dot.',
    wrap,
  );
});

test('the footer: not in a game, back on the other screens', async ({ page, request }) => {
  const res = await request.post('/api/games', {
    data: { deckSlugs: ['verify-controls-bears', 'verify-controls-bears'] },
  });
  const { gameId } = (await res.json()) as { gameId: string };
  await page.goto(`/?game=${gameId}`);
  await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
  await expect(page.locator('footer.footer')).toHaveCount(0);
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'game-no-footer', 'A game on the table has no footer.');
  await page.goto('/decks');
  await expect(page.locator('footer.footer')).toBeVisible();
  await page.goto('/replays');
  await expect(page.locator('footer.footer')).toBeVisible();
});

test('a replay file: browser back returns to the file picker', async ({ page, serverDir }) => {
  await page.goto('/replays');
  await page
    .locator('input[type="file"]')
    .setInputFiles(path.join(serverDir, 'run-replay-2seat.json'));
  await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 15000 });
  await expect(page.locator('footer.footer')).toHaveCount(0);
  await page.goBack();
  await expect(page.getByRole('heading', { name: 'Open a replay file' })).toBeVisible();
  await expect(page.locator('footer.footer')).toBeVisible();
});

test('the games list: rows open the game, and the pager has its own edge', async ({ page }) => {
  await page.goto(`/replays?run=${RUN}&view=games`);
  const rows = page.locator('tr[data-game]');
  await expect(rows.first()).toBeVisible();
  await expect(page.getByRole('button', { name: /^Open/ })).toHaveCount(0);
  await expect(page.locator('.pager-count')).toContainText('of 40 games');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'games-list',
    'The games of a run: no Open buttons, the pager below the rows.',
  );
  await hoverShot(
    page,
    FEATURE,
    'games-row-hover',
    'The hover state of a row: the whole row opens the game.',
    rows.nth(1),
  );

  await rows.nth(2).focus();
  await page.keyboard.press('Shift+Tab');
  await page.keyboard.press('Tab');
  await shot(page, FEATURE, 'games-row-focus', 'The keyboard focus on a row.');

  const wrap = page.locator('.browser-table-wrap');
  await wrap.evaluate((el) => {
    el.scrollTop = el.scrollHeight / 2;
  });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'games-list-scrolled',
    'The list scrolled in the middle: rows end at the pager, which has its own edge.',
  );
  await wrap.evaluate((el) => {
    el.scrollTop = el.scrollHeight;
  });
  await shot(
    page,
    FEATURE,
    'games-list-end',
    'The list scrolled to its end: the last row is clear of the edge.',
  );
  await wrap.evaluate((el) => {
    el.scrollTop = el.scrollHeight / 3;
  });
  await page.setViewportSize({ width: 1024, height: 768 });
  await shot(
    page,
    FEATURE,
    'games-list-1024',
    'The list at 1024 by 768: the rows fade out above the pager.',
  );
  await page.setViewportSize({ width: 1600, height: 900 });

  await rows.nth(2).focus();
  await page.keyboard.press('Enter');
  await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 15000 });
});

test('Take over here: the message when the server refuses, and the game it opens', async ({
  page,
}) => {
  await openGame(page, 1);
  const scrubber = page.locator('.replay-scrubber');
  const last = Number((await scrubber.getAttribute('max')) ?? '0');
  await scrubber.fill((last - 4).toString());
  await expect(page.locator('.replay-step-info')).toContainText(`Step ${(last - 4).toString()} /`);
  const takeOver = page.getByRole('button', { name: 'Take over here' });
  await page.route('**/api/games/replay', (route) =>
    route.fulfill({ status: 400, json: { error: 'The server does not know this card' } }),
  );
  await takeOver.click();
  await expect(page.locator('.replay-table-error')).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'take-over-refused', 'The viewer says why it did not open the game.');
  await page.unroute('**/api/games/replay');
  await takeOver.click();
  await expect(page).toHaveURL(/\/\?game=/);
  await expect(page.locator('.table-screen')).toBeVisible({ timeout: 15000 });
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'take-over', 'A game of a run goes on from the step of the viewer.');
});

test('a replay file with a card that the server does not know', async ({ page, serverDir }) => {
  const file = JSON.parse(
    await readFile(path.join(serverDir, 'run-replay-2seat.json'), 'utf8'),
  ) as { decks: string[][] };
  file.decks[0]?.push('00000000-0000-0000-0000-00000000ffff');
  await page.goto('/replays');
  await page.locator('input[type="file"]').setInputFiles({
    name: 'unknown-card.json',
    mimeType: 'application/json',
    buffer: Buffer.from(JSON.stringify(file)),
  });
  await expect(page.getByRole('alert')).toBeVisible({ timeout: 15000 });
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'unknown-card', 'The file picker names the card it does not know.');
});
