import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import type { SeatView } from '../src/generated/SeatView';
import {
  CARD,
  clickHandCard,
  currentView,
  passOnce,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeSeat,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'room';
const DECK = 'Verify Room Deck';

async function resolveStack(page: Page) {
  for (let i = 0; i < 6; i++) {
    const view = (await currentView(page)) as SeatView | null;
    if (!view || view.stack.length === 0) return;
    await passOnce(page);
    await page.waitForTimeout(500);
  }
}

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    ['20 Synthetic Parlor // Synthetic Vault', '20 Synthetic Plains'].join('\n'),
  );
});

test('a Room: the locked half, its hover state, and unlocking it with a click', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], { needs: [[CARD.room, 1]] });
  await takeSeat(page, me);

  // Cast the first half. The Room enters with that door unlocked and the other locked.
  await clickHandCard(page, 'Synthetic Parlor');
  const cast = page.getByRole('dialog');
  await expect(cast).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'cast-choice',
    'Casting a Room: the player picks the half to cast.',
    cast,
  );
  await cast.getByRole('radio', { name: /Synthetic Parlor/ }).click();
  await cast.getByRole('button', { name: /^Confirm/ }).click();
  const tile = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Parlor' });
  await expect(page.locator('.stack-panel')).toContainText('Synthetic Parlor');
  await resolveStack(page);
  const locked = tile.getByRole('button', { name: /^Unlock Synthetic Vault for / });
  await expect(locked).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'room-locked',
    'A Room on the battlefield: the locked right half is dark with a lock and glows, since the player can unlock it now.',
    tile,
  );
  await hoverShot(
    page,
    FEATURE,
    'room-hover-locked',
    'Hover on the locked half: it lightens and its lock grows. A click unlocks it.',
    locked,
    tile,
  );

  const lifeBefore = ((await currentView(page)) as SeatView).players[me]?.life;
  await locked.click();
  await expect(tile.locator('.bf-door.locked')).toHaveCount(0, { timeout: 10000 });
  await resolveStack(page);
  await expect
    .poll(async () => ((await currentView(page)) as SeatView).players[me]?.life)
    .not.toBe(lifeBefore);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'room-unlocked',
    'Both halves unlocked: no lock and no text over the card.',
    tile,
  );
});
