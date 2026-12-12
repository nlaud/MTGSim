import fs from 'node:fs';
import path from 'node:path';
import { expect, test } from './fixtures';
import type { Locator, Page } from '@playwright/test';
import { openHand } from './hand';

const SCREENSHOT_DIR = path.resolve(process.cwd(), 'test-results');
const TARGET_SCREENSHOT_DIR = path.resolve(import.meta.dirname, '../../../target/screenshots');
const VIEWPORTS = [
  { name: '1080p', width: 1920, height: 1080 },
  { name: '720p', width: 1280, height: 720 },
] as const;

async function takeScreenshot(page: Page, filename: string) {
  fs.mkdirSync(SCREENSHOT_DIR, { recursive: true });
  fs.mkdirSync(TARGET_SCREENSHOT_DIR, { recursive: true });
  await page.screenshot({ path: path.join(SCREENSHOT_DIR, filename) });
  await page.screenshot({ path: path.join(TARGET_SCREENSHOT_DIR, filename) });
}

/** Every card image on the table has loaded and is a real picture, not an empty box. */
async function expectCardImagesLoaded(page: Page) {
  await page.waitForFunction(
    () => {
      const imgs = Array.from(
        document.querySelectorAll<HTMLImageElement>('.hand-img, .bf-tile img, .zone img, img.zoom'),
      );
      return imgs.length > 0 && imgs.every((img) => img.complete && img.naturalWidth > 0);
    },
    undefined,
    { timeout: 15000 },
  );
  const flat = await page.evaluate(() => {
    const imgs = Array.from(
      document.querySelectorAll<HTMLImageElement>('.hand-img, .bf-tile img, .zone img, img.zoom'),
    );
    return imgs.filter((img) => {
      const canvas = document.createElement('canvas');
      canvas.width = 16;
      canvas.height = 16;
      const ctx = canvas.getContext('2d');
      if (!ctx) {
        return true;
      }
      ctx.drawImage(img, 0, 0, 16, 16);
      const data = ctx.getImageData(0, 0, 16, 16).data;
      return data.every((v, i) => v === data[i % 4]);
    }).length;
  });
  expect(flat).toBe(0);
}

