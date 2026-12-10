import { expect, test } from '@playwright/test';
import {
  CARD,
  clickHandCard,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const OPENING_DECK = 'R1 Opening Hand Deck';
const COUNTERS_DECK = 'R1 Counters Deck';
const EMBLEM_DECK = 'R1 Emblem Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, OPENING_DECK, ['20 Synthetic Leyline', '20 Synthetic Herald'].join('\n'));
  await seedDeck(request, EMBLEM_DECK, ['40 Synthetic Pledge'].join('\n'));
  await seedDeck(request, COUNTERS_DECK, ['20 Synthetic Venom', '20 Synthetic Beacon'].join('\n'));
});

test('player clicks an opening-hand card on the table to begin with it on the battlefield', async ({
  page,
}) => {
  test.setTimeout(90_000);
  await page.goto('/');
  await page.locator('#seat-deck-0').selectOption({ label: `${OPENING_DECK} (40 cards)` });
  await page.locator('#seat-deck-1').selectOption({ label: `${OPENING_DECK} (40 cards)` });
  await page.getByLabel('Seed (optional)').fill('42');
  await page.getByRole('button', { name: 'Start Game' }).click();
  await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });

  // Both seats keep their hands, then the starting player gets opening-hand actions.
  for (let i = 0; i < 4; i++) {
    const keep = page.getByRole('button', { name: 'Keep', exact: true });
    const other = page.locator('.pass-switch');
    if ((await keep.count()) > 0) {
      await keep.click();
    } else if ((await other.count()) > 0) {
      await other.click();
    }
    const openingCard = page.locator('.hand .hand-card.opening-action');
    if ((await openingCard.count()) > 0) break;
    await page.waitForTimeout(150);
  }

  // Wait for the starting player's opening-hand prompt (switch to waiting seat if needed).
  for (let i = 0; i < 10; i++) {
    if ((await page.locator('.hand .hand-card.opening-action').count()) > 0) break;
    const other = page.locator('.pass-switch');
    if ((await other.count()) > 0) await other.click();
    await page.waitForTimeout(150);
  }

  const leylineInHand = page
    .locator('.hand .hand-card.opening-action[aria-label^="Synthetic Leyline"]')
    .first();
  await expect(leylineInHand).toBeVisible({ timeout: 10000 });
  await takeScreenshot(page, 'opening-hand-actions.png');

  await leylineInHand.click();
  await expect(
    page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Leyline' }).first(),
  ).toBeVisible({ timeout: 10000 });

  const done = page.getByRole('button', { name: 'Done opening-hand actions' });
  if ((await done.count()) > 0) {
    await done.click();
  }
});

test('seat headers show poison, energy and experience counter badges', async ({ page }) => {
  test.setTimeout(90_000);
  const { me, opp } = await startSandboxGame(page, [COUNTERS_DECK, COUNTERS_DECK], {
    needs: [CARD.venom, CARD.beacon],
  });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);

  // Give the opponent 5 poison counters.
  await clickHandCard(page, 'Synthetic Venom');
  await page.locator(`#seat-${opp.toString()} .who`).click();
  await passOnce(page);
  // Venom must leave the stack first: the next spell cannot be cast while it is there.
  const oppHeader = page.locator(`#seat-${opp.toString()} .who`);
  await expect(oppHeader.locator('.counter-badge.counter-poison')).toContainText('5/10', {
    timeout: 10000,
  });

  // Give the viewer 3 energy and 2 experience counters.
  await clickHandCard(page, 'Synthetic Beacon');
  await passOnce(page);

  const meHeader = page.locator(`#seat-${me.toString()} .who`);
  await expect(meHeader.locator('.counter-badge.counter-energy')).toContainText('3', {
    timeout: 10000,
  });
  await expect(meHeader.locator('.counter-badge.counter-experience')).toContainText('2', {
    timeout: 10000,
  });

  await takeScreenshot(page, 'seat-counter-badges.png');
});

test('an emblem shows in the seat command zone area', async ({ page }) => {
  test.setTimeout(90_000);
  const { me } = await startSandboxGame(page, [EMBLEM_DECK, EMBLEM_DECK], {
    needs: [CARD.pledge],
  });
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Pledge');
  await passOnce(page);

  const emblem = page.locator(`#seat-${me.toString()} .command-emblem`);
  await expect(emblem).toBeVisible({ timeout: 10000 });
  await takeScreenshot(page, 'seat-emblem.png');
});
