import { expect, test } from '@playwright/test';
import { openHand } from './hand';
import {
  CARD,
  seedDeck,
  startSandboxGame,
  switchPov,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const DECK = 'Blocked Hand Deck';
// An invented creature that costs three mana, so it cannot be cast without lands.
const WARDEN = 31;

test.describe('Hand cards that cannot be cast', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(request, DECK, ['20 Synthetic Warden', '20 Synthetic Forest'].join('\n'));
  });

  test('clicking one says why, sends no action, and works from the keyboard', async ({ page }) => {
    const { me, opp } = await startSandboxGame(page, [DECK, DECK], {
      needs: [WARDEN, [CARD.forest, 2]],
    });
    await takeSeat(page, me);
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });
    await openHand(page);
    const note = page.locator('.table-notice');
    const warden = page.locator('.hand .hand-card[aria-label^="Synthetic Warden"]').first();
    const stack = page.locator('.stack-panel .stk');

    // No mana: the click says so and nothing is cast.
    await warden.click();
    await expect(note).toHaveText('Not enough mana');
    await takeScreenshot(page, 'hand-blocked-not-enough-mana.png');
    await expect(stack).toHaveCount(0);

    // The same from the keyboard.
    await page.waitForTimeout(100);
    // Tab and back, so the page knows the keyboard is in use and Space reaches the card.
    await warden.focus();
    await page.keyboard.press('Tab');
    await page.keyboard.press('Shift+Tab');
    await expect(warden).toBeFocused();
    await page.keyboard.press('Enter');
    await expect(note).toHaveText('Not enough mana');
    await page.keyboard.press('Space');
    await expect(note).toHaveText('Not enough mana');
    await expect(stack).toHaveCount(0);

    // One land is played, and the next one says the land drop is used.
    const forests = page.locator('.hand .hand-card[aria-label^="Synthetic Forest"]');
    await forests.first().click();
    await expect(
      page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Forest' }),
    ).toBeVisible();
    await openHand(page);
    await forests.first().click();
    await expect(note).toHaveText('You already played a land this turn');
    await takeScreenshot(page, 'hand-blocked-land-played.png');

    // A seat that does not hold priority cannot cast anything either.
    await switchPov(page, opp.toString());
    await openHand(page);
    await page.locator('.hand .hand-card').first().click();
    await expect(note).toHaveText('You do not have priority');
    await expect(stack).toHaveCount(0);
  });
});