/** The page never scrolls, all seats fit in the field and the viewer's controls stay visible. */
async function expectLayoutFits(page: Page, seats: number) {
  const viewport = page.viewportSize();
  expect(viewport).not.toBeNull();
  const scrolls = await page.evaluate(
    () =>
      document.documentElement.scrollHeight > document.documentElement.clientHeight ||
      document.documentElement.scrollWidth > document.documentElement.clientWidth,
  );
  expect(scrolls).toBe(false);

  const field = await page.locator('.table-field').boundingBox();
  expect(field).not.toBeNull();
  const seatBoxes = await page.locator('.seat').evaluateAll((els) =>
    els.map((el) => {
      const r = el.getBoundingClientRect();
      return { top: r.top, bottom: r.bottom, left: r.left, right: r.right, height: r.height };
    }),
  );
  expect(seatBoxes).toHaveLength(seats);
  for (const box of seatBoxes) {
    expect(box.height).toBeGreaterThan(40);
    expect(box.top).toBeGreaterThanOrEqual((field?.y ?? 0) - 1);
    expect(box.bottom).toBeLessThanOrEqual((field?.y ?? 0) + (field?.height ?? 0) + 1);
    expect(box.left).toBeGreaterThanOrEqual((field?.x ?? 0) - 1);
    expect(box.right).toBeLessThanOrEqual((field?.x ?? 0) + (field?.width ?? 0) + 1);
  }
  // Seats do not overlap: with three or four seats the other seats sit side by side in a row
  // above the viewer, so two seats overlap only when they share both a row band and a column.
  for (let i = 0; i < seatBoxes.length; i++) {
    for (let j = i + 1; j < seatBoxes.length; j++) {
      const a = seatBoxes[i];
      const b = seatBoxes[j];
      if (!a || !b) {
        continue;
      }
      const rowsOverlap = Math.min(a.bottom, b.bottom) - Math.max(a.top, b.top) > 1;
      const columnsOverlap = Math.min(a.right, b.right) - Math.max(a.left, b.left) > 1;
      expect(rowsOverlap && columnsOverlap, `seats ${i.toString()} and ${j.toString()}`).toBe(
        false,
      );
    }
  }

  // Count badges stay inside the battlefield, so none is cut off at the left edge.
  const badgeOverflow = await page.evaluate(() => {
    const fieldEl = document.querySelector('.table-field');
    if (!fieldEl) {
      return -1;
    }
    const fieldRect = fieldEl.getBoundingClientRect();
    return Array.from(document.querySelectorAll('.bf-tile .count, .hand-card .count')).filter(
      (el) => {
        const r = el.getBoundingClientRect();
        return r.left < fieldRect.left || r.right > fieldRect.right;
      },
    ).length;
  });
  expect(badgeOverflow).toBe(0);

  for (const locator of [
    page.getByRole('button', { name: 'Pass priority' }),
    page.locator('.viewer-seat-area'),
  ]) {
    const box = await locator.boundingBox();
    expect(box).not.toBeNull();
    expect((box?.y ?? 0) + (box?.height ?? 0)).toBeLessThanOrEqual((viewport?.height ?? 0) + 1);
  }
  // The hand shows its top over the foot of the battlefield. Folded, it covers no seat.
  const handEl = page.locator('.hand-wrapper');
  const hand = await handEl.boundingBox();
  expect(hand).not.toBeNull();
  const fieldBottom = (field?.y ?? 0) + (field?.height ?? 0);
  expect(hand?.y ?? 0).toBeLessThan(fieldBottom - 20);
  const folded = await handEl.evaluate((el) => getComputedStyle(el).transform !== 'none');
  if (folded) {
    expect(hand?.y ?? 0).toBeGreaterThanOrEqual((seatBoxes.at(-1)?.bottom ?? 0) - 1);
  }

  // An open zoom sits just left of the piles of its seat and inside the field.
  const zoom = page.locator('img.zoom');
  if ((await zoom.count()) > 0) {
    const zoomSeat = await zoom.getAttribute('data-seat');
    const zoomBox = await zoom.boundingBox();
    const zones = await page.locator(`[data-seat="${zoomSeat ?? '0'}"] .zones`).boundingBox();
    expect((zoomBox?.x ?? 0) + (zoomBox?.width ?? 0)).toBeLessThanOrEqual((zones?.x ?? 0) + 1);
    expect((zones?.x ?? 0) - ((zoomBox?.x ?? 0) + (zoomBox?.width ?? 0))).toBeLessThan(80);
    expect(zoomBox?.y ?? 0).toBeGreaterThanOrEqual((field?.y ?? 0) - 1);
    expect((zoomBox?.y ?? 0) + (zoomBox?.height ?? 0)).toBeLessThanOrEqual(
      (field?.y ?? 0) + (field?.height ?? 0) + 1,
    );
    // It never goes under the hand, open or folded.
    const handTop = await page
      .locator('.hand-wrapper')
      .evaluate((el: HTMLElement) => el.getBoundingClientRect().bottom - el.offsetHeight);
    const handNow = await page.locator('.hand-wrapper').boundingBox();
    expect((zoomBox?.y ?? 0) + (zoomBox?.height ?? 0)).toBeLessThanOrEqual(
      Math.max(handTop, handNow?.y ?? 0) + 1,
    );
  }

  // Nothing in the hand is cut off by the hand box.
  const clipped = await page.evaluate(() => {
    const hand = document.querySelector('.hand');
    if (!hand) {
      return -1;
    }
    const handRect = hand.getBoundingClientRect();
    return Array.from(hand.querySelectorAll('.hand-card, .hand-card .count')).filter((el) => {
      const r = el.getBoundingClientRect();
      return r.top < handRect.top - 1 || r.bottom > handRect.bottom + 1;
    }).length;
  });
  expect(clipped).toBe(0);
}

async function screenshotAt(page: Page, prefix: string, seats: number) {
  for (const vp of VIEWPORTS) {
    await page.setViewportSize({ width: vp.width, height: vp.height });
    await page.waitForTimeout(300);
    await expectLayoutFits(page, seats);
    await takeScreenshot(page, `${prefix}-${vp.name}.png`);
  }
  await takeScreenshot(page, `${prefix}.png`);
}

function povSelect(page: Page): Locator {
  return page.getByRole('combobox', { name: /point of view/i });
}

const DECK_NAMES = ['Alpha Deck', 'Beta Deck', 'Gamma Deck', 'Delta Deck'];

