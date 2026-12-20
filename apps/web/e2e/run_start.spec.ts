import path from 'node:path';
import type { APIRequestContext, Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { chooseDecks, openMore } from './start_form';
import { seedDeck, syncCards } from './table_helpers';

const SCREENSHOT_DIR = path.resolve(process.cwd(), 'test-results');
const DECKS = [
  { slug: 'run-pod-bears', name: 'Run Pod Bears', creature: 'Synthetic Bear' },
  { slug: 'run-pod-tramplers', name: 'Run Pod Tramplers', creature: 'Synthetic Trampler' },
  { slug: 'run-pod-cubs', name: 'Run Pod Cubs', creature: 'Synthetic Bear' },
];
const POD_RUN = 'e2e-pod';
const RENAMED_RUN = 'e2e-pod-renamed';
const STOP_RUN = 'e2e-stop';
const MIRROR_RUN = 'e2e-mirror';

const shot = async (page: Page, name: string) => {
  await page.screenshot({ path: path.join(SCREENSHOT_DIR, name) });
};

async function removeRun(request: APIRequestContext, name: string) {
  await request.post(`/api/runs/${name}/stop`);
  for (let i = 0; i < 100; i++) {
    const res = await request.delete(`/api/runs/${name}`);
    if (res.status() !== 409) return;
    await new Promise((r) => setTimeout(r, 200));
  }
}

async function fillRun(page: Page, name: string, games: number) {
  await page.getByRole('button', { name: 'New run' }).click();
  const form = page.getByRole('region', { name: 'New run' });
  await chooseDecks(
    page,
    DECKS.map((deck) => deck.name),
  );
  await form.getByLabel('Bot for Run Pod Cubs').selectOption('random');
  await form.getByLabel('Games', { exact: true }).fill(games.toString());
  await openMore(page);
  await form.getByLabel('Run name').fill(name);
  await expect(form.getByLabel('Seats')).toHaveValue('decks');
  return form;
}

test.describe('Runs started from the Replays screen', () => {
  test.beforeAll(async ({ request }) => {
    test.setTimeout(120_000);
    await syncCards(request);
    for (const deck of DECKS) {
      await seedDeck(request, deck.name, `20 Synthetic Forest\n20 ${deck.creature}`);
    }
    await removeRun(request, POD_RUN);
    await removeRun(request, RENAMED_RUN);
    await removeRun(request, STOP_RUN);
    await removeRun(request, MIRROR_RUN);
  });

  test('a three seat run plays to its statistics, filters a matchup and is deleted', async ({
    page,
  }) => {
    test.setTimeout(120_000);
    await page.goto('/replays');
    const form = await fillRun(page, POD_RUN, 12);
    await shot(page, 'run-start-01-form.png');
    await form.getByRole('button', { name: 'Start run' }).click();

    await expect(page).toHaveURL(new RegExp(`/replays\\?run=${POD_RUN}$`));
    await expect(page.getByRole('tab', { name: 'Statistics' })).toHaveAttribute(
      'aria-selected',
      'true',
      { timeout: 90_000 },
    );
    await expect(page.locator('.browser-facts')).toContainText('12 games, 3 seats');

    const wins = page.getByRole('region', { name: 'Win rates' });
    await expect(wins.locator('button.key-entry')).toHaveCount(3);
    for (const place of ['1st place', '2nd place', '3rd place']) {
      await expect(wins.getByRole('option', { name: place })).toBeAttached();
    }
    await wins.getByRole('combobox', { name: 'Place' }).selectOption({ label: '2nd place' });
    await expect(wins.locator('button.key-entry')).toHaveCount(3);
    const matchups = page.getByRole('region', { name: 'Matchups' });
    await expect(matchups.getByRole('rowheader')).toHaveCount(3);
    await expect(matchups.locator('button.matrix-tile')).toHaveCount(6);
    await expect(
      page.getByRole('region', { name: 'Turn order' }).locator('.order-segment'),
    ).toHaveCount(3);
    await shot(page, 'run-start-02-stats.png');

    const first = matchups.locator('button.matrix-tile').first();
    const pairGames = / of (\d+) games/.exec((await first.getAttribute('title')) ?? '')?.[1] ?? '';
    await first.click();
    await expect(page).toHaveURL(/view=games/);
    await expect(page.getByRole('combobox', { name: 'Against', exact: true })).not.toHaveValue('');
    await expect(page.locator('.pager-count')).toContainText(`of ${pairGames} games`);
    await expect(page.locator('tr[data-game]').first().locator('td[data-seat="2"]')).toBeVisible();

    await page.getByRole('tab', { name: 'Statistics' }).click();
    const title = page.getByTitle('Rename run');
    await title.click();
    await page.getByRole('textbox', { name: 'Run name' }).fill('trailing.');
    await page.keyboard.press('Enter');
    await expect(page.locator('.replay-error')).toContainText('Run names use letters');
    await expect(page.getByRole('heading', { name: POD_RUN, exact: true })).toBeVisible();
    await title.click();
    await page.getByRole('textbox', { name: 'Run name' }).fill(RENAMED_RUN);
    await page.keyboard.press('Enter');
    await expect(page).toHaveURL(new RegExp(`/replays\\?run=${RENAMED_RUN}&view=stats$`));
    await expect(page.getByRole('heading', { name: RENAMED_RUN, exact: true })).toBeVisible();
    await expect(page.locator('.browser-facts')).toContainText('12 games, 3 seats');
    await expect(page.locator('.replay-error')).toHaveCount(0);
    await shot(page, 'run-start-06-renamed.png');

    page.once('dialog', (dialog) => {
      expect(dialog.message()).toBe(
        `Delete the run "${RENAMED_RUN}" and its 12 replays? This cannot be undone.`,
      );
      void dialog.accept();
    });
    await page.getByRole('button', { name: 'Delete run' }).click();
    await expect(page).toHaveURL(/\/replays$/);
    await expect(page.getByRole('region', { name: 'Runs on this server' })).toBeVisible();
    await expect(page.locator(`tr[data-run="${RENAMED_RUN}"]`)).toHaveCount(0);
  });

  test('a long run can be stopped and keeps the games it played', async ({ page }) => {
    test.setTimeout(120_000);
    await page.goto('/replays');
    const form = await fillRun(page, STOP_RUN, 1_000_000);
    await form.getByRole('button', { name: 'Start run' }).click();

    const progress = page.getByRole('status', { name: 'Run progress' });
    await expect(progress).toContainText('of 1,000,000 games');
    await shot(page, 'run-start-03-progress.png');

    await page.getByRole('button', { name: 'All runs' }).click();
    const row = page.locator(`tr[data-run="${STOP_RUN}"]`);
    await expect(row.getByText('Playing')).toBeVisible();
    await expect(row.getByRole('progressbar')).toBeVisible();
    await expect(row.getByRole('button', { name: `Delete ${STOP_RUN}` })).toHaveCount(0);
    await row.getByRole('button', { name: `Stop ${STOP_RUN}` }).click();
    await expect(row.getByText('Stopped')).toBeVisible({ timeout: 60_000 });

    await row.getByRole('link', { name: STOP_RUN }).click();
    await expect(page.locator('.replay-notice')).toContainText(
      /This run was stopped after [\d,]+ of 1,000,000 games/,
    );
    await shot(page, 'run-start-04-stopped.png');

    await page.getByRole('button', { name: 'All runs' }).click();
    page.once('dialog', (dialog) => void dialog.dismiss());
    await row.getByRole('button', { name: `Delete ${STOP_RUN}` }).click();
    await expect(row).toBeVisible();
    page.once('dialog', (dialog) => void dialog.accept());
    await row.getByRole('button', { name: `Delete ${STOP_RUN}` }).click();
    await expect(row).toHaveCount(0);
  });

  test('a deck added twice plays a mirror with its own matchup row', async ({ page, request }) => {
    test.setTimeout(120_000);
    await page.goto('/replays');
    await page.getByRole('button', { name: 'New run' }).click();
    const form = page.getByRole('region', { name: 'New run' });
    const bears = DECKS[0];
    const tramplers = DECKS[1];
    if (!bears || !tramplers) throw new Error('no deck');
    await chooseDecks(page, [bears.name, bears.name, tramplers.name]);
    await expect(form.getByRole('button', { name: `Change ${bears.name} (2)` })).toBeVisible();
    await openMore(page);
    await form.getByLabel('Seats').selectOption('2');
    await form.getByLabel('Run name').fill(MIRROR_RUN);
    await form.getByLabel('Games', { exact: true }).fill('12');
    await form.getByRole('button', { name: 'Start run' }).click();

    await expect(page.getByRole('tab', { name: 'Statistics' })).toHaveAttribute(
      'aria-selected',
      'true',
      { timeout: 90_000 },
    );
    const mirror = page.locator(`button[data-matchup="${bears.slug}|${bears.slug}"]`);
    await expect(mirror).not.toHaveClass(/muted/);
    // Both seats of each of the 4 mirror games count.
    await expect(mirror).toHaveAttribute(
      'title',
      /won \d+ of 8 games with another copy of itself as an opponent/,
    );
    await shot(page, 'run-start-05-mirror.png');

    await mirror.click();
    await expect(page.locator('.pager-count')).toContainText('of 4 games');
    await removeRun(request, MIRROR_RUN);
  });
});
