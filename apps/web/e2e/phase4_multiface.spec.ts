import { expect, test, type Page } from '@playwright/test';
import { openHand } from './hand';
import { takeScreenshot } from './table_helpers';
import type { Decision } from '../src/generated/Decision';
import type { FullView } from '../src/generated/FullView';
import type { GroupView } from '../src/generated/GroupView';
import type { SeatView } from '../src/generated/SeatView';

declare global {
  interface Window {
    __sendDecision?: (decision: Decision, isSandbox?: boolean) => void;
    __currentView?: FullView | SeatView | null;
  }
}

function povSelect(page: Page) {
  return page.getByRole('combobox', { name: /point of view/i });
}

async function sendDecision(page: Page, decision: Decision) {
  await page.evaluate((dec) => {
    window.__sendDecision?.(dec, false);
  }, decision);
}

async function currentView(page: Page): Promise<FullView | SeatView> {
  const view = await page.evaluate(() => window.__currentView ?? null);
  if (!view) throw new Error('no current view');
  return view;
}

async function handGroup(page: Page, oracleSuffix: string): Promise<GroupView> {
  const view = await currentView(page);
  const hand = (view.players[0]?.hand ?? []) as GroupView[];
  const group = hand.find(
    (g) => g.state.kind?.kind === 'card' && g.state.kind.value.endsWith(oracleSuffix),
  );
  if (!group) throw new Error(`no card ending in ${oracleSuffix} in hand`);
  return group;
}

async function startGame(page: Page, deckName: string) {
  await page.goto('/');
  await page.getByLabel('Seat 1').selectOption({ label: `${deckName} (40 cards)` });
  await page.getByLabel('Seat 2').selectOption({ label: 'Multiface Filler (40 cards)' });
  await page.getByLabel('Seed (optional)').fill('42');
  await page.getByRole('button', { name: 'Start Game' }).click();
  await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
  await page.getByRole('button', { name: 'Keep', exact: true }).click();
  await povSelect(page).selectOption('1');
  await page.getByRole('button', { name: 'Keep', exact: true }).click();
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await povSelect(page).selectOption('0');
  await page.locator('.pass-mode').click();
  await expect(page.locator('.pass-mode')).toContainText('Seat 1: Full control');
}

/** Every image of the zoom lies inside the window, and the two faces do not overlap. */
async function expectZoomInViewport(page: Page, viewport: { width: number; height: number }) {
  const boxes = await page.locator('.zoom-wrap img.zoom').evaluateAll((els) =>
    els.map((el) => {
      const r = el.getBoundingClientRect();
      return { left: r.left, right: r.right, top: r.top, bottom: r.bottom };
    }),
  );
  expect(boxes.length).toBeGreaterThan(0);
  for (const box of boxes) {
    expect(box.left).toBeGreaterThanOrEqual(0);
    expect(box.top).toBeGreaterThanOrEqual(0);
    expect(box.right).toBeLessThanOrEqual(viewport.width);
    expect(box.bottom).toBeLessThanOrEqual(viewport.height);
  }
  for (let i = 1; i < boxes.length; i++) {
    expect(boxes[i]?.left ?? 0).toBeGreaterThanOrEqual(boxes[i - 1]?.right ?? 0);
  }
}

async function passPriority(page: Page) {
  await page.getByRole('button', { name: /pass priority/i }).click();
}

