import type { Page } from '@playwright/test';
import { expect, test } from './fixtures';
import type { FullView } from '../src/generated/FullView';
import { openHand } from './hand';
import {
  currentView,
  enableFullControl,
  keepEveryHand,
  sendDecision,
  switchPov,
  takeTargetScreenshot,
} from './table_helpers';

const TAPPED_LAND_DECK = 'Slow Marsh Deck';
const COMMANDER_DECK = 'Bonded Pair Commander';

/** One frame of a flying card: its box on screen and its turn. */
interface Frame {
  left: number;
  top: number;
  width: number;
  height: number;
  rotate: string;
}

/**
 * Records every frame of the cards that fly from now on, until none is left, as boxes on the
 * screen. `selector` picks the flying elements. The page keeps the frames in `window.flights`.
 */
async function recordFlights(page: Page, selector: string) {
  await page.evaluate((sel) => {
    const frames: Frame[] = [];
    (window as unknown as { flights: Frame[] }).flights = frames;
    const tick = () => {
      for (const el of document.querySelectorAll<HTMLElement>(sel)) {
        const r = el.getBoundingClientRect();
        frames.push({
          left: r.left,
          top: r.top,
          width: r.width,
          height: r.height,
          rotate: getComputedStyle(el).rotate,
        });
      }
      requestAnimationFrame(tick);
    };
    requestAnimationFrame(tick);
  }, selector);
}

async function flights(page: Page): Promise<Frame[]> {
  return page.evaluate(() => (window as unknown as { flights: Frame[] }).flights);
}

