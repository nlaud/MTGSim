import { expect, test } from '@playwright/test';
import {
  CARD,
  clickHandCard,
  currentView,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';
import type { SeatView } from '../src/generated/SeatView';

const DECK = 'F1 Initiative Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  // No dungeon card in the sideboard: taking the initiative brings its own.
  await seedDeck(request, DECK, ['10 Synthetic Pathfinder', '30 Synthetic Forest'].join('\n'));
});

test('the player who takes the initiative is tagged and moves into its dungeon', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], { needs: [CARD.pathfinder] });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);
  await expect(page.locator('.seat-tag.initiative')).toHaveCount(0);

  await clickHandCard(page, 'Synthetic Pathfinder');
  // The creature resolves, then its trigger, then the venture of the initiative.
  const badge = page.locator('.viewer-seat-area .dungeon-badge');
  for (let i = 0; i < 6; i++) {
    const view = (await currentView(page)) as SeatView | null;
    if ((await badge.isVisible()) && view?.stack.length === 0) break;
    await passOnce(page);
    await page.waitForTimeout(500);
  }

  const tag = page.locator('.viewer-seat-area .seat-tag.initiative');
  await expect(tag).toContainText('Initiative', { timeout: 10000 });
  await expect(page.locator('.seat-tag.initiative')).toHaveCount(1);
  await expect(badge).toHaveAccessibleName(
    'Synthetic Undercroft, the venture marker is in Synthetic Stair',
    { timeout: 10000 },
  );
  // The preview of the cast card went with it out of the hand.
  await expect(page.locator('.zoom-wrap')).toHaveCount(0);
  await takeScreenshot(page, 'initiative-tag.png');

  await badge.click();
  const card = page.locator('.viewer-seat-area .dungeon-card');
  await expect(card.locator('.dungeon-room.current .dungeon-room-name')).toHaveText(
    'Synthetic Stair',
  );
  await takeScreenshot(page, 'initiative-dungeon.png');
});