async function startGame(page: Page, seats: 2 | 3 | 4) {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Start a New Game' })).toBeVisible();
  if (seats > 2) {
    await page.getByRole('button', { name: `${seats.toString()} seats` }).click();
  }
  // The seats take the decks of this file, whatever other decks the server holds.
  for (const [s, name] of DECK_NAMES.slice(0, seats).entries()) {
    await page.locator(`#seat-deck-${s.toString()}`).selectOption({ label: `${name} (40 cards)` });
  }
  // A fixed seed keeps the deal and the decision order the same on every run.
  await page.getByLabel('Seed (optional)').fill('42');
  await page.getByRole('button', { name: 'Start Game' }).click();
  await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
  await expect(page).toHaveURL(/game=/);
}

/**
 * Every seat keeps its opening hand through the Keep button. Auto pass then carries play
 * to the first priority with an action: Seat 1's Main 1, where it can play a land.
 */
async function keepAndReachMain1(page: Page, seats: number) {
  for (let s = 0; s < seats; s++) {
    await povSelect(page).selectOption(String(s));
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
    const keep = page.getByRole('button', { name: 'Keep', exact: true });
    await expect(keep).toBeVisible();
    await keep.click();
  }
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1');
  await expect(page.locator('.viewer-seat-area .who')).toContainText('Seat 1');
}

/** Full control keeps the board still: auto pass would move play on after a land. */
async function holdPriority(page: Page) {
  const mode = page.locator('.pass-mode');
  await mode.click();
  await expect(mode).toContainText('Seat 1: Full control');
}

async function playLand(page: Page) {
  const land = page.locator('.hand-card.playable').first();
  await expect(land).toBeVisible({ timeout: 5000 });
  await openHand(page);
  await land.click();
  await expect(
    page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Plains' }),
  ).toBeVisible();
}

async function createTokens(
  page: Page,
  opts: {
    name: string;
    seat: string;
    qty: string;
    creature: boolean;
    power?: string;
    toughness?: string;
  },
) {
  await page.locator('#token-name').fill(opts.name);
  const creature = page.getByRole('checkbox', { name: 'Creature' });
  if ((await creature.isChecked()) !== opts.creature) {
    await creature.setChecked(opts.creature);
  }
  if (opts.power !== undefined) await page.locator('#token-p').fill(opts.power);
  if (opts.toughness !== undefined) await page.locator('#token-t').fill(opts.toughness);
  await page.locator('#token-seat').selectOption(opts.seat);
  await page.locator('#token-qty').fill(opts.qty);
  await page.getByRole('button', { name: 'Create tokens' }).click();
}

async function moveOneToGraveyard(page: Page) {
  await page.locator('.bf-tile', { hasText: 'Synthetic Plains' }).first().click();
  const popover = page.locator('.move-popover');
  await expect(popover).toBeVisible();
  await page.locator('#move-qty').fill('1');
  await page.locator('#move-zone').selectOption('graveyard');
  await page.locator('.btn-submit').click();
  await expect(popover).not.toBeVisible();
  await expect(page.locator('.viewer-seat-area .graveyard-zone')).toContainText('Graveyard 1');
}

