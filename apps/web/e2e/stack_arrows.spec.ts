import { expect, test } from '@playwright/test';
import {
  CARD,
  moveCard,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const DECK = 'Stack Arrows Deck';

test.describe('Stack arrows', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(request, DECK, ['20 Synthetic Mirror Mage', '20 Synthetic Restorer'].join('\n'));
  });

  test('the source arrow ends where the target arrows start on the stack entry', async ({
    page,
  }) => {
    const { me } = await startSandboxGame(page, [DECK, DECK], {
      needs: [CARD.mirrorMage, CARD.restorer],
    });
    await moveCard(page, CARD.mirrorMage, 'hand', 'battlefield', me, '1');
    await moveCard(page, CARD.restorer, 'hand', 'battlefield', me, '1');
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);

    const mageTile = page.locator('.viewer-seat-area .bf-tile', {
      hasText: 'Synthetic Mirror Mage',
    });
    await mageTile.click();
    await page.locator('.ability-menu .ability-item.legal').first().click();
    await page
      .locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Restorer' })
      .first()
      .click();

    const entry = page.locator('.stack-panel .stk', { hasText: 'Synthetic Mirror Mage' });
    await expect(entry).toBeVisible({ timeout: 5000 });
    await entry.hover();
    const source = page.locator('.table-arrows-overlay .table-arrow-line.arrow-source');
    const target = page.locator('.table-arrows-overlay .table-arrow-line:not(.arrow-source)');
    await expect(source).toBeVisible({ timeout: 3000 });
    await expect(target).toHaveCount(1);

    const num = async (loc: typeof source, attr: string) => Number(await loc.getAttribute(attr));
    const sourceEnd = { x: await num(source, 'x2'), y: await num(source, 'y2') };
    const targetStart = { x: await num(target, 'x1'), y: await num(target, 'y1') };
    expect(sourceEnd.x).toBeCloseTo(targetStart.x, 1);
    expect(sourceEnd.y).toBeCloseTo(targetStart.y, 1);
    await takeScreenshot(page, 'stack-arrows-one-anchor.png');
  });
});
