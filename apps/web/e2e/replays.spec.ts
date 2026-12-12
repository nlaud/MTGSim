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

  await new Promise<void>((resolve, reject) => {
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
            resolve();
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
            resolve();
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

  // Settle time for decision persistence
  await new Promise((r) => setTimeout(r, 300));

  const replayRes = await request.get(`/api/games/${encodeURIComponent(gameId)}/replay`);
  expect(replayRes.ok()).toBeTruthy();
  const replayData = await replayRes.text();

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
    // The drop lands on the heading of the runs, far from the file chooser.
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

    // 1. Exactly one perspective control: top bar select must be hidden in replay mode
    await expect(page.locator('.top-bar .pov-control')).toHaveCount(0);
    await expect(page.locator('.replay-perspective-select')).toBeVisible();

    // 4. Before turn 1 (mulligans) the header shows "Mulligans" and Turn field shows 1
    await expect(page.locator('.turn-label')).toContainText('Mulligans');
    await expect(page.locator('.replay-turn-input')).toHaveValue('1');

    // 5. Decision pill says who decides (e.g. "Seat 1: Keep opening hand")
    await expect(page.locator('.replay-decision-pill')).toContainText(/Seat \d+: /);

    // 2. Full information reveals opponent hand cards face up
    await expect(page.locator('.revealed-hand-card')).toHaveCount(7);

    // 3. Clear turn marks across the track
    const marks = page.locator('.replay-turn-mark');
    await expect(marks.first()).toBeVisible();
    await expect(marks.first()).toHaveAttribute('title', 'Mulligans');
    await expect(marks.first()).toHaveClass(/active/);

    // Verify PassPriorityControl is NOT present in read-only mode
    await expect(page.locator('.pass')).toHaveCount(0);

    // Initial state screenshot
    await page.screenshot({ path: path.join(SCREENSHOT_DIR, 'replay-02-initial-step.png') });

    // Focus scrubber and verify accent focus ring screenshot
    const scrubber = page.locator('.replay-scrubber');
    await scrubber.focus();
    await page.screenshot({ path: path.join(SCREENSHOT_DIR, 'replay-10-scrubber-focus.png') });

    // Step forward with next button
    const nextBtn = page.getByRole('button', { name: 'Next decision' });
    await nextBtn.click();
    await expect(page.locator('.replay-step-info')).toContainText('Step 1 /');

    // Step to the end with last decision button
    const lastBtn = page.getByRole('button', { name: 'Last decision' });
    await lastBtn.click();
    await expect(page.locator('.replay-decision-pill')).toContainText('End of replay');

    // Step back with prev button
    const prevBtn = page.getByRole('button', { name: 'Previous decision' });
    await prevBtn.click();
    await expect(page.locator('.replay-decision-pill')).not.toContainText('End of replay');

    // Jump to beginning with first decision button
    const firstBtn = page.getByRole('button', { name: 'First decision' });
    await firstBtn.click();
    await expect(page.locator('.replay-step-info')).toContainText('Step 0 /');

    // Use range scrubber
    await scrubber.fill('5');
    await expect(page.locator('.replay-step-info')).toContainText('Step 5 /');

    await page.screenshot({ path: path.join(SCREENSHOT_DIR, 'replay-03-stepped.png') });
  });

  test('navigates timeline with keyboard shortcuts', async ({ page }) => {
    await page.goto('/replays');
    await page.locator('input[type="file"]').setInputFiles(replay2SeatPath);
    await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 10000 });

    // Blur any focused element and click outside controls so keyboard shortcuts are handled
    await page.evaluate(() => {
      const active = document.activeElement as HTMLElement | null;
      if (active) {
        active.blur();
      }
    });
    await page.locator('.table-field').click({ position: { x: 50, y: 50 } });

    // ArrowRight steps forward
    await page.keyboard.press('ArrowRight');
    await expect(page.locator('.replay-step-info')).toContainText('Step 1 /');

    // ArrowLeft steps backward
    await page.keyboard.press('ArrowLeft');
    await expect(page.locator('.replay-step-info')).toContainText('Step 0 /');

    // Shift+ArrowRight jumps to next phase
    await page.keyboard.press('Shift+ArrowRight');
    const stepTextAfterPhase = await page.locator('.replay-step-info strong').textContent();
    const stepNumPhase = parseInt(stepTextAfterPhase ?? '0', 10);
    expect(stepNumPhase).toBeGreaterThan(0);

    // Control+Shift+ArrowRight jumps to next turn
    await page.keyboard.press('Control+Shift+ArrowRight');
    const stepTextAfterTurn = await page.locator('.replay-step-info strong').textContent();
    const stepNumTurn = parseInt(stepTextAfterTurn ?? '0', 10);
    expect(stepNumTurn).toBeGreaterThan(stepNumPhase);

    // End jumps to final step
    await page.keyboard.press('End');
    await expect(page.locator('.replay-decision-pill')).toContainText('End of replay');

    // Home jumps back to step 0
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

    // Verify step has moved forward to turn 2
    const stepText = await page.locator('.replay-step-info strong').textContent();
    const stepNum = parseInt(stepText ?? '0', 10);
    expect(stepNum).toBeGreaterThan(0);
    await expect(turnInput).toHaveValue('2');
  });

  test('perspective switching toggles hidden vs visible cards', async ({ page }) => {
    await page.goto('/replays');
    await page.locator('input[type="file"]').setInputFiles(replay2SeatPath);
    await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 10000 });

    // Step forward into Turn 1 so hands are held
    const scrubber = page.locator('.replay-scrubber');
    await scrubber.fill('4');
    await expect(page.locator('.replay-step-info')).toContainText('Step 4 /');

    const perspectiveSelect = page.locator('.replay-perspective-select');

    // Full Information: all players' cards are visible (Seat 2 revealed cards shown in seat area)
    await perspectiveSelect.selectOption('full');
    await expect(page.locator('.revealed-hand-card')).toHaveCount(7);
    await page.screenshot({ path: path.join(SCREENSHOT_DIR, 'replay-04-perspective-full.png') });

    // Seat 1 view: Seat 1's hand visible at bottom dock, Seat 2's hand concealed (0 revealed hand cards)
    await perspectiveSelect.selectOption('0');
    await page.waitForTimeout(300);
    await expect(page.locator('.revealed-hand-card')).toHaveCount(0);
    await page.screenshot({ path: path.join(SCREENSHOT_DIR, 'replay-05-perspective-seat1.png') });

    // Seat 2 view: Seat 2's hand visible at bottom dock, Seat 1's hand concealed (0 revealed hand cards)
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
      // Controls bar remains single-line (height <= 52px)
      expect(box?.height).toBeLessThanOrEqual(52);

      // Verify no horizontal overflow
      const isOverflowing = await bar.evaluate((el) => el.scrollWidth > el.clientWidth);
      expect(isOverflowing).toBeFalsy();

      // Verify fixed widths on step info and pill
      const stepInfoWidth = await page.locator('.replay-step-info').evaluate((el) => {
        return window.getComputedStyle(el).width;
      });
      expect(stepInfoWidth).toBe('96px');

      const pillWidth = await page.locator('.replay-decision-pill').evaluate((el) => {
        return window.getComputedStyle(el).width;
      });
      expect(pillWidth).toBe('170px');

      // Test stepping causes no layout shift (bar height and position remain constant)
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

    // 4 seats in table screen
    await expect(page.locator('.table-screen[data-seats="4"]')).toBeVisible();

    // Perspective options have 4 seats + Full information = 5 options
    const options = page.locator('.replay-perspective-select option');
    await expect(options).toHaveCount(5);

    await page.screenshot({ path: path.join(SCREENSHOT_DIR, 'replay-07-4seat.png') });
  });

  test('take over here button launches live game from the replay step', async ({ page }) => {
    await page.goto('/replays');
    await page.locator('input[type="file"]').setInputFiles(replay2SeatPath);
    await expect(page.locator('.replay-controls-bar')).toBeVisible({ timeout: 10000 });

    // Advance to step 3
    const scrubber = page.locator('.replay-scrubber');
    await scrubber.fill('3');
    await expect(page.locator('.replay-step-info')).toContainText('Step 3 /');

    // Click "Take over here"
    const takeoverBtn = page.getByRole('button', { name: 'Take over here' });
    await takeoverBtn.click();

    // Navigates to active game screen
    await expect(page).toHaveURL(/\/\?game=/);
    await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });

    // Live controls bar should now be present (PassPriorityControl exists)
    await expect(page.locator('.pass')).toBeVisible({ timeout: 10000 });

    await page.screenshot({ path: path.join(SCREENSHOT_DIR, 'replay-08-takeover-live.png') });
  });
});