test.describe('Cards fly from where they are played to where they land', () => {
  test.beforeAll(async ({ request }) => {
    await request.post('/api/cards/update');
    for (let i = 0; i < 100; i++) {
      await new Promise((r) => setTimeout(r, 500));
      const res = await request.get('/api/cards/status');
      const s = (await res.json()) as { state: string };
      if (s.state === 'ready') break;
    }
    await request.post('/api/decks', {
      data: { name: TAPPED_LAND_DECK, format: 'freeform', text: '40 Synthetic Slow Marsh' },
    });
    await request.post('/api/decks', {
      data: {
        name: COMMANDER_DECK,
        format: 'commander',
        text: [
          'Commander',
          '1 Synthetic Bonded Sol',
          '1 Synthetic Bonded Luna',
          'Deck',
          '49 Synthetic Plains',
          '49 Synthetic Swamp',
        ].join('\n'),
      },
    });
  });

  test('a land that enters tapped flies from the hand and turns onto its tapped tile', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto('/');
    for (const seat of [0, 1]) {
      await page
        .locator(`#seat-deck-${seat.toString()}`)
        .selectOption({ label: `${TAPPED_LAND_DECK} (40 cards)` });
    }
    await page.getByRole('button', { name: 'Start Game' }).click();
    await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
    await keepEveryHand(page);
    await expect
      .poll(async () => (await currentView(page))?.step, { timeout: 15000 })
      .toBe('preCombatMain');

    await recordFlights(page, '.flying-play');
    await openHand(page);
    await page.locator('.hand .hand-card.playable').first().click();

    const tile = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Slow Marsh' });
    await expect(tile).toHaveClass(/tapped/);
    await expect.poll(async () => page.locator('.flying-play').count()).toBe(0);
    const frames = await flights(page);
    // The land flies: many frames, not a jump.
    expect(frames.length).toBeGreaterThan(10);
    // It starts upright in the hand and ends turned a quarter, on the face of its tile.
    expect(frames[0]?.rotate ?? 'none').toMatch(/^(none|0deg)$/);
    const last = frames.at(-1);
    expect(parseFloat(last?.rotate ?? '0')).toBeCloseTo(90, 1);
    const face = await tile.locator('.face').boundingBox();
    expect(face).not.toBeNull();
    if (!last || !face) return;
    expect(Math.abs(last.left - face.x)).toBeLessThan(3);
    expect(Math.abs(last.top - face.y)).toBeLessThan(3);
    expect(Math.abs(last.width - face.width)).toBeLessThan(3);
    expect(Math.abs(last.height - face.height)).toBeLessThan(3);
    await takeTargetScreenshot(page, 'play-tapped-land-1280x800.png');
  });

  test('a commander cast from the command zone flies from the second hand to the stack', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await page.goto('/');
    await page.locator('#game-format').selectOption('commander');
    await page.getByRole('button', { name: '2 seats' }).click();
    for (const seat of [0, 1]) {
      await page
        .locator(`#seat-deck-${seat.toString()}`)
        .selectOption({ label: `${COMMANDER_DECK} (100 cards)` });
    }
    await page.getByLabel('Seed (optional)').fill('2');
    await page.getByRole('button', { name: 'Start Game' }).click();
    await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
    await keepEveryHand(page);
    await expect
      .poll(async () => (await currentView(page))?.step, { timeout: 15000 })
      .toBe('preCombatMain');

    // The player on turn puts two lands onto the battlefield, enough for the commander.
    const active = (await currentView(page))?.activePlayer ?? 0;
    await switchPov(page, 'sandbox');
    const view = (await currentView(page)) as FullView;
    // The deck has only lands besides its commanders, so the whole hand goes.
    const lands = view.players[active]?.hand ?? [];
    for (const land of lands) {
      await sendDecision(
        page,
        {
          action: 'moveObjects',
          fromZone: { kind: 'hand', seat: active },
          toZone: { kind: 'battlefield' },
          groupId: land.id,
          qty: land.qty,
        },
        true,
      );
    }
    await switchPov(page, active.toString());
    await enableFullControl(page, active);

    const commander = page
      .getByRole('list', { name: 'Cards you can use from other zones' })
      .getByRole('button', { name: /^Synthetic Bonded Sol.*\(click to cast spell\)$/ });
    await expect(commander).toBeVisible({ timeout: 10000 });
    await openHand(page, 'second');
    await commander.click();
    const autoPay = page.getByRole('button', { name: 'Auto pay' });
    await expect(autoPay).toBeVisible({ timeout: 10000 });
    // The cast goes on the stack once it is paid. The commander flies from where its card is
    // then: in the second hand, which folds down again once the pointer leaves it.
    await page.mouse.move(0, 0);
    await page.waitForTimeout(400);
    // While the cast waits for payment the card is no longer castable, so its label changes.
    const card = page.locator('.outside-hand .hand-card[aria-label^="Synthetic Bonded Sol"]');
    const start = await card.locator('.hand-card-face').boundingBox();
    expect(start).not.toBeNull();
    await recordFlights(page, '.flying-card');
    await autoPay.click();
    const entry = page.locator('.stack-list .stk').first();
    await expect(entry).toBeVisible({ timeout: 10000 });
    await expect.poll(async () => page.locator('.flying-card').count()).toBe(0);
    const frames = await flights(page);
    // A card flies onto the art at the front of its stack entry.
    const end = await entry.locator('img, .stk-ph').first().boundingBox();

    // The commander flies: many frames, starting on its card in the second hand and ending on
    // the art of its stack entry.
    expect(frames.length).toBeGreaterThan(10);
    const first = frames[0];
    const last = frames.at(-1);
    if (!start || !end || !first || !last) throw new Error('missing boxes');
    expect(Math.abs(first.left - start.x)).toBeLessThan(4);
    expect(Math.abs(first.top - start.y)).toBeLessThan(4);
    expect(Math.abs(last.left + last.width / 2 - (end.x + end.width / 2))).toBeLessThan(6);
    expect(Math.abs(last.top + last.height / 2 - (end.y + end.height / 2))).toBeLessThan(6);
    // Every step of the way moves a little, never a jump across the screen.
    for (let i = 1; i < frames.length; i++) {
      const a = frames[i - 1];
      const b = frames[i];
      if (!a || !b) continue;
      expect(Math.hypot(b.left - a.left, b.top - a.top)).toBeLessThan(160);
    }
    await takeTargetScreenshot(page, 'cast-commander-1280x800.png');
  });
});
