import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import type { KeywordId } from '../src/generated/KeywordId';
import type { TokenDef } from '../src/generated/TokenDef';
import {
  CARD,
  countCard,
  currentView,
  life,
  moveCard,
  passButton,
  passUntil,
  seatHeader,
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
const SCRAPPER_DECK = 'Verify Scrapper Deck';
const ARTIFACT_DECK = 'Verify Artifact Deck';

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
  await seedDeck(request, SCRAPPER_DECK, '8 Synthetic Scrapper\n32 Synthetic Plains');
  await seedDeck(
    request,
    ARTIFACT_DECK,
    '8 Synthetic Crystal\n8 Synthetic Blade\n24 Synthetic Plains',
  );
});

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

test('a combat damage trigger at 3 seats targets only what the damaged player controls', async ({
  page,
}) => {
  test.setTimeout(240_000);
  const artifacts = [CARD.crystal, CARD.blade];
  const { me, opp, third } = await startSandboxGame(
    page,
    [SCRAPPER_DECK, ARTIFACT_DECK, ARTIFACT_DECK],
    { needs: [CARD.scrapper], otherNeeds: artifacts, thirdNeeds: artifacts },
  );
  await moveCard(page, CARD.scrapper, 'hand', 'battlefield', me);
  for (const seat of [opp, third]) {
    for (const card of artifacts) await moveCard(page, card, 'hand', 'battlefield', seat);
  }
  await takeSeat(page, me);
  await passUntil(page, (view) => view.step === 'declareAttackers');
  await page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Scrapper' }).click();
  await seatHeader(page, opp).first().click();
  await page.getByRole('button', { name: /^Attack \(/ }).click();
  await expect
    .poll(async () => ((await currentView(page))?.log ?? []).join(' | '), { timeout: 10000 })
    .toContain('attacks Seat');

  await passUntil(page, (view) => view.step === 'combatDamage');
  await switchPov(page, me.toString());
  await page.waitForFunction(() => window.__activeRequest?.kind === 'chooseTargets');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'damage-trigger-targets',
    `The trigger of a creature that dealt combat damage to Seat ${(opp + 1).toString()}: only the artifacts of Seat ${(opp + 1).toString()} glow, and the prompt names that seat.`,
  );
  const legal = page.locator(`.seat[data-seat="${opp.toString()}"] .bf-tile.target-legal`);
  await expect(legal).toHaveCount(2);
  await expect(
    page.locator(`.seat[data-seat="${third.toString()}"] .bf-tile.target-legal`),
  ).toHaveCount(0);
  await hoverShot(
    page,
    FEATURE,
    'damage-trigger-target-hover',
    'Hover on an artifact the trigger can target.',
    legal.filter({ hasText: 'Synthetic Crystal' }),
  );
  await hoverShot(
    page,
    FEATURE,
    'damage-trigger-other-opponent-hover',
    `Hover on an artifact of Seat ${(third + 1).toString()}, the opponent that was not dealt damage: it is not a target.`,
    page.locator(`.seat[data-seat="${third.toString()}"] .bf-tile`, {
      hasText: 'Synthetic Crystal',
    }),
  );
  await legal.filter({ hasText: 'Synthetic Crystal' }).click();
  await expect(page.getByText('Triggered', { exact: true })).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'damage-trigger-on-stack',
    `The trigger on the stack with the card's text, and its target, the Crystal of Seat ${(opp + 1).toString()}.`,
  );
  await passUntil(page, (view) => view.stack.length === 0);
  await switchPov(page, me.toString());
  await expect
    .poll(() => countCard(page, 'battlefield', opp, CARD.crystal), { timeout: 15000 })
    .toBe(0);
  expect(await countCard(page, 'battlefield', third, CARD.crystal)).toBe(1);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'damage-trigger-resolved',
    `The Crystal of Seat ${(opp + 1).toString()} is back in its hand, and Seat ${(third + 1).toString()} keeps both artifacts.`,
  );
});
