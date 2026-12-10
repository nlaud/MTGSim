import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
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

const DECK = 'F2 Exile Piles Deck';
const LIKENESS_DECK = 'F2 Likeness Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, '24 Synthetic Strongbox\n16 Synthetic Recycler');
  await seedDeck(request, LIKENESS_DECK, '20 Synthetic Likeness\n20 Synthetic Forest');
});

async function waitForMainPhase(page: Page) {
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
}

/** Waits until the triggered ability of a permanent is on the stack, then lets it resolve. */
async function resolveTrigger(page: Page, source: string) {
  const entry = page.locator('.stack-panel .stk', { hasText: source });
  await expect(entry.locator('.stk-badge-triggered')).toBeVisible({ timeout: 10000 });
  await passOnce(page);
}

test('an effect that takes a card from exile asks which face-down pile, without showing it', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [[CARD.strongbox, 2], CARD.recycler],
  });
  await waitForMainPhase(page);
  await takeSeat(page, me);

  // Each Strongbox makes one pile of two face-down cards.
  for (let pile = 0; pile < 2; pile++) {
    await clickHandCard(page, 'Synthetic Strongbox');
    await passOnce(page);
    await page.locator('.other-seats .target-legal').click();
    await resolveTrigger(page, 'Synthetic Strongbox');
    await expect(page.locator('.stack-panel .stk')).toHaveCount(0, { timeout: 10000 });
  }
  await clickHandCard(page, 'Synthetic Recycler');
  await passOnce(page);
  await expect(page.locator('.stack-panel .stk-effect')).toHaveText(
    "When Synthetic Recycler enters, put a card an opponent owns from exile into that player's graveyard.",
    { timeout: 10000 },
  );
  await takeScreenshot(page, 'stack-ability-text.png');
  await resolveTrigger(page, 'Synthetic Recycler');

  const dialog = page.getByRole('dialog', { name: 'Choose a card in exile' });
  await expect(dialog).toBeVisible({ timeout: 10000 });
  const piles = dialog.getByRole('button', { name: /^Choose Face-down pile/ });
  await expect(piles).toHaveCount(2);
  await expect(piles.first().locator('.card-choice-back')).toHaveCount(2);
  await expect(dialog).not.toContainText('Synthetic');
  await takeScreenshot(page, 'exile-pile-choice.png');

  await piles.last().click();
  await expect(dialog).toBeHidden();
  await expect(page.locator('.other-seats .zone', { hasText: 'Graveyard' })).toContainText(
    'Graveyard 1',
    { timeout: 10000 },
  );
});

test('an Aura that chooses a permanent as it enters asks for a click on the table', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [LIKENESS_DECK, LIKENESS_DECK], {
    needs: [CARD.likeness],
  });
  await makeTokens(page, 'Synthetic Squire', me, '1');
  await makeTokens(page, 'Synthetic Raider', me, '1');
  await waitForMainPhase(page);
  await takeSeat(page, me);

  const squire = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Squire' });
  const raider = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Raider' });
  await clickHandCard(page, 'Synthetic Likeness');
  await squire.click();
  await passOnce(page);

  const status = page.locator('.pass-status');
  await expect(status).toHaveText('Choose a permanent for Synthetic Likeness', { timeout: 10000 });
  await expect(page.locator('.viewer-seat-area .bf-tile.target-legal')).toHaveCount(2);
  // The choice must be made, so nothing offers to leave it.
  await expect(page.getByRole('button', { name: "Don't copy" })).toHaveCount(0);
  await takeScreenshot(page, 'aura-chooses-permanent.png');

  await raider.click();
  await expect(squire).toHaveCount(0, { timeout: 10000 });
  await expect(raider).toHaveCount(2);
  await takeScreenshot(page, 'aura-chose-permanent.png');
});
