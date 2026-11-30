import { expect, test } from '@playwright/test';
import { openHand } from './hand';
import {
  CARD,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const DECK = 'Unsupported Cards Test Deck';

test.describe('Unsupported cards: reason text and battlefield play', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(
      request,
      DECK,
      [
        '4 Synthetic Unsupported Land',
        '4 Synthetic Not Legal Anywhere',
        '32 Synthetic Forest',
      ].join('\n'),
    );
  });

  test('deck screen and card viewer show readable why reasons, and unsupported land can be played on table', async ({
    page,
  }) => {
    // 1. Check Deck Screen
    await page.goto('/decks/unsupported-cards-test-deck');
    await expect(page.getByRole('heading', { name: DECK })).toBeVisible({ timeout: 10000 });

    const landTile = page.getByRole('button', {
      name: '4 copies of Synthetic Unsupported Land',
    });
    await expect(landTile).toBeVisible();

    // A card that stays out on purpose is not counted as not implemented
    await expect(page.locator('.grid-lab-note')).toHaveText(
      '1 of 3 not implemented, 1 not planned',
    );

    const notLegalTile = page.getByRole('button', {
      name: '4 copies of Synthetic Not Legal Anywhere',
    });
    await expect(notLegalTile).toBeVisible();

    // The deck screen shows the reason of each flag in a readable tooltip
    const landFlag = landTile.locator('.flag', { hasText: 'Not impl.' });
    await expect(landFlag).toHaveAttribute(
      'title',
      "The clause 'Whenever an opponent dances,' is not understood yet.",
    );

    // A card that no supported format allows says so on its own badge
    const notLegalFlag = notLegalTile.locator('.flag', { hasText: 'Not planned' });
    await expect(notLegalFlag).toHaveAttribute('title', 'Not legal in any supported format.');

    // 2. Check Card Viewer "Why" line for unsupported land
    await landTile.click();
    const viewer = page.locator('aside.view');
    await expect(viewer).toBeVisible();
    await expect(viewer.locator('.view-name')).toHaveText('Synthetic Unsupported Land');
    const whyLineLand = viewer.locator('.why-line');
    await expect(whyLineLand).toBeVisible();
    await expect(whyLineLand).toContainText(
      "Why: The clause 'Whenever an opponent dances,' is not understood yet.",
    );
    await takeScreenshot(page, 'unsupported-cards-deck-screen.png');

    // Check Card Viewer "Why" line for card not legal anywhere
    await notLegalTile.click();
    await expect(viewer.locator('.view-name')).toHaveText('Synthetic Not Legal Anywhere');
    const whyLineNotLegal = viewer.locator('.why-line');
    await expect(whyLineNotLegal).toBeVisible();
    await expect(viewer.locator('.flag')).toHaveText('Not planned');
    await expect(whyLineNotLegal).toContainText('Why: Not legal in any supported format.');
    await takeScreenshot(page, 'unsupported-cards-viewer.png');

    // 3. Check table play: an unsupported land can be played on the table
    const { me } = await startSandboxGame(page, [DECK, DECK], {
      needs: [CARD.unsupportedLand],
    });
    await takeSeat(page, me);
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });

    await openHand(page);
    const unsuppLandInHand = page
      .locator('.hand .hand-card[aria-label^="Synthetic Unsupported Land"]')
      .first();
    await expect(unsuppLandInHand).toBeVisible();
    await expect(unsuppLandInHand).toHaveClass(/playable/);

    // Play the unsupported land
    await unsuppLandInHand.click();

    // Verify it is on the table/battlefield
    const bfTile = page.locator('.viewer-seat-area .bf-tile', {
      hasText: 'Synthetic Unsupported Land',
    });
    await expect(bfTile).toBeVisible();
    // Move the pointer off the tile, so the screenshot shows the board without the hover zoom
    await page.mouse.move(0, 0);
    await takeScreenshot(page, 'unsupported-land-played.png');
  });
});
