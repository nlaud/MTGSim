import { expect, test } from '@playwright/test';
import {
  CARD,
  clickHandCard,
  makeTokens,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const DECK = 'R3 Damage Source Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, ['20 Synthetic Screen', '20 Synthetic Forest'].join('\n'));
});

test('a shield that names a source of damage is answered by clicking the source on the table', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [DECK, DECK], {
    needs: [CARD.screen],
  });
  await makeTokens(page, 'Synthetic Brute', opp, '1', '4', '4');
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Screen');
  await passOnce(page);
  // The opponent holds priority too, with its own instants, and passes as well.
  await takeSeat(page, opp);
  await passOnce(page);
  await takeSeat(page, me);
  // No dialog: the status line asks, and the creature on the table is the answer.
  await expect(page.locator('.pass-status')).toContainText('Choose a source of damage', {
    timeout: 10000,
  });
  const brute = page.locator('.other-seats .bf-tile.target-legal', {
    hasText: 'Synthetic Brute',
  });
  await expect(brute).toBeVisible();
  await takeScreenshot(page, 'damage-source-pick.png');
  await brute.click();
  await expect(page.locator('.pass-status')).not.toContainText('Choose a source of damage');
  await expect(page.locator('.stack-entry')).toHaveCount(0);
});
