import { expect, test } from './fixtures';
import {
  CARD,
  currentView,
  moveCard,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

import type { Page } from '@playwright/test';

async function recordLoopIteration(page: Page) {
  const mageTile = page.locator('.viewer-seat-area .bf-tile', {
    hasText: 'Synthetic Mirror Mage',
  });
  const restorerTile = page.locator('.viewer-seat-area .bf-tile', {
    hasText: 'Synthetic Restorer',
  });
  await expect(mageTile).toBeVisible();
  await expect(restorerTile).toBeVisible();

  const loopTrigger = page.getByRole('button', { name: 'Loop shortcuts' });
  await expect(loopTrigger).toBeVisible();
  await loopTrigger.hover();

  const recordBtn = page.getByRole('button', { name: 'Record' });
  await expect(recordBtn).toBeVisible();
  await expect(recordBtn).toBeEnabled();
  await recordBtn.click();
  await expect(page.locator('.loop-recording-indicator')).toBeVisible();

  await page.mouse.move(0, 0);
  await expect(page.locator('.loop-trigger-rec-dot')).toBeVisible();
  await takeScreenshot(page, 'loop-shortcuts-recording-collapsed.png');

  await mageTile.click();
  await restorerTile.first().click();

  await passOnce(page);

  await expect(page.locator('.pass-status')).toContainText(/Choose target/i);
  await mageTile.click();
  await passOnce(page);
  await expect(page.locator('.stack-empty')).toBeVisible({ timeout: 5000 });
  await expect(page.locator('.pass-status')).toContainText('Seat 1 has priority');

  await loopTrigger.hover();
  const stopBtn = page.getByRole('button', { name: 'Stop' });
  await expect(stopBtn).toBeVisible();
  await expect(stopBtn).toBeEnabled();
  await stopBtn.click();
  await expect(page.locator('.loop-recording-indicator')).not.toBeVisible();
}

const COMBO_DECK = 'Phase 4 Combo Deck';

test.describe('Phase 4: Infinite loop shortcut and responsiveness', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(
      request,
      COMBO_DECK,
      ['20 Synthetic Mirror Mage', '20 Synthetic Restorer'].join('\n'),
    );
  });

  test('records an untap loop iteration and repeats it 1,000,000 times with responsive UI', async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [COMBO_DECK, COMBO_DECK], {
      needs: [CARD.mirrorMage, CARD.restorer],
    });

    await moveCard(page, CARD.mirrorMage, 'hand', 'battlefield', me, '1');
    await moveCard(page, CARD.restorer, 'hand', 'battlefield', me, '1');

    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);

    await recordLoopIteration(page);
    const mageTile = page.locator('.viewer-seat-area .bf-tile', {
      hasText: 'Synthetic Mirror Mage',
    });

    const repeatBtn = page.getByRole('button', { name: 'Repeat 1,000,000 times' });
    await expect(repeatBtn).toBeVisible();
    await expect(repeatBtn).toBeEnabled();
    await repeatBtn.click();
    await expect(page.locator('.pass-status')).toContainText('repeats the loop 1,000,000 times');
    await page.getByLabel('Shorten to this many repeats').fill('999999');
    const fieldBox = await page.getByLabel('Shorten to this many repeats').boundingBox();
    const shortenBox = await page
      .getByRole('button', { name: 'Shorten the shortcut' })
      .boundingBox();
    const viewport = page.viewportSize();
    expect(fieldBox?.width ?? 0).toBeGreaterThanOrEqual(80);
    expect((shortenBox?.x ?? 0) + (shortenBox?.width ?? 0)).toBeLessThanOrEqual(
      viewport?.width ?? 0,
    );
    await takeScreenshot(page, 'm7-shortcut-proposal.png');
    await page.getByLabel('Shorten to this many repeats').fill('');
    await page.getByRole('button', { name: 'Accept the shortcut' }).click();

    const tokenPileCount = page.locator(
      '.viewer-seat-area .bf-tile .count[title="1,000,001 copies"]',
    );
    await expect(tokenPileCount).toBeVisible({ timeout: 10000 });
    await expect(tokenPileCount).toHaveText('x1M');

    const view = await currentView(page);
    expect(view).not.toBeNull();
    const restorers = (view?.battlefield ?? []).filter(
      (g) => g.state.kind?.kind === 'card' || g.state.kind?.kind === 'token',
    );
    expect(restorers.length).toBeGreaterThanOrEqual(2);

    await expect(page.locator('.pass-status')).toContainText('Seat 1 has priority');
    await page.waitForTimeout(1500);
    const start = performance.now();
    await mageTile.click();
    await expect(page.locator('.pass-status')).toContainText(/Choose target/i, { timeout: 300 });
    const elapsed = performance.now() - start;
    expect(elapsed).toBeLessThan(300);

    await page.mouse.move(0, 0);

    await takeScreenshot(page, 'phase4-infinite-combo-1m-tokens.png');
  });

  test('loop shortcuts collapsed and expanded states at 1280x720 and 1920x1080', async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [COMBO_DECK, COMBO_DECK]);
    await takeSeat(page, me);

    for (const [width, height] of [
      [1280, 720],
      [1920, 1080],
    ] as const) {
      await page.setViewportSize({ width, height });
      await page.waitForTimeout(300);

      const loopTrigger = page.getByRole('button', { name: 'Loop shortcuts' });
      await expect(loopTrigger).toBeVisible();

      await page.mouse.move(0, 0);
      await takeScreenshot(
        page,
        `loop-shortcuts-collapsed-${width.toString()}x${height.toString()}.png`,
      );

      await loopTrigger.hover();
      const loopPanel = page.locator('.loop-panel');
      await expect(loopPanel).toBeVisible();

      await takeScreenshot(
        page,
        `loop-shortcuts-expanded-${width.toString()}x${height.toString()}.png`,
      );

      const panelBox = await loopPanel.boundingBox();
      const gyBox = await page.locator('.viewer-seat .graveyard-zone').boundingBox();
      const libBox = await page.locator('.viewer-seat .library-zone').boundingBox();
      const handBox = await page.locator('.hand-wrapper').boundingBox();

      console.log(`[${width.toString()}x${height.toString()}] panelBox:`, panelBox);
      console.log(`[${width.toString()}x${height.toString()}] gyBox:`, gyBox);
      console.log(`[${width.toString()}x${height.toString()}] handBox:`, handBox);

      expect(panelBox).not.toBeNull();
      if (panelBox && gyBox) {
        const overlapY =
          panelBox.y < gyBox.y + gyBox.height && panelBox.y + panelBox.height > gyBox.y;
        const overlapX =
          panelBox.x < gyBox.x + gyBox.width && panelBox.x + panelBox.width > gyBox.x;
        expect(overlapX && overlapY).toBe(false);
      }
      if (panelBox && libBox) {
        const overlapY =
          panelBox.y < libBox.y + libBox.height && panelBox.y + panelBox.height > libBox.y;
        const overlapX =
          panelBox.x < libBox.x + libBox.width && panelBox.x + panelBox.width > libBox.x;
        expect(overlapX && overlapY).toBe(false);
      }
      if (panelBox && handBox) {
        const overlapX =
          panelBox.x < handBox.x + handBox.width && panelBox.x + panelBox.width > handBox.x;
        const overlapY =
          panelBox.y < handBox.y + handBox.height && panelBox.y + panelBox.height > handBox.y;
        expect(overlapX && overlapY).toBe(false);
      }

      const hasHorizontalScroll = await page.evaluate(
        () => document.documentElement.scrollWidth > document.documentElement.clientWidth,
      );
      expect(hasHorizontalScroll).toBe(false);
    }
  });
  test('another player shortens the proposed loop to a smaller number of repeats', async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [COMBO_DECK, COMBO_DECK], {
      needs: [CARD.mirrorMage, CARD.restorer],
    });
    await moveCard(page, CARD.mirrorMage, 'hand', 'battlefield', me, '1');
    await moveCard(page, CARD.restorer, 'hand', 'battlefield', me, '1');
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);
    await recordLoopIteration(page);

    await page.getByRole('button', { name: 'Loop shortcuts' }).hover();
    await page.getByRole('button', { name: 'Repeat 1,000,000 times' }).click();
    const prompt = page.locator('.shortcut-answer');
    await expect(prompt).toBeVisible();
    const shorten = page.getByRole('button', { name: 'Shorten the shortcut' });
    await expect(shorten).toBeDisabled();
    await page.getByLabel('Shorten to this many repeats').fill('3');
    await expect(shorten).toBeEnabled();
    await takeScreenshot(page, 'm7-shortcut-shorten.png');
    await shorten.click();

    await expect(page.locator('.viewer-seat-area .bf-tile .count', { hasText: 'x4' })).toBeVisible({
      timeout: 10000,
    });
    await expect(prompt).toHaveCount(0);
  });
});
