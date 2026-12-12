import type { APIRequestContext, Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { seedDeck, syncCards } from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'simulations';
/** Decks whose creatures attack, so the seats finish in different places. */
const DECKS = [
  { slug: 'verify-pod-bears', name: 'Verify Pod Bears', creature: 'Synthetic Bear' },
  { slug: 'verify-pod-tramplers', name: 'Verify Pod Tramplers', creature: 'Synthetic Trampler' },
  { slug: 'verify-pod-cubs', name: 'Verify Pod Cubs', creature: 'Synthetic Bear' },
];
const RUN = 'verify-pod';
const LONG_RUN = 'verify-long';

test.beforeAll(async ({ request }) => {
  test.setTimeout(120_000);
  await syncCards(request);
  for (const deck of DECKS) {
    await seedDeck(request, deck.name, `20 Synthetic Forest\n20 ${deck.creature}`);
  }
});

/** Stops a run and deletes it with its replays. */
async function removeRun(request: APIRequestContext, name: string) {
  await request.post(`/api/runs/${name}/stop`);
  for (let i = 0; i < 100; i++) {
    const res = await request.delete(`/api/runs/${name}`);
    if (res.status() !== 409) return;
    await new Promise((r) => setTimeout(r, 200));
  }
}

/** Fills the Start a run form with the three decks, one of them played by the random bot. */
async function fillRun(page: Page, name: string, games: number) {
  const form = page.getByRole('region', { name: 'Start a run' });
  for (const deck of DECKS) {
    await form.getByLabel('Add a deck').selectOption(deck.slug);
  }
  await form.getByLabel('Bot for Verify Pod Cubs').selectOption('random');
  await form.getByLabel('Seats').selectOption('3');
  await form.getByLabel('Run name').fill(name);
  await form.getByLabel('Games', { exact: true }).fill(games.toString());
  await expect(form.getByText('Every game seats these 3 decks.')).toBeVisible();
  return form;
}

test('a run: the form, its statistics, a matchup, and one of its games', async ({
  page,
  request,
}) => {
  test.setTimeout(180_000);
  await page.goto('/replays');
  const form = page.getByRole('region', { name: 'Start a run' });
  await expect(form).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'replays-screen',
    'The Replays screen: the runs, and the form to start one.',
  );

  await fillRun(page, RUN, 12);
  // The form as it looks filled in, with no field focused.
  await form.getByLabel('Games', { exact: true }).blur();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'run-form',
    'The form with three decks, one played by the random bot.',
    form,
  );
  await hoverShot(
    page,
    FEATURE,
    'remove-deck-hover',
    'The hover state of the button that takes a deck out of the run.',
    form.getByRole('button', { name: 'Remove Verify Pod Cubs' }),
  );
  const start = form.getByRole('button', { name: 'Start run' });
  await hoverShot(page, FEATURE, 'start-hover', 'The hover state of Start run.', start);
  await start.click();

  await expect(page).toHaveURL(new RegExp(`/replays\\?run=${RUN}$`));
  await expect(page.getByRole('tab', { name: 'Statistics' })).toHaveAttribute(
    'aria-selected',
    'true',
    { timeout: 120_000 },
  );
  await expect(page.locator('.browser-facts')).toContainText('12 games, 3 seats');
  const matchups = page.getByRole('region', { name: 'Matchups' });
  await expect(matchups.locator('tbody tr')).toHaveCount(3);
  // The statistics name the decks as the deck collection does, not by their slugs.
  await expect(page.getByRole('region', { name: 'Decks' })).toContainText('Verify Pod Bears');
  await expect(matchups).not.toContainText('verify-pod-bears');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'statistics',
    'The statistics of a finished run: decks, matchups, turn order.',
  );
  await page.setViewportSize({ width: 1024, height: 768 });
  await shot(page, FEATURE, 'statistics-1024', 'The statistics at 1024 by 768.');
  await page.setViewportSize({ width: 1600, height: 900 });

  const gamesOf = matchups
    .locator('tbody tr')
    .first()
    .getByRole('button', { name: /^Games of / });
  await hoverShot(
    page,
    FEATURE,
    'matchup-hover',
    'The hover state of the games of a matchup.',
    gamesOf,
  );
  await gamesOf.click();
  await expect(page).toHaveURL(/view=games/);
  const rows = page.locator('tr[data-game]');
  await expect(rows.first()).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'matchup-games', 'The games of one matchup, filtered from the run.');
  await hoverShot(
    page,
    FEATURE,
    'game-row-hover',
    'The hover state of a game in the list.',
    rows.first(),
  );

  // A game opens in the replay viewer, which steps through its decisions.
  await rows.first().click();
  const bar = page.locator('.replay-controls-bar');
  await expect(bar).toBeVisible({ timeout: 15000 });
  await expect(page.locator('.table-screen[data-seats="3"]')).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'replay-start',
    'A game of the run in the replay viewer, at its start.',
  );
  const next = page.getByRole('button', { name: 'Next decision' });
  for (let i = 0; i < 6; i++) await next.click();
  await expect(page.locator('.replay-step-info')).toContainText('Step 6 /');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'replay-stepped',
    'The replay after six decisions, with the last one named.',
  );
  await hoverShot(page, FEATURE, 'next-hover', 'The hover state of Next decision.', next, bar);

  // At the end the game over banner shows. A replay has no new game to start, so the banner
  // closes instead, with Close or Escape, to show the final board.
  await page.getByRole('button', { name: 'Last decision' }).click();
  const banner = page.locator('.game-over-banner');
  await expect(banner).toBeVisible({ timeout: 15000 });
  await expect(banner.getByRole('button', { name: 'New game' })).toHaveCount(0);
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'replay-end', 'The end of a replay: who won, and Close.');
  const close = banner.getByRole('button', { name: 'Close' });
  await hoverShot(page, FEATURE, 'replay-close-hover', 'The hover state of Close.', close, banner);
  await page.keyboard.press('Escape');
  await expect(banner).toHaveCount(0);
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'replay-final-board', 'The final board, with the banner closed.');

  await page.getByRole('button', { name: 'Back to the games' }).click();
  await expect(rows.first()).toBeVisible();
  await removeRun(request, RUN);
});

