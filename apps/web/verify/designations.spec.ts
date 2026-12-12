import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  CARD,
  clickHandCard,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeSeat,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'designations';
const CROWN_DECK = 'Verify Crown Deck';
const COUNTERS_DECK = 'Verify Counters Deck';
const EMBLEM_DECK = 'Verify Emblem Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    CROWN_DECK,
    '8 Synthetic Crown\n8 Synthetic Dayfall\n8 Synthetic Nightfall\n16 Synthetic Scout',
  );
  await seedDeck(request, COUNTERS_DECK, '20 Synthetic Venom\n20 Synthetic Beacon');
  await seedDeck(request, EMBLEM_DECK, '40 Synthetic Pledge');
});

async function sitDown(page: Page, seat: number) {
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, seat);
}

test('the monarch, and day and night on the turn bar', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [CROWN_DECK, CROWN_DECK], {
    needs: [CARD.crown, CARD.dayfall, CARD.nightfall],
  });
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Crown');
  await passOnce(page);
  const crown = page.locator('.viewer-seat-area .seat-tag.monarch');
  await expect(crown).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'monarch',
    'The monarch has a crown tag in its seat header.',
    page.locator('.viewer-seat-area .who'),
  );
  await hoverShot(
    page,
    FEATURE,
    'monarch-hover',
    'The hover state of the monarch tag.',
    crown,
    page.locator('.viewer-seat-area'),
  );

  const indicator = page.locator('.second-bar .day-night');
  await clickHandCard(page, 'Synthetic Dayfall');
  await passOnce(page);
  await expect(indicator).toContainText('Day', { timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'day',
    'Once it is day, the turn bar says so.',
    page.locator('.second-bar'),
  );
  await clickHandCard(page, 'Synthetic Nightfall');
  await passOnce(page);
  await expect(indicator).toContainText('Night', { timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'night', 'And night.', page.locator('.second-bar'));
});

test('poison, energy and experience counters, and an emblem', async ({ page }) => {
  test.setTimeout(90_000);
  const { me, opp } = await startSandboxGame(page, [COUNTERS_DECK, COUNTERS_DECK], {
    needs: [CARD.venom, CARD.beacon],
  });
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Venom');
  await page.locator(`#seat-${opp.toString()} .who`).click();
  await passOnce(page);
  const oppHeader = page.locator(`#seat-${opp.toString()} .who`);
  await expect(oppHeader.locator('.counter-badge.counter-poison')).toContainText('5/10', {
    timeout: 10000,
  });
  await clickHandCard(page, 'Synthetic Beacon');
  await passOnce(page);
  const meHeader = page.locator(`#seat-${me.toString()} .who`);
  await expect(meHeader.locator('.counter-badge.counter-experience')).toContainText('2', {
    timeout: 10000,
  });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'counters',
    'Poison on the opponent, energy and experience on the viewer, as badges in the seat headers.',
  );
  await hoverShot(
    page,
    FEATURE,
    'poison-hover',
    'The hover state of the poison badge.',
    oppHeader.locator('.counter-badge.counter-poison'),
    oppHeader,
  );
});

test('an emblem in the command zone of its seat', async ({ page }) => {
  const { me } = await startSandboxGame(page, [EMBLEM_DECK, EMBLEM_DECK], { needs: [CARD.pledge] });
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Pledge');
  await passOnce(page);
  const emblem = page.locator(`#seat-${me.toString()} .command-emblem`);
  await expect(emblem).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'emblem',
    'An emblem shows in the command zone area of its seat.',
    page.locator(`#seat-${me.toString()}`),
  );
  await emblem.hover();
  await expect(page.locator('img.zoom')).toBeVisible();
  await hoverShot(
    page,
    FEATURE,
    'emblem-hover',
    'The hover state of an emblem: the zoom of the card that made it.',
    emblem,
    page.locator('.table-screen'),
  );
});
