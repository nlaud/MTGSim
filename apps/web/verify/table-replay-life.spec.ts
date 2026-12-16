import type { Page } from '@playwright/test';
import { playReplay } from '../e2e/replay_setup';
import { expect, test } from '../e2e/fixtures';
import { seedDeck, syncCards } from '../e2e/table_helpers';
import { clip, shot } from './evidence';

const FEATURE = 'table-seats';
const RUN = 'verify-life-numbers';
const DECKS = [
  { name: 'Verify Life Bears', slug: 'verify-life-bears', creature: 'Synthetic Bear' },
  {
    name: 'Verify Life Tramplers',
    slug: 'verify-life-tramplers',
    creature: 'Synthetic Trampler',
  },
];

test.beforeAll(async ({ request, serverUrl, serverDir }) => {
  test.setTimeout(240_000);
  await syncCards(request);
  for (const deck of DECKS) {
    await seedDeck(request, deck.name, `20 Synthetic Forest\n20 ${deck.creature}`);
  }
  await playReplay(serverUrl, serverDir, request, DECKS[0]?.slug ?? '', 2, 30);
  const started = await request.post('/api/runs', {
    data: {
      name: RUN,
      decks: DECKS.map((d) => d.slug),
      bots: ['heuristic', 'heuristic'],
      players: 2,
      format: 'freeform',
      games: 6,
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

test('the replay viewer plays the life numbers only when stepping forward', async ({ page }) => {
  test.setTimeout(240_000);
  const frames: { at: number; changes: number }[] = [];
  page.on('response', (response) => {
    if (!response.url().includes('/frame')) return;
    void response
      .json()
      .then((body: { at: number; view: { lifeChanges: unknown[] } }) =>
        frames.push({ at: body.at, changes: body.view.lifeChanges.length }),
      );
  });
  await page.goto(`/replays?run=${RUN}&view=games`);
  await page.locator('tr[data-game="0"]').click();
  await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 15000 });
  await expect(page.locator('.table-screen')).toBeVisible();
  await page.locator('.table-field').click({ position: { x: 50, y: 50 } });

  await page.evaluate(() => {
    const seen: string[] = [];
    (window as unknown as { seenFloats: string[] }).seenFloats = seen;
    new MutationObserver((records) => {
      for (const record of records) {
        for (const node of record.addedNodes) {
          if (node instanceof HTMLElement && node.classList.contains('life-float')) {
            seen.push(node.innerText);
          }
        }
      }
    }).observe(document.body, { childList: true, subtree: true });
  });
  const floats = () =>
    page.evaluate(() => (window as unknown as { seenFloats: string[] }).seenFloats.slice());
  const clearFloats = () =>
    page.evaluate(() => {
      (window as unknown as { seenFloats: string[] }).seenFloats.length = 0;
    });

  let hit = -1;
  for (let step = 1; step < 400 && hit < 0; step++) {
    await page.keyboard.press('ArrowRight');
    await expect.poll(() => frames.at(-1)?.at, { timeout: 10000 }).toBe(step);
    await page.waitForTimeout(150);
    if ((frames.at(-1)?.changes ?? 0) > 0) hit = step;
  }
  expect(hit, 'a step that changes a life total').toBeGreaterThan(0);
  await expect.poll(floats, { timeout: 5000 }).not.toHaveLength(0);
  expect((await floats()).every((text) => /^[+-]\d+$/.test(text))).toBe(true);

  await clearFloats();
  await page.keyboard.press('ArrowLeft');
  await expect(stepText(page)).toHaveText((hit - 1).toString());
  await page.waitForTimeout(800);
  expect(await floats()).toEqual([]);

  await page.keyboard.press('Control+Shift+ArrowLeft');
  await page.waitForTimeout(600);
  await expect(page.locator('.life-float')).toHaveCount(0);
  expect(await floats()).toEqual([]);
  await page.locator('.replay-scrubber').click({ position: { x: 4, y: 4 } });
  await page.locator('.table-field').click({ position: { x: 50, y: 50 } });
  await expect(stepText(page)).toHaveText('0');
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'replay-back-no-numbers', 'Stepping back and jumping play no number.');

  for (let step = 1; step < hit; step++) {
    await page.keyboard.press('ArrowRight');
    await expect.poll(() => frames.at(-1)?.at, { timeout: 10000 }).toBe(step);
  }
  await page.waitForTimeout(800);
  await clearFloats();
  await clip(
    page,
    FEATURE,
    'replay-life-numbers',
    'In the replay viewer, the step that changes a life total plays the number as the live game does.',
    async () => {
      await page.keyboard.press('ArrowRight');
      await expect.poll(() => frames.at(-1)?.at, { timeout: 10000 }).toBe(hit);
      await expect.poll(floats, { timeout: 5000 }).not.toHaveLength(0);
    },
    1400,
  );
});