test.describe('Table UI and Sandbox Tools E2E', () => {
  test.beforeAll(async ({ request }) => {
    const statusRes = await request.get('/api/cards/status');
    const status = (await statusRes.json()) as { state: string };
    if (status.state !== 'ready') {
      await request.post('/api/cards/update');
      for (let i = 0; i < 40; i++) {
        await new Promise((r) => setTimeout(r, 500));
        const res = await request.get('/api/cards/status');
        const s = (await res.json()) as { state: string };
        if (s.state === 'ready') {
          break;
        }
      }
    }
    for (const name of DECK_NAMES) {
      await request.post('/api/decks', {
        data: { name, format: 'freeform', text: '20 Synthetic Plains\n20 Synthetic Bear' },
      });
    }
    fs.mkdirSync(SCREENSHOT_DIR, { recursive: true });
  });

  test('2-seat game: hand controls, phases, hidden hands, and point of view', async ({ page }) => {
    await startGame(page, 2);

    // Mulligan controls sit next to the hand, then Keep for both seats.
    await expect(page.getByRole('button', { name: 'Mulligan' })).toBeVisible();
    await expect(page.locator('.hand-card')).not.toHaveCount(0);
    await page.getByRole('button', { name: 'Keep', exact: true }).click();

    // A seat view shows only its own hand. The other seat shows a count and no cards.
    await expect(page.locator('.other-seats .hand-card')).toHaveCount(0);
    await expect(page.locator('.other-seats .who')).toContainText('Hand 7');
    await povSelect(page).selectOption('1');
    await expect(page.locator('.viewer-seat-area .who')).toContainText('Seat 2');
    await expect(page.locator('.other-seats .who')).toContainText('Hand 7');
    await expect(page.locator('.other-seats .hand-card')).toHaveCount(0);
    await page.getByRole('button', { name: 'Keep', exact: true }).click();

    // Auto pass carries the game past every priority with nothing to do,
    // and the view follows the seat that stops: here Seat 1 with a land in Main 1.
    const pass = page.getByRole('button', { name: 'Pass priority' });
    const mode = page.locator('.pass-mode');
    await expect(mode).toContainText('Auto pass');
    await expect(page.locator('.second-bar .phase > .on')).toContainText('Main 1');
    await expect(page.locator('.viewer-seat-area .who')).toContainText('Seat 1');
    await expect(pass).toBeEnabled();
    await expect(page.locator('.second-bar .steps')).toHaveCount(0);

    // Seat 1 plays a land by clicking it. The battlefield is centered, so the land sits in
    // the middle of its lane.
    const handBefore = await page.locator('.hand-card').count();
    await playLand(page);
    const landTile = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Plains' });
    const landBox = await landTile.first().boundingBox();
    const laneBox = await page.locator('.viewer-seat-area .edge-lane').boundingBox();
    const landCenter = (landBox?.x ?? 0) + (landBox?.width ?? 0) / 2;
    const laneCenter = (laneBox?.x ?? 0) + (laneBox?.width ?? 0) / 2;
    expect(Math.abs(landCenter - laneCenter)).toBeLessThan(30);
    expect(await page.locator('.hand-card').count()).toBeLessThanOrEqual(handBefore);

    // Pass priority through a few more steps and keep the log scrolled to the end.
    await pass.click();
    const log = page.locator('.log');
    const atEnd = await log.evaluate((el) => el.scrollHeight - el.scrollTop - el.clientHeight < 2);
    expect(atEnd).toBe(true);

    await expectCardImagesLoaded(page);
    await openHand(page);
    await page.locator('.hand-card').first().click({ button: 'right' });
    await expect(page.locator('img.zoom')).toBeVisible();
    await expectCardImagesLoaded(page);
    await screenshotAt(page, 'table-2seat', 2);
  });

  test('full control is per player: Control+Shift stops that player at every priority', async ({
    page,
  }) => {
    await startGame(page, 2);
    const mode = page.locator('.pass-mode');
    const pass = page.getByRole('button', { name: 'Pass priority' });
    const status = page.locator('.pass-status');
    const viewer = page.locator('.viewer-seat-area .who');
    const step = page.locator('.second-bar .steps .now');

    // Control and Shift together turn full control on for the seat on view. Control+Shift+I does not.
    await expect(mode).toContainText('Seat 1: Auto pass');
    await page.keyboard.down('Control');
    await page.keyboard.down('Shift');
    await page.keyboard.press('I');
    await page.keyboard.up('Shift');
    await page.keyboard.up('Control');
    await expect(mode).toContainText('Seat 1: Auto pass');
    await page.keyboard.down('Control');
    await page.keyboard.down('Shift');
    await page.keyboard.up('Shift');
    await page.keyboard.up('Control');
    await expect(mode).toContainText('Seat 1: Full control');
    await expect(mode).toHaveAttribute('aria-pressed', 'true');

    // Seat 1 stops in the upkeep step even with nothing to do.
    for (let s = 0; s < 2; s++) {
      await page.getByRole('button', { name: 'Keep', exact: true }).click();
    }
    await expect(step).toContainText('Upkeep');
    await expect(viewer).toContainText('Seat 1');
    await expect(pass).toBeEnabled();

    // Seat 2 still has auto pass, so its upkeep priority passes by itself and the next
    // stop is Seat 1 again, in the draw step.
    await pass.click();
    await expect(step).toContainText('Draw');
    await expect(status).toContainText('Seat 1 has priority');
    await expect(viewer).toContainText('Seat 1');

    // Seat 2 has its own setting. Turning it on makes Seat 2 stop as well.
    await povSelect(page).selectOption('1');
    await expect(mode).toContainText('Seat 2: Auto pass');
    await mode.click();
    await expect(mode).toContainText('Seat 2: Full control');
    await povSelect(page).selectOption('0');
    await expect(mode).toContainText('Seat 1: Full control');
    await pass.click();
    await expect(status).toContainText('Seat 2 has priority');
    await expect(viewer).toContainText('Seat 2');

    // Seat 2 turns auto pass back on, and play runs on to Seat 1's Main 1.
    await mode.click();
    await expect(mode).toContainText('Seat 2: Auto pass');
    await expect(page.locator('.second-bar .phase > .on')).toContainText('Main 1');
    await expect(viewer).toContainText('Seat 1');
  });

  test('auto pass shows each phase it passes and flies the drawn card', async ({ page }) => {
    await startGame(page, 2);
    await keepAndReachMain1(page, 2);

    // Record every phase the bar shows and whether a drawn card flies.
    await page.evaluate(() => {
      const seen = { phases: [] as string[], flew: false };
      (window as unknown as { seen: typeof seen }).seen = seen;
      new MutationObserver(() => {
        const phase = document.querySelector('.second-bar .phase > .on')?.firstChild?.textContent;
        if (phase && seen.phases.at(-1) !== phase) {
          seen.phases.push(phase);
        }
        if (document.querySelector('.flying-card')) {
          seen.flew = true;
        }
      }).observe(document.body, { subtree: true, childList: true, attributes: true });
    });

    // Seat 1 plays its land. Auto pass then runs to Seat 2's Main 1, where the view follows.
    await openHand(page);
    await page.locator('.hand .hand-card.playable').first().click();
    await expect(page.locator('.viewer-seat-area .who')).toContainText('Seat 2', {
      timeout: 10000,
    });
    await expect(page.locator('.second-bar .phase > .on')).toContainText('Main 1');

    const seen = await page.evaluate(
      () => (window as unknown as { seen: { phases: string[]; flew: boolean } }).seen,
    );
    expect(seen.phases).toEqual(['Main 1', 'Combat', 'Main 2', 'Ending', 'Beginning', 'Main 1']);
    expect(seen.flew).toBe(true);
  });

  test('a land that joins a pile flies onto it, and the pile stays in place', async ({ page }) => {
    await startGame(page, 2);
    await keepAndReachMain1(page, 2);
    const viewer = page.locator('.viewer-seat-area .who');

    // Seat 1 and Seat 2 each play a land. With this seed Seat 1 has no land on its second
    // turn (turn 3), so the next stop is Seat 2's second turn (turn 4), with a land to play.
    await openHand(page);
    await page.locator('.hand .hand-card.playable').first().click();
    await expect(page.locator('.second-bar .turn-label')).toContainText('Turn 2 - Seat 2', {
      timeout: 10000,
    });
    await expect(viewer).toContainText('Seat 2');
    await openHand(page);
    await page.locator('.hand .hand-card.playable').first().click();
    await expect(page.locator('.second-bar .turn-label')).toContainText('Turn 4 - Seat 2', {
      timeout: 15000,
    });
    await expect(page.locator('.second-bar .phase > .on')).toContainText('Main 1');
    await expect(page.locator('.hand .hand-card.playable').first()).toBeVisible();

    // Seat 2's second land joins its pile. While it flies, the pile is the same element,
    // still shown, and no transition replaces the table.
    const result = await page.evaluate(async () => {
      const pile = document.querySelector('.viewer-seat-area .bf-tile');
      const land = document.querySelector<HTMLElement>('.hand .hand-card.playable');
      if (!pile || !land) {
        return 'missing';
      }
      land.click();
      for (let i = 0; i < 300; i++) {
        if (document.querySelector('.flying-play')) {
          const now = document.querySelector('.viewer-seat-area .bf-tile');
          return JSON.stringify({
            same: now === pile,
            visible: now ? getComputedStyle(now).visibility : 'none',
            label: now?.getAttribute('aria-label'),
            transition: document.documentElement.className,
          });
        }
        await new Promise((r) => setTimeout(r, 10));
      }
      return 'no flight';
    });
    expect(JSON.parse(result)).toEqual({
      same: true,
      visible: 'visible',
      label: '2 Synthetic Plains',
      transition: '',
    });
  });

  test('hand: every card shows on its own and can be dragged into a new order', async ({
    page,
  }) => {
    await startGame(page, 2);
    await keepAndReachMain1(page, 2);
    await holdPriority(page);

    const cards = page.locator('.hand .hand-card');
    const keys = () =>
      cards.evaluateAll((els) => els.map((el) => el.getAttribute('data-card-key')));
    await expect(cards).toHaveCount(7);
    await expect(page.locator('.hand .count')).toHaveCount(0);
    const before = await keys();

    // Drag the first card past the last one. A drag is not a click, so no land is played.
    await openHand(page);
    const first = await cards.first().boundingBox();
    const last = await cards.last().boundingBox();
    if (!first || !last) {
      throw new Error('hand cards have no layout');
    }
    await page.mouse.move(first.x + first.width / 2, first.y + first.height / 2);
    await page.mouse.down();
    for (let i = 1; i <= 12; i++) {
      const x = first.x + first.width / 2 + ((last.x + last.width + 20 - first.x) * i) / 12;
      await page.mouse.move(x, first.y + first.height / 2);
    }
    await page.mouse.up();
    await expect.poll(keys).toEqual([...before.slice(1), before[0]]);
    await expect(page.locator('.viewer-seat-area .bf-tile')).toHaveCount(0);

    // Playing a land removes exactly the clicked card and keeps the others in place.
    const playable = page.locator('.hand .hand-card.playable').last();
    const playedKey = await playable.getAttribute('data-card-key');
    const arranged = await keys();
    await openHand(page);
    await playable.click();
    await expect(page.locator('.viewer-seat-area .bf-tile')).toHaveCount(1);
    await expect.poll(keys).toEqual(arranged.filter((k) => k !== playedKey));

    // A card dragged out of the hand and back keeps its place and is not played.
    await openHand(page);
    const back = await cards.nth(1).boundingBox();
    if (!back) {
      throw new Error('hand card has no layout');
    }
    const order1 = await keys();
    await page.mouse.move(back.x + back.width / 2, back.y + back.height / 2);
    await page.mouse.down();
    await page.mouse.move(back.x + 40, back.y - 220, { steps: 6 });
    await expect(page.locator('.hand-drag-ghost')).toBeVisible();
    await page.keyboard.press('Escape');
    await expect(page.locator('.hand-drag-ghost')).toHaveCount(0);
    await page.mouse.up();
    await expect.poll(keys).toEqual(order1);

    // Let the land finish flying to the battlefield, and the hand finish closing up.
    await page.waitForFunction(
      () => !document.querySelector('.flying-card') && document.getAnimations().length === 0,
    );

    // Hovering at the bottom edge of a card keeps it hovered: the lift moves only the
    // face, so the card never slides out from under the pointer.
    await openHand(page);
    const edgeCard = cards.nth(2);
    const edge = await edgeCard.boundingBox();
    if (!edge) {
      throw new Error('hand card has no layout');
    }
    await page.mouse.move(edge.x + edge.width / 2, edge.y + edge.height - 2);
    for (let i = 0; i < 3; i++) {
      await page.waitForTimeout(120);
      expect(await edgeCard.evaluate((el) => el.matches(':hover'))).toBe(true);
    }

    // A fast drag back and forth over several cards ends in a clean order, with no
    // card left offset and no slide still running.
    await openHand(page);
    const sweep = await keys();
    const a = await cards.nth(1).boundingBox();
    const z = await cards.last().boundingBox();
    if (!a || !z) {
      throw new Error('hand cards have no layout');
    }
    const y = a.y + a.height / 2;
    await page.mouse.move(a.x + a.width / 2, y);
    await page.mouse.down();
    await page.mouse.move(z.x + z.width + 10, y, { steps: 3 });
    await page.mouse.move(a.x - 30, y, { steps: 3 });
    await page.mouse.move(z.x + z.width / 2 + 4, y, { steps: 2 });
    await page.mouse.up();
    const moved = sweep[1] ?? '';
    await expect.poll(keys).toEqual([...sweep.filter((k) => k !== moved), moved]);
    await page.waitForTimeout(400);
    expect(
      await cards.evaluateAll((els) =>
        els.every((el) => el.style.transform === '' && el.getAnimations().length === 0),
      ),
    ).toBe(true);

    // Alt and an arrow key move the focused card.
    const order = await keys();
    await cards.first().focus();
    await page.keyboard.press('Alt+ArrowRight');
    await expect.poll(keys).toEqual([order[1], order[0], ...order.slice(2)]);
    await expect(cards.nth(1)).toBeFocused();
  });

  test('4-seat game: every seat shows and the layout fits both viewports', async ({ page }) => {
    await startGame(page, 4);
    await keepAndReachMain1(page, 4);
    await holdPriority(page);
    await playLand(page);

    await povSelect(page).selectOption('sandbox');
    await createTokens(page, {
      name: 'Synthetic Insect',
      seat: '0',
      qty: '1000000000000',
      creature: true,
    });
    await expect(page.locator('.bf-tile .count[title="1,000,000,000,000 copies"]')).toHaveText(
      'x1T',
    );
    await moveOneToGraveyard(page);
    await createTokens(page, { name: 'Synthetic Plains', seat: '1', qty: '2', creature: false });
    await povSelect(page).selectOption('0');
    await expect(page.locator('.other-seats .bf-tile .count', { hasText: 'x2' })).toBeVisible();

    await expect(page.locator('.other-seats .seat')).toHaveCount(3);
    await expect(page.locator('.viewer-seat-area .seat')).toHaveCount(1);
    for (const name of ['Seat 1', 'Seat 2', 'Seat 3', 'Seat 4']) {
      await expect(page.locator('.seat .who b', { hasText: name })).toBeVisible();
    }

    await openHand(page);
    await page.locator('.hand-card').first().hover();
    await expect(page.locator('img.zoom')).toBeVisible();
    await expectCardImagesLoaded(page);
    await screenshotAt(page, 'table-4seat', 4);
  });

  test('Sandbox: tokens, move, life, graveyard, zoom, and rewind', async ({ page }) => {
    await startGame(page, 2);
    await keepAndReachMain1(page, 2);
    await holdPriority(page);
    await playLand(page);
    const decisionsBefore = await page.evaluate(
      () => document.querySelector('.log')?.children.length ?? 0,
    );

    await povSelect(page).selectOption('sandbox');
    await expect(page.locator('.sandbox-panel')).toBeVisible();

    // 10^12 tokens: the pile shows the grouped count and the page still answers quickly.
    await createTokens(page, {
      name: 'Synthetic Insect',
      seat: '0',
      qty: '1000000000000',
      creature: true,
    });
    const badge = page.locator('.bf-tile .count[title="1,000,000,000,000 copies"]');
    await expect(badge).toHaveText('x1T', { timeout: 5000 });
    await expect(page.locator('.log')).toContainText('1,000,000,000,000');
    // The page stays responsive with huge numbers: measure the main thread in the page,
    // not the wall clock of a Playwright call, which also waits on the test machine.
    const nextFrameMs = () =>
      page.evaluate(
        () =>
          new Promise<number>((resolve) => {
            const t0 = performance.now();
            requestAnimationFrame(() => {
              requestAnimationFrame(() => {
                resolve(performance.now() - t0);
              });
            });
          }),
      );
    expect(await nextFrameMs()).toBeLessThan(200);
    await page.locator('.viewer-seat-area .life').hover();
    expect(await nextFrameMs()).toBeLessThan(200);

    // The land goes to the graveyard through the move form next to the pile.
    await moveOneToGraveyard(page);
    await page.locator('.viewer-seat-area .graveyard-zone .pile').click();
    const list = page.getByRole('dialog', { name: /graveyard list/i });
    await expect(list).toBeVisible();
    await expect(list).toContainText('Synthetic Plains');
    await list.getByRole('button', { name: 'Close graveyard list' }).click();

    // Set a life total in place.
    await page.locator('.viewer-seat-area .life').click();
    await page.getByRole('textbox', { name: /set life/i }).fill('7');
    await page.getByRole('button', { name: 'Set', exact: true }).click();
    await expect(page.locator('.viewer-seat-area .life')).toHaveText('7');

    // The zoom of a card sits just left of that seat's piles.
    await page.locator('.viewer-seat-area .graveyard-zone .pile').hover();
    const zoom = page.locator('img.zoom');
    await expect(zoom).toBeVisible();
    const zoomBox = await zoom.boundingBox();
    const zonesBox = await page.locator('.viewer-seat-area .zones').boundingBox();
    expect(zoomBox).not.toBeNull();
    expect(zonesBox).not.toBeNull();
    expect((zoomBox?.x ?? 0) + (zoomBox?.width ?? 0)).toBeLessThanOrEqual((zonesBox?.x ?? 0) + 1);
    expect((zonesBox?.x ?? 0) - ((zoomBox?.x ?? 0) + (zoomBox?.width ?? 0))).toBeLessThan(80);
    await page.mouse.move(5, 5);
    await expect(zoom).toHaveCount(0);

    await expectCardImagesLoaded(page);
    await screenshotAt(page, 'table-sandbox', 2);

    // Rewind to the first decision: the new game is back at the opening hand.
    const gameBefore = new URL(page.url()).searchParams.get('game');
    const slider = page.getByRole('slider', { name: /rewind/i });
    await slider.focus();
    await page.keyboard.press('Home');
    await expect(page).not.toHaveURL(new RegExp(`game=${gameBefore ?? ''}$`));
    await expect(page.getByRole('button', { name: 'Keep', exact: true })).toBeVisible();
    await expect(page.locator('.bf-tile')).toHaveCount(0);
    expect(decisionsBefore).toBeGreaterThan(0);
  });

  test('3 seats: each creature attacks the player picked, and each defender blocks its own attackers', async ({
    page,
  }) => {
    test.setTimeout(120000);
    await startGame(page, 3);
    await keepAndReachMain1(page, 3);
    await povSelect(page).selectOption('sandbox');
    const token = (name: string, seat: string, power: string, toughness: string) =>
      createTokens(page, { name, seat, qty: '1', creature: true, power, toughness });
    await token('Synthetic Ogre', '0', '3', '3');
    await token('Synthetic Brute', '0', '3', '3');
    await token('Synthetic Squire', '1', '2', '1');
    await token('Synthetic Wall', '2', '0', '4');
    await povSelect(page).selectOption('0');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
    const noAttackers = page.getByRole('button', { name: 'No attackers' });
    await expect(async () => {
      if (!(await noAttackers.isVisible())) {
        await page
          .getByRole('button', { name: 'Pass priority' })
          .click({ timeout: 500 })
          .catch(() => undefined);
      }
      await expect(noAttackers).toBeVisible({ timeout: 1000 });
    }).toPass({ timeout: 30000 });

    // A creature picked up attacks the player clicked next. Both opponents can be attacked.
    const seatWho = (seat: number) => page.locator(`.seat[data-seat="${seat.toString()}"] .who`);
    const mine = (name: string) => page.locator('.viewer-seat-area .bf-tile', { hasText: name });
    await mine('Synthetic Ogre').click();
    await expect(page.locator('.who.target-legal')).toHaveCount(2);
    await seatWho(1).hover();
    await expect(page.locator('.combat-arrow.attack')).toHaveCount(1);
    await seatWho(1).click();
    await expect(page.locator('.who.target-legal')).toHaveCount(0);
    await mine('Synthetic Brute').click();
    await seatWho(2).click();
    await expect(page.locator('.combat-arrow.attack')).toHaveCount(2);
    await page.getByRole('button', { name: 'Attack (2)' }).click();

    // Seat 2 blocks only the Ogre, which attacks it, with its own Squire.
    const noBlockers = page.getByRole('button', { name: 'No blockers' });
    await expect(page.locator('.viewer-seat-area .who b')).toHaveText('Seat 2', { timeout: 15000 });
    await expect(noBlockers).toBeVisible();
    await mine('Synthetic Squire').click();
    await page.locator('.other-seats .bf-tile', { hasText: 'Synthetic Brute' }).click();
    await expect(page.getByRole('button', { name: 'No blockers' })).toBeVisible();
    await page.locator('.other-seats .bf-tile', { hasText: 'Synthetic Ogre' }).click();
    await page.getByRole('button', { name: 'Block (1)' }).click();

    // Then Seat 3 blocks the Brute with its Wall.
    await expect(page.locator('.viewer-seat-area .who b')).toHaveText('Seat 3', { timeout: 15000 });
    await mine('Synthetic Wall').click();
    await page.locator('.other-seats .bf-tile', { hasText: 'Synthetic Brute' }).click();
    await page.getByRole('button', { name: 'Block (1)' }).click();

    // The Ogre kills the Squire; the Wall holds the Brute; nobody takes damage.
    await expect(
      page.locator('.seat[data-seat="1"] .bf-tile', { hasText: 'Synthetic Squire' }),
    ).toHaveCount(0, {
      timeout: 15000,
    });
    await expect(
      page.locator('.seat[data-seat="2"] .bf-tile', { hasText: 'Synthetic Wall' }),
    ).toHaveCount(1);
    for (const seat of [1, 2]) {
      await expect(page.locator(`.seat[data-seat="${seat.toString()}"] .who .life`)).toHaveText(
        '20',
      );
    }
  });
});
