import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  clickHandCard,
  passUntil,
  resolveWhatWasCast,
  seedDeck,
  sendDecision,
  creature,
  syncCards,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { clip, hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'phasing';
const DECK = 'Verify Phasing Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    [
      '15 Synthetic Drifting Isle',
      '15 Synthetic Hourglass',
      '15 Synthetic Rampart',
      '15 Synthetic Forest',
    ].join('\n'),
  );
});

const seat = (page: Page) => page.locator('.viewer-seat-area');

async function aimHourglass(page: Page) {
  await tile(page, 'viewer', 'Synthetic Hourglass').click();
  await expect(page.locator('.pass-status')).toHaveText(/Choose target/);
}

test('a permanent that phases out fades and is no choice until it phases in', async ({ page }) => {
  const { me } = await startScene(page, DECK, {
    hand: ['rampart'],
    battlefield: ['hourglass', 'isle'],
    creatures: ['Verify Squire'],
  });
  await sendDecision(
    page,
    { action: 'createTokens', seat: me, definition: creature('Verify Soldier', 2), qty: '3' },
    true,
  );
  const squire = tile(page, 'viewer', 'Verify Squire');
  await clickHandCard(page, 'Synthetic Rampart');
  await waitForRequest(page, 'chooseTargets');
  await squire.click();
  await resolveWhatWasCast(page);
  await expect(squire.locator('.bf-attach')).toBeVisible({ timeout: 10000 });
  await expect(
    tile(page, 'viewer', 'Synthetic Drifting Isle').locator('.kw-icon[data-keyword="phasing"]'),
  ).toBeVisible();

  await aimHourglass(page);
  await squire.click();
  await clip(
    page,
    FEATURE,
    'phase-out',
    'A creature phases out with its Aura: both fade.',
    async () => {
      await resolveWhatWasCast(page);
      await expect(squire).toHaveClass(/phased-out/);
    },
    900,
    seat(page),
  );
  await expect(squire.locator('.bf-attach')).toHaveClass(/phased-out/);
  await expect(squire).toHaveAttribute('aria-label', /phased out/);

  await aimHourglass(page);
  await tile(page, 'viewer', 'Verify Soldier').click();
  await resolveWhatWasCast(page);
  const soldiers = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Verify Soldier' });
  await expect(soldiers).toHaveCount(2);
  await expect(soldiers.and(page.locator('.phased-out'))).toHaveCount(1);
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'phased-out',
    'Phased-out permanents are faded with a badge: one token of three, and a creature with its Aura.',
  );
  await aimHourglass(page);
  await expect(tile(page, 'viewer', 'Synthetic Drifting Isle')).toHaveClass(/target-legal/);
  await expect(squire).not.toHaveClass(/target-legal/);
  await squire.click();
  await expect(page.locator('.pass-status')).toHaveText(/Choose target/);
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'phased-out-no-target',
    'A phased-out permanent does not glow as a target, and a click on it does nothing.',
  );
  await page.keyboard.press('Escape');

  const turn = await page.evaluate(() => window.__currentView?.turnNumber ?? 0);
  await passUntil(
    page,
    (view) => view.turnNumber > turn && view.activePlayer === me && view.step === 'preCombatMain',
  );
  await expect(squire).not.toHaveClass(/phased-out/);
  await expect(squire.locator('.bf-attach')).not.toHaveClass(/phased-out/);
  await expect(tile(page, 'viewer', 'Verify Soldier')).toHaveAttribute('data-qty', '3');
  await expect(tile(page, 'viewer', 'Synthetic Drifting Isle')).toHaveClass(/phased-out/);
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'phased-in',
    'On the next turn the others phase in, and the creature with phasing phases out.',
  );
  await hoverShot(
    page,
    FEATURE,
    'phased-out-hover',
    'A phased-out permanent still opens its zoom.',
    tile(page, 'viewer', 'Synthetic Drifting Isle'),
    page.locator('.table-screen'),
  );
});
