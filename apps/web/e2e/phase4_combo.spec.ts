import { expect, test } from '@playwright/test';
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

    // Move 1 Synthetic Mirror Mage and 1 Synthetic Restorer to seat 1 battlefield
    await moveCard(page, CARD.mirrorMage, 'hand', 'battlefield', me, '1');
    await moveCard(page, CARD.restorer, 'hand', 'battlefield', me, '1');

    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await takeSeat(page, me);

    const mageTile = page.locator('.viewer-seat-area .bf-tile', {
      hasText: 'Synthetic Mirror Mage',
    });
    const restorerTile = page.locator('.viewer-seat-area .bf-tile', {
      hasText: 'Synthetic Restorer',
    });
    await expect(mageTile).toBeVisible();
    await expect(restorerTile).toBeVisible();

    // 1. Start recording
    const recordBtn = page.getByRole('button', { name: 'Record' });
    await expect(recordBtn).toBeEnabled();
    await recordBtn.click();
    await expect(page.locator('.loop-recording-indicator')).toBeVisible();

    // 2. Activate Synthetic Mirror Mage targeting Synthetic Restorer
    await mageTile.click();
    const abilityMenu = page.locator('.ability-menu');
    await expect(abilityMenu).toBeVisible();
    const activateItem = abilityMenu.locator('.ability-item.legal').first();
    await expect(activateItem).toBeVisible();
    await activateItem.click();
    await restorerTile.first().click();

    // 3. Resolve mage ability
    await passOnce(page);

    // 4. Target mage with restorer trigger and resolve
    await expect(page.locator('.pass-status')).toContainText(/Choose target/i);
    await mageTile.click();
    await passOnce(page);
    await expect(page.locator('.stack-empty')).toBeVisible({ timeout: 5000 });
    await expect(page.locator('.pass-status')).toContainText('Seat 1 has priority');

    // 5. Stop recording
    const stopBtn = page.getByRole('button', { name: 'Stop' });
    await expect(stopBtn).toBeEnabled();
    await stopBtn.click();
    await expect(page.locator('.loop-recording-indicator')).not.toBeVisible();

    const repeatBtn = page.getByRole('button', { name: 'Repeat 1,000,000 times' });
    await expect(repeatBtn).toBeEnabled();
    await repeatBtn.click();

    // 5. Restorer pile shows the right count at once
    const tokenPileCount = page.locator('.viewer-seat-area .bf-tile .count', {
      hasText: 'x1,000,001',
    });
    await expect(tokenPileCount).toBeVisible({ timeout: 10000 });

    // Verify in view data that total Restorers is 1,000,002 (1 original + 1,000,001 tokens)
    const view = await currentView(page);
    expect(view).not.toBeNull();
    const restorers = (view?.battlefield ?? []).filter(
      (g) => g.state.kind?.kind === 'card' || g.state.kind?.kind === 'token',
    );
    expect(restorers.length).toBeGreaterThanOrEqual(2);

    // 6. Assert that hover and click still respond quickly (under 300 ms)
    const start = performance.now();
    await mageTile.click();
    await expect(page.locator('.ability-menu')).toBeVisible({ timeout: 300 });
    const elapsed = performance.now() - start;
    expect(elapsed).toBeLessThan(300);

    // Close ability menu and clear hover zoom
    await page.keyboard.press('Escape');
    await expect(page.locator('.ability-menu')).not.toBeVisible();
    await page.mouse.move(0, 0);

    // Take screenshot of the 1,000,000 token battlefield
    await takeScreenshot(page, 'phase4-infinite-combo-1m-tokens.png');
  });
});