test('a long run: its progress, the run list, and stopping it', async ({ page, request }) => {
  test.setTimeout(120_000);
  await page.goto('/replays');
  const form = await fillRun(page, LONG_RUN, 1_000_000);
  await form.getByRole('button', { name: 'Start run' }).click();

  const progress = page.getByRole('status', { name: 'Run progress' });
  await expect(progress).toContainText('of 1,000,000 games');
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'run-progress', 'A run that plays: its progress.');

  await page.getByRole('button', { name: 'All runs' }).click();
  const row = page.locator(`tr[data-run="${LONG_RUN}"]`);
  await expect(row.getByText('Playing')).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'run-list-playing',
    'The run list: a run that plays has its progress and Stop.',
  );
  const stop = row.getByRole('button', { name: `Stop ${LONG_RUN}` });
  await hoverShot(page, FEATURE, 'stop-hover', 'The hover state of Stop.', stop);
  await stop.click();
  await expect(row.getByText('Stopped')).toBeVisible({ timeout: 60_000 });

  await row.getByRole('link', { name: LONG_RUN }).click();
  await expect(page.locator('.replay-notice')).toContainText(/This run was stopped after/);
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'run-stopped', 'A stopped run keeps the games it played.');

  await page.getByRole('button', { name: 'All runs' }).click();
  await hoverShot(
    page,
    FEATURE,
    'delete-run-hover',
    'The hover state of Delete in the run list.',
    row.getByRole('button', { name: `Delete ${LONG_RUN}` }),
  );
  await removeRun(request, LONG_RUN);
});

test('a run with a long name in the run list, and the link of a run that is gone', async ({
  page,
  request,
}) => {
  test.setTimeout(120_000);
  const longName = `verify-${'long-name-'.repeat(12)}end`;
  await page.goto('/replays');
  const form = await fillRun(page, longName, 2);
  await form.getByRole('button', { name: 'Start run' }).click();
  await expect(page.getByRole('tab', { name: 'Statistics' })).toBeVisible({ timeout: 60_000 });

  await page.setViewportSize({ width: 1024, height: 768 });
  await page.getByRole('button', { name: 'All runs' }).click();
  const row = page.locator(`tr[data-run="${longName}"]`);
  await expect(row).toBeVisible();
  // The name wraps, so the other columns stay in the window.
  await expect(row.getByRole('button', { name: `Delete ${longName}` })).toBeInViewport();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'run-list-long-name',
    'A long run name wraps in the run list at 1024 wide, and every column stays in view.',
    page.getByRole('table', { name: 'Runs' }),
  );
  await page.setViewportSize({ width: 1600, height: 900 });

  // The link of a deleted run says so once, with nothing else to do but go back.
  await removeRun(request, longName);
  await page.goto(`/replays?run=${longName}`);
  await expect(page.getByText(/This server has no run named/)).toBeVisible();
  await expect(page.locator('.replay-error')).toHaveCount(0);
  await expect(page.getByRole('button', { name: 'Delete run' })).toHaveCount(0);
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'run-gone', 'The link of a run that was deleted.');
});