test.describe('Phase 4: multi-face cards', () => {
  test.beforeAll(async ({ request }) => {
    await request.post('/api/cards/update');
    for (let i = 0; i < 100; i++) {
      await new Promise((r) => setTimeout(r, 500));
      const res = await request.get('/api/cards/status');
      const s = (await res.json()) as { state: string };
      if (s.state === 'ready') break;
    }
    const decks: [string, string][] = [
      ['Dawn Deck', '40 Synthetic Dawn // Synthetic Dusk'],
      ['Burst Deck', '40 Synthetic Burst // Synthetic Haven'],
      ['Spark Deck', '40 Synthetic Spark // Synthetic Mend'],
      ['Multiface Filler', '40 Synthetic Forest'],
    ];
    for (const [name, text] of decks) {
      await request.post('/api/decks', { data: { name, format: 'freeform', text } });
    }
  });

  test('a transforming card shows its back face after it transforms', async ({ page }) => {
    await startGame(page, 'Dawn Deck');
    await openHand(page);
    await page.locator('.hand .hand-card[aria-label^="Synthetic Dawn"]').first().click();
    await passPriority(page);

    const tile = page.locator('.viewer-seat-area .bf-tile').first();
    await expect(tile).toContainText('Synthetic Dawn', { timeout: 5000 });
    await expect(tile.locator('img[src*="/0/art"]').first()).toBeVisible();

    await tile.click();
    const item = page.locator('.ability-menu .ability-item.legal').first();
    await expect(item).toBeVisible();
    await item.click();
    await passPriority(page);

    await expect(tile).toContainText('Synthetic Dusk', { timeout: 5000 });
    await expect(tile.locator('img[src*="/1/art"]').first()).toBeVisible();
    await expect(tile).toContainText('4/4');
  });

  test('a modal double-faced card is played as its land face', async ({ page }) => {
    await startGame(page, 'Burst Deck');
    const burst = await handGroup(page, '0038');
    await sendDecision(page, { action: 'playLand', groupId: burst.id });

    const tile = page.locator('.viewer-seat-area .bf-tile').first();
    await expect(tile).toContainText('Synthetic Haven', { timeout: 5000 });
    await expect(tile.locator('img[src*="/1/art"]').first()).toBeVisible();
  });

  test('a modal double-faced card in hand opens the face choice dialog when clicked', async ({
    page,
  }) => {
    await startGame(page, 'Burst Deck');
    await openHand(page);

    // Clicking the MDFC in hand opens the Choose face dialog offering both faces
    await page.locator('.hand .hand-card[aria-label*="Synthetic Burst"]').first().click();
    const dialog = page.getByRole('dialog', { name: /Choose face/i });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByRole('radio', { name: /Synthetic Burst/i })).toBeVisible();
    await expect(dialog.getByRole('radio', { name: /Synthetic Haven/i })).toBeVisible();

    // Select the land face and confirm
    await dialog.getByRole('radio', { name: /Synthetic Haven/i }).click();
    await dialog.getByRole('button', { name: 'Confirm' }).click();

    // The land face enters the battlefield
    const tile = page.locator('.viewer-seat-area .bf-tile').first();
    await expect(tile).toContainText('Synthetic Haven', { timeout: 5000 });
    await expect(tile.locator('img[src*="/1/art"]').first()).toBeVisible();

    // With land play already used for the turn, clicking another copy in hand casts the spell face directly
    await openHand(page);
    await page.locator('.hand .hand-card[aria-label*="Synthetic Burst"]').first().click();
    // Spell face targets any target, so the target dialog appears directly without face choice dialog
    await expect(page.getByRole('dialog', { name: /Choose face/i })).not.toBeVisible();
  });

  test('a split card is cast as the half the player chooses', async ({ page }) => {
    await startGame(page, 'Spark Deck');
    const before = await currentView(page);
    expect(before.players[0]?.life).toBe('20');
    const split = await handGroup(page, '0039');
    await sendDecision(page, { action: 'castSpell', groupId: split.id });
    const dialog = page.getByRole('dialog', { name: /Choose face/i });
    await expect(dialog).toBeVisible();
    await dialog.getByRole('radio', { name: /Synthetic Mend/i }).click();
    await dialog.getByRole('button', { name: 'Confirm' }).click();
    await expect(page.locator('.stack-panel .stk')).toBeVisible({ timeout: 5000 });
    await passPriority(page);
    await expect(page.locator('.stack-empty')).toBeVisible({ timeout: 5000 });
    const after = await currentView(page);
    expect(after.players[0]?.life).toBe('23');
    const graveyard = after.players[0]?.graveyard ?? [];
    expect(graveyard.length).toBeGreaterThan(0);
  });

  for (const viewport of [
    { width: 1280, height: 720 },
    { width: 1920, height: 1080 },
  ]) {
    test(`hovering a double-faced card shows both faces at ${viewport.width.toString()}x${viewport.height.toString()}`, async ({
      page,
    }) => {
      await page.setViewportSize(viewport);
      await startGame(page, 'Dawn Deck');
      await openHand(page);
      const zoomImages = page.locator('.zoom-wrap img.zoom');

      // In hand: the front face first, then the back face.
      await page.locator('.hand .hand-card[aria-label^="Synthetic Dawn"]').first().hover();
      await expect(zoomImages).toHaveCount(2);
      await expect(zoomImages.nth(0)).toHaveAttribute('src', /\/0\/display/);
      await expect(zoomImages.nth(1)).toHaveAttribute('src', /\/1\/display/);
      await expectZoomInViewport(page, viewport);
      await takeScreenshot(page, `zoom-both-faces-hand-${viewport.width.toString()}.png`);

      // On the battlefield: the face that is up comes first.
      await page.locator('.hand .hand-card[aria-label^="Synthetic Dawn"]').first().click();
      await passPriority(page);
      const tile = page.locator('.viewer-seat-area .bf-tile').first();
      await expect(tile).toContainText('Synthetic Dawn', { timeout: 5000 });
      await tile.hover();
      await expect(zoomImages).toHaveCount(2);
      await expect(zoomImages.nth(0)).toHaveAttribute('src', /\/0\/display/);
      await expectZoomInViewport(page, viewport);

      await tile.click();
      await page.locator('.ability-menu .ability-item.legal').first().click();
      await passPriority(page);
      await expect(tile).toContainText('Synthetic Dusk', { timeout: 5000 });
      await tile.hover();
      await expect(zoomImages).toHaveCount(2);
      await expect(zoomImages.nth(0)).toHaveAttribute('src', /\/1\/display/);
      await expect(zoomImages.nth(1)).toHaveAttribute('src', /\/0\/display/);
      await expectZoomInViewport(page, viewport);
      await takeScreenshot(page, `zoom-both-faces-battlefield-${viewport.width.toString()}.png`);
    });
  }

  test('hovering a single-faced or split card shows one image', async ({ page }) => {
    await startGame(page, 'Spark Deck');
    await openHand(page);
    await page.locator('.hand .hand-card[aria-label^="Synthetic Spark"]').first().hover();
    await expect(page.locator('.zoom-wrap img.zoom')).toHaveCount(1);
  });
});
