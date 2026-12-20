import fs from 'node:fs';
import path from 'node:path';
import type { APIRequestContext } from '@playwright/test';
import { expect, test } from './fixtures';
import { seedDeck, syncCards } from './table_helpers';

const SCREENSHOT_DIR = path.resolve(process.cwd(), 'test-results');

const DECK_NAME = 'Replay Test Deck';

async function createPlayedReplay(
  serverUrl: string,
  serverDir: string,
  request: APIRequestContext,
  seats: 2 | 4,
  targetDecisions: number,
): Promise<string> {
  const deckSlugs = Array(seats).fill('replay-test-deck');
  const res = await request.post('/api/games', {
    data: {
      deckSlugs,
      seed: 42,
      config:
        seats === 4
          ? { startingLife: '20', startingHandSize: 7, maxHandSize: 7, playerCount: 4 }
          : null,
    },
  });
  expect(res.ok()).toBeTruthy();
  const { gameId } = (await res.json()) as { gameId: string };

  const ws = new WebSocket(
    `ws://${new URL(serverUrl).host}/api/games/${encodeURIComponent(gameId)}/ws?view=full`,
  );

  const sent = await new Promise<number>((resolve, reject) => {
    let count = 0;
    const timeout = setTimeout(() => {
      ws.close();
      reject(
        new Error(
          `Timed out waiting for ${targetDecisions.toString()} decisions, reached ${count.toString()}`,
        ),
      );
    }, 20000);

    ws.onmessage = (event) => {
      try {
        const msg = JSON.parse(event.data as string) as {
          type: string;
          decisionRequest?: { kind: string } | null;
        };
        if (msg.type === 'fullView' && msg.decisionRequest) {
          if (count >= targetDecisions) {
            clearTimeout(timeout);
            ws.close();
            resolve(count);
            return;
          }
          const req = msg.decisionRequest;
          if (req.kind === 'mulligan') {
            count++;
            ws.send(JSON.stringify({ type: 'decision', decision: { action: 'keep' } }));
          } else if (req.kind === 'priority') {
            count++;
            ws.send(JSON.stringify({ type: 'decision', decision: { action: 'passPriority' } }));
          } else {
            clearTimeout(timeout);
            ws.close();
            resolve(count);
          }
        }
      } catch (err) {
        clearTimeout(timeout);
        ws.close();
        reject(err instanceof Error ? err : new Error(String(err)));
      }
    };

    ws.onerror = () => {
      clearTimeout(timeout);
      reject(new Error('WebSocket connection error'));
    };
  });

  const replayUrl = `/api/games/${encodeURIComponent(gameId)}/replay`;
  let replayData = '';
  await expect
    .poll(async () => {
      const replayRes = await request.get(replayUrl);
      expect(replayRes.ok()).toBeTruthy();
      replayData = await replayRes.text();
      return (JSON.parse(replayData) as { decisions: unknown[] }).decisions.length;
    })
    .toBeGreaterThanOrEqual(sent);

  fs.mkdirSync(SCREENSHOT_DIR, { recursive: true });
  const filePath = path.join(serverDir, `replay-${seats.toString()}seat.json`);
  fs.writeFileSync(filePath, replayData, 'utf-8');
  return filePath;
}

