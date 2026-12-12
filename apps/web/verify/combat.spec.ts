import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import type { KeywordId } from '../src/generated/KeywordId';
import type { TokenDef } from '../src/generated/TokenDef';
import {
  currentView,
  life,
  passButton,
  passUntil,
  seedDeck,
  sendDecision,
  startSandboxGame,
  switchPov,
  syncCards,
  takeSeat,
} from '../e2e/table_helpers';
import { clip, hoverShot, shot } from './evidence';

const FEATURE = 'combat';
const DECK = 'Verify Combat Deck';

function creature(name: string, power: number, keywords: KeywordId[] = ['haste']): TokenDef {
  return {
    name,
    cardTypes: ['creature'],
    supertypes: [],
    subtypes: [],
    colors: [],
    power,
    toughness: 3,
    keywords,
    abilities: [],
    manaCost: null,
    source: null,
  };
}

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, '40 Synthetic Plains');
});

/**
 * A game where the active seat has a hasty attacker and its opponent a full board, so the
 * charge to the defender's life total passes over the defender's cards.
 */
async function boardsReady(page: Page) {
  const seats = await startSandboxGame(page, [DECK, DECK]);
  const { me, opp } = seats;
  for (const [seat, name, qty] of [
    [me, 'Verify Raider', '1'],
    [me, 'Verify Pack', '2'],
    [opp, 'Verify Wall', '3'],
    [opp, 'Verify Sentry', '1'],
  ] as const) {
    await sendDecision(
      page,
      { action: 'createTokens', seat, definition: creature(name, 2), qty },
      true,
    );
  }
  return seats;
}

/** The viewer's Raider attacks alone. */
async function attackWithRaider(page: Page) {
  await page.locator('.viewer-seat-area .bf-tile', { hasText: 'Verify Raider' }).click();
  await page.getByRole('button', { name: /^Attack \(/ }).click();
  await expect
    .poll(async () => ((await currentView(page))?.log ?? []).join(' | '), { timeout: 10000 })
    .toContain('attacks Seat');
}

test('attacking as the attacker: choose attackers, then the charge over the board', async ({
  page,
}) => {
  test.setTimeout(180_000);
  const { me, opp } = await boardsReady(page);
  await takeSeat(page, me);
  await passUntil(page, (view) => view.step === 'declareAttackers');

  const raider = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Verify Raider' });
  await expect(raider).toHaveClass(/legal-attacker/);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'attack-choose',
    'Declare attackers: every creature that can attack is outlined.',
  );
  await hoverShot(
    page,
    FEATURE,
    'attack-hover-attacker',
    'Hover on a creature that can attack.',
    raider,
  );
  await raider.click();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'attack-picked', 'The picked attacker moves forward and glows.');
  const confirm = page.getByRole('button', { name: /^Attack \(/ });
  await hoverShot(page, FEATURE, 'attack-hover-confirm', 'Hover on the attack button.', confirm);
  await confirm.click();
  await expect
    .poll(async () => ((await currentView(page))?.log ?? []).join(' | '), { timeout: 10000 })
    .toContain('attacks Seat');

  // The defender declares no blockers, then the attacker passes into combat damage.
  await passUntil(page, (view) => view.step === 'declareBlockers');
  await switchPov(page, opp.toString());
  await page.getByRole('button', { name: 'No blockers' }).click();
  await switchPov(page, me.toString());
  await expect(passButton(page)).toBeEnabled({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await clip(
    page,
    FEATURE,
    'attack-charge-attacker-view',
    "The attacker charges up over the defender's board to its life total, in front of every card.",
    async () => {
      await passButton(page).click();
      await expect.poll(() => life(page, opp), { timeout: 10000 }).toBe('18');
    },
    1200,
  );
  await shot(page, FEATURE, 'attack-after-damage', 'After combat damage the defender is at 18.');
});

test("attacking as the defender: the charge down over the viewer's board", async ({ page }) => {
  test.setTimeout(180_000);
  const { me, opp } = await boardsReady(page);
  await switchPov(page, me.toString());
  await passUntil(page, (view) => view.step === 'declareAttackers');
  await attackWithRaider(page);

  await switchPov(page, opp.toString());
  const noBlocks = page.getByRole('button', { name: 'No blockers' });
  await expect(noBlocks).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'block-choose',
    'Declare blockers, as the defender: the attacker waits in front of its row.',
  );
  await clip(
    page,
    FEATURE,
    'attack-charge-defender-view',
    "An opponent's attacker charges down over the viewer's board to the viewer's life total, in front of every card.",
    async () => {
      await noBlocks.click();
      await expect.poll(() => life(page, opp), { timeout: 15000 }).toBe('18');
    },
    1200,
  );
});