test.describe('Replay Viewer', () => {
  let replay2SeatPath: string;
  let replay4SeatPath: string;

  test.beforeAll(async ({ request, serverUrl, serverDir }) => {
    test.setTimeout(120_000);
    await syncCards(request);
    await seedDeck(request, DECK_NAME, ['20 Synthetic Plains', '20 Synthetic Bear'].join('\n'));
    replay2SeatPath = await createPlayedReplay(serverUrl, serverDir, request, 2, 24);
    replay4SeatPath = await createPlayedReplay(serverUrl, serverDir, request, 4, 16);
  });

  test('nav link in TopBar opens replay screen and shows file upload area', async ({ page }) => {
    await page.goto('/');
    const replaysLink = page.getByRole('link', { name: 'Replays' });
    await expect(replaysLink).toBeVisible();
    await replaysLink.click();

    await expect(page).toHaveURL(/\/replays/);
    await expect(page.getByRole('heading', { name: 'Open a replay file' })).toBeVisible();
    await expect(page.getByText('choose one')).toBeVisible();
    await expect(page.locator('.footer')).toBeVisible();

    await page.screenshot({ path: path.join(SCREENSHOT_DIR, 'replay-01-picker.png') });
  });

  test('a file dropped anywhere on the page opens', async ({ page }) => {
    await page.goto('/replays');
    const json = fs.readFileSync(replay2SeatPath, 'utf-8');
    const transfer = await page.evaluateHandle((text) => {
      const data = new DataTransfer();
      data.items.add(new File([text], 'replay.json', { type: 'application/json' }));
      return data;
    }, json);
    const target = page.getByRole('heading', { name: 'Runs on this server' });
    await target.dispatchEvent('dragover', { dataTransfer: transfer });
    await expect(page.locator('.replay-page.drag-active')).toBeVisible();
    await target.dispatchEvent('drop', { dataTransfer: transfer });
    await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 10000 });
  });

  test('opens 2-seat replay file, navigates with buttons and scrubber', async ({ page }) => {
    await page.goto('/replays');
    await page.locator('input[type="file"]').setInputFiles(replay2SeatPath);

    await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 10000 });
    await expect(page.locator('.replay-step-info')).toContainText('Step 0 /');
    await expect(page.locator('.table-screen')).toBeVisible();
    await expect(page.locator('.footer')).toHaveCount(0);
    const tableBox = await page.locator('.replay-table-wrap').boundingBox();
    const barBox = await page.locator('.replay-controls-bar').boundingBox();
    expect(barBox?.y).toBeGreaterThanOrEqual((tableBox?.y ?? 0) + (tableBox?.height ?? 0) - 1);

    await expect(page.locator('.top-bar .pov-control')).toHaveCount(0);
    await expect(page.locator('.replay-perspective-select')).toBeVisible();

    await expect(page.locator('.turn-label')).toContainText('Mulligans');
    await expect(page.locator('.replay-turn-input')).toHaveValue('1');

    await expect(page.locator('.replay-decision-pill')).toContainText(/Seat \d+: /);

    await expect(page.locator('.revealed-hand-card')).toHaveCount(0);

    const marks = page.locator('.replay-turn-mark');
    await expect(marks.first()).toBeVisible();
    await expect(marks.first()).toHaveClass(/active/);

    await expect(page.locator('.pass')).toHaveCount(0);

    await page.screenshot({ path: path.join(SCREENSHOT_DIR, 'replay-02-initial-step.png') });

    const scrubber = page.locator('.replay-scrubber');
    await scrubber.focus();
    await page.screenshot({ path: path.join(SCREENSHOT_DIR, 'replay-10-scrubber-focus.png') });

    const nextBtn = page.getByRole('button', { name: 'Next decision' });
    await nextBtn.click();
    await expect(page.locator('.replay-step-info')).toContainText('Step 1 /');

    const prevBtn = page.getByRole('button', { name: 'Previous decision' });
    await prevBtn.click();
    await expect(page.locator('.replay-step-info')).toContainText('Step 0 /');
    await expect(prevBtn).toBeDisabled();
    await expect(page.getByRole('button', { name: /First|Last|Back/ })).toHaveCount(0);

    await nextBtn.click({ modifiers: ['Shift'] });
    const phaseStep = parseInt(
      (await page.locator('.replay-step-info strong').textContent()) ?? '0',
      10,
    );
    expect(phaseStep).toBeGreaterThan(1);
    await nextBtn.click({ modifiers: ['Control', 'Shift'] });
    const turnStep = parseInt(
      (await page.locator('.replay-step-info strong').textContent()) ?? '0',
      10,
    );
    expect(turnStep).toBeGreaterThan(phaseStep);
    await prevBtn.click({ modifiers: ['Control', 'Shift'] });
    await prevBtn.click({ modifiers: ['Control', 'Shift'] });
    await expect(page.locator('.replay-step-info')).toContainText('Step 0 /');

    await scrubber.fill('5');
    await expect(page.locator('.replay-step-info')).toContainText('Step 5 /');

    await page.screenshot({ path: path.join(SCREENSHOT_DIR, 'replay-03-stepped.png') });
  });

  test('navigates timeline with keyboard shortcuts', async ({ page }) => {
    await page.goto('/replays');
    await page.locator('input[type="file"]').setInputFiles(replay2SeatPath);
    await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 10000 });

    await page.evaluate(() => {
      const active = document.activeElement as HTMLElement | null;
      if (active) {
        active.blur();
      }
    });
    await page.locator('.table-field').click({ position: { x: 50, y: 50 } });

    await page.keyboard.press('ArrowRight');
    await expect(page.locator('.replay-step-info')).toContainText('Step 1 /');

    await page.keyboard.press('ArrowLeft');
    await expect(page.locator('.replay-step-info')).toContainText('Step 0 /');

    await page.keyboard.press('Shift+ArrowRight');
    const stepTextAfterPhase = await page.locator('.replay-step-info strong').textContent();
    const stepNumPhase = parseInt(stepTextAfterPhase ?? '0', 10);
    expect(stepNumPhase).toBeGreaterThan(0);

    await page.keyboard.press('Control+Shift+ArrowRight');
    const stepTextAfterTurn = await page.locator('.replay-step-info strong').textContent();
    const stepNumTurn = parseInt(stepTextAfterTurn ?? '0', 10);
    expect(stepNumTurn).toBeGreaterThan(stepNumPhase);

    await page.keyboard.press('Control+Shift+ArrowLeft');
    await page.keyboard.press('Control+Shift+ArrowLeft');
    await expect(page.locator('.replay-step-info')).toContainText('Step 0 /');
    await page.keyboard.press('ArrowLeft');
    await expect(page.locator('.replay-step-info')).toContainText('Step 0 /');

    await page.keyboard.press('End');
    await page.keyboard.press('Home');
    await expect(page.locator('.replay-step-info')).toContainText('Step 0 /');
  });

  test('jumps to a specific turn via Turn number input', async ({ page }) => {
    await page.goto('/replays');
    await page.locator('input[type="file"]').setInputFiles(replay2SeatPath);
    await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 10000 });

    const turnInput = page.locator('.replay-turn-input');
    await turnInput.fill('2');
    await turnInput.press('Enter');

    const stepText = await page.locator('.replay-step-info strong').textContent();
    const stepNum = parseInt(stepText ?? '0', 10);
    expect(stepNum).toBeGreaterThan(0);
    await expect(turnInput).toHaveValue('2');
  });

  test('perspective switching toggles hidden vs visible cards', async ({ page }) => {
    await page.goto('/replays');
    await page.locator('input[type="file"]').setInputFiles(replay2SeatPath);
    await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 10000 });

    const scrubber = page.locator('.replay-scrubber');
    await scrubber.fill('4');
    await expect(page.locator('.replay-step-info')).toContainText('Step 4 /');

    const perspectiveSelect = page.locator('.replay-perspective-select');
    await expect(perspectiveSelect).toHaveValue('0');

    await perspectiveSelect.selectOption('full');
    await expect(page.locator('.revealed-hand-card')).toHaveCount(7);
    await page.screenshot({ path: path.join(SCREENSHOT_DIR, 'replay-04-perspective-full.png') });

    await perspectiveSelect.selectOption('0');
    await page.waitForTimeout(300);
    await expect(page.locator('.revealed-hand-card')).toHaveCount(0);
    await page.screenshot({ path: path.join(SCREENSHOT_DIR, 'replay-05-perspective-seat1.png') });

    await perspectiveSelect.selectOption('1');
    await page.waitForTimeout(300);
    await expect(page.locator('.revealed-hand-card')).toHaveCount(0);
    await page.screenshot({ path: path.join(SCREENSHOT_DIR, 'replay-06-perspective-seat2.png') });
  });

  test('controls bar does not wrap or overflow at 1280x720 and 1024 wide with no layout shift', async ({
    page,
  }) => {
    await page.goto('/replays');
    await page.locator('input[type="file"]').setInputFiles(replay2SeatPath);
    await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 10000 });

    for (const viewport of [
      { width: 1280, height: 720 },
      { width: 1024, height: 768 },
    ]) {
      await page.setViewportSize(viewport);
      await page.waitForTimeout(150);

      const bar = page.locator('.replay-controls-bar');
      const box = await bar.boundingBox();
      expect(box).not.toBeNull();
      expect(box?.height).toBeLessThanOrEqual(52);

      const isOverflowing = await bar.evaluate((el) => el.scrollWidth > el.clientWidth);
      expect(isOverflowing).toBeFalsy();

      const stepInfoWidth = await page.locator('.replay-step-info').evaluate((el) => {
        return window.getComputedStyle(el).width;
      });
      expect(stepInfoWidth).toBe('96px');

      const pillWidth = await page.locator('.replay-decision-pill').evaluate((el) => {
        return window.getComputedStyle(el).width;
      });
      expect(pillWidth).toBe('170px');

      const nextBtn = page.getByRole('button', { name: 'Next decision' });
      await nextBtn.click();
      const boxAfterStep = await bar.boundingBox();
      expect(boxAfterStep?.height).toBe(box?.height);
      expect(boxAfterStep?.y).toBe(box?.y);
    }

    await page.screenshot({
      path: path.join(SCREENSHOT_DIR, 'replay-09-controls-responsive.png'),
    });
  });

  test('opens 4-seat replay file with 4 player options and table layout', async ({ page }) => {
    await page.goto('/replays');
    await page.locator('input[type="file"]').setInputFiles(replay4SeatPath);
    await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 10000 });

    await expect(page.locator('.table-screen[data-seats="4"]')).toBeVisible();

    const options = page.locator('.replay-perspective-select option');
    await expect(options).toHaveCount(5);

    await page.screenshot({ path: path.join(SCREENSHOT_DIR, 'replay-07-4seat.png') });
  });

  test('take over here button launches live game from the replay step', async ({ page }) => {
    await page.goto('/replays');
    await page.locator('input[type="file"]').setInputFiles(replay2SeatPath);
    await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 10000 });

    const scrubber = page.locator('.replay-scrubber');
    await scrubber.fill('3');
    await expect(page.locator('.replay-step-info')).toContainText('Step 3 /');

    const takeoverBtn = page.getByRole('button', { name: 'Take over here' });
    await takeoverBtn.click();

    await expect(page).toHaveURL(/\/\?game=/);
    await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });

    await expect(page.locator('.pass')).toBeVisible({ timeout: 10000 });

    await page.screenshot({ path: path.join(SCREENSHOT_DIR, 'replay-08-takeover-live.png') });
  });
});
