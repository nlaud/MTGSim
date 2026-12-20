import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import type { TokenDef } from '../src/generated/TokenDef';
import {
  CARD,
  clickHandCard,
  currentView,
  life,
  passButton,
  passOnce,
  passUntil,
  seedDeck,
  sendDecision,
  startSandboxGame,
  switchPov,
  syncCards,
  takeSeat,
} from '../e2e/table_helpers';
import { clip, hoverShot, shot } from './evidence';

const FEATURE = 'table-seats';
const LIFE_DECK = 'Verify Life Numbers Deck';
const STACK_DECK = 'Verify Stack Hover Deck';
const COLORS_DECK = 'Verify Chosen Colors Deck';
const SPIRES = 459;

function creature(name: string, power: number): TokenDef {
  return {
    name,
    cardTypes: ['creature'],
    supertypes: [],
    subtypes: [],
    colors: [],
    power,
    toughness: 5,
    keywords: ['haste'],
    abilities: [],
    manaCost: null,
    source: null,
  };
}

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, LIFE_DECK, '40 Synthetic Plains');
  await seedDeck(request, STACK_DECK, '20 Synthetic Visionary\n20 Synthetic Screen');
  await seedDeck(request, COLORS_DECK, '20 Synthetic Spires [WB]\n20 Synthetic Chameleon');
});

async function giveTokens(page: Page, seat: number, name: string, power: number) {
  await sendDecision(
    page,
    { action: 'createTokens', seat, definition: creature(name, power), qty: '1' },
    true,
  );
  await expect(page.locator('.sandbox-panel')).toBeVisible();
}

async function toDeclareAttackers(page: Page, me: number) {
  await takeSeat(page, me);
  await passUntil(page, (view) => view.step === 'declareAttackers');
}

async function answerNoBlockers(page: Page, seat: number) {
  await switchPov(page, seat.toString());
  await page.getByRole('button', { name: 'No blockers' }).click();
}

test('a hit: the red number rises from the life total of the defender', async ({ page }) => {
  test.setTimeout(180_000);
  const { me, opp } = await startSandboxGame(page, [LIFE_DECK, LIFE_DECK]);
  await giveTokens(page, me, 'Verify Raider', 3);
  await giveTokens(page, opp, 'Verify Wall', 0);
  await toDeclareAttackers(page, me);
  await page.locator('.viewer-seat-area .bf-tile', { hasText: 'Verify Raider' }).click();
  await page.getByRole('button', { name: /^Attack \(/ }).click();
  await passUntil(page, (view) => view.step === 'declareBlockers');
  await answerNoBlockers(page, opp);
  await switchPov(page, me.toString());
  await expect(passButton(page)).toBeEnabled({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await clip(
    page,
    FEATURE,
    'life-hit',
    'One creature hits a player: a red -3 rises from the life total of the defender and fades.',
    async () => {
      await passButton(page).click();
      await expect(page.locator('.life-float.loss')).toHaveText('-3', { timeout: 10000 });
      await expect.poll(() => life(page, opp), { timeout: 10000 }).toBe('17');
    },
    1400,
  );
});

test('several hits at once: one number per source, for each defender', async ({ page }) => {
  test.setTimeout(180_000);
  const { me, opp, third } = await startSandboxGame(page, [LIFE_DECK, LIFE_DECK, LIFE_DECK]);
  for (const [name, power] of [
    ['Verify Raider', 2],
    ['Verify Brute', 3],
    ['Verify Ogre', 4],
  ] as const) {
    await giveTokens(page, me, name, power);
  }
  await giveTokens(page, opp, 'Verify Wall', 0);
  await giveTokens(page, third, 'Verify Wall', 0);
  await toDeclareAttackers(page, me);
  const seatWho = (seat: number) => page.locator(`.seat[data-seat="${seat.toString()}"] .who`);
  const mine = (name: string) => page.locator('.viewer-seat-area .bf-tile', { hasText: name });
  await mine('Verify Raider').click();
  await seatWho(opp).click();
  await mine('Verify Brute').click();
  await seatWho(opp).click();
  await mine('Verify Ogre').click();
  await seatWho(third).click();
  await page.getByRole('button', { name: 'Attack (3)' }).click();
  await passUntil(page, (view) => view.step === 'declareBlockers');
  await answerNoBlockers(page, opp);
  await expect(page.locator('.viewer-seat-area .seat')).toHaveAttribute(
    'data-seat',
    third.toString(),
    { timeout: 15000 },
  );
  await page.getByRole('button', { name: 'No blockers' }).click();
  await switchPov(page, me.toString());
  await expect(passButton(page)).toBeEnabled({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await clip(
    page,
    FEATURE,
    'life-hits',
    'Three creatures hit two players at once: each source has its own red number, staggered and offset.',
    async () => {
      await passButton(page).click();
      await expect(page.locator('.life-float.loss')).toHaveCount(3, { timeout: 10000 });
      await expect.poll(() => life(page, third), { timeout: 10000 }).toBe('16');
    },
    1400,
  );
  expect(await life(page, opp)).toBe('15');
});

test('a life gain: the green number rises from the life total', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [LIFE_DECK, LIFE_DECK]);
  const header = page.locator(`.seat[data-seat="${me.toString()}"] .who`).first();
  await page.mouse.move(5, 5);
  await clip(
    page,
    FEATURE,
    'life-gain',
    'A life gain: a green +5 rises from the life total.',
    async () => {
      await header.locator('.life.editable').click();
      await page.getByLabel(`Set life for Seat ${(me + 1).toString()}`).fill('25');
      await page.getByRole('button', { name: 'Set', exact: true }).click();
      await expect(page.locator('.life-float.gain')).toHaveText('+5', { timeout: 10000 });
      await expect.poll(() => life(page, me), { timeout: 10000 }).toBe('25');
    },
    1400,
    header,
  );
});

test('switching the seat from the menu moves the whole board as one', async ({ page }) => {
  test.setTimeout(150_000);
  const { me, opp, third } = await startSandboxGame(page, [LIFE_DECK, LIFE_DECK, LIFE_DECK]);
  for (const [seat, name] of [
    [me, 'Verify Raider'],
    [opp, 'Verify Wall'],
    [third, 'Verify Brute'],
  ] as const) {
    await giveTokens(page, seat, name, 2);
    await expect(page.locator('.bf-tile', { hasText: name })).toBeVisible();
  }
  await page.mouse.move(5, 5);
  await clip(
    page,
    FEATURE,
    'seat-switch-menu',
    'Switching the point of view from the menu: the board changes as one piece and the hand slides out and in, with no label crossing the table.',
    async () => {
      await switchPov(page, opp.toString());
      await switchPov(page, third.toString());
      await switchPov(page, me.toString());
    },
    400,
    page.locator('.table-screen'),
  );
});

test('the stack: hovering a spell or a trigger shows its card', async ({ page }) => {
  test.setTimeout(150_000);
  const { me } = await startSandboxGame(page, [STACK_DECK, STACK_DECK]);
  await takeSeat(page, me);
  await passUntil(page, (view) => view.step === 'preCombatMain');
  await clickHandCard(page, 'Synthetic Visionary');
  const spell = page.locator('.stack-panel .stk', { hasText: 'Synthetic Visionary' });
  await expect(spell).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await hoverShot(
    page,
    FEATURE,
    'stack-hover-spell',
    'Hovering a spell on the stack shows its card in the usual place.',
    spell,
    page.locator('.table-screen'),
  );
  await expect(page.locator('img.zoom')).toBeVisible();
  await passOnce(page);
  await expect(page.locator('.viewer-seat-area .seat')).not.toHaveAttribute(
    'data-seat',
    me.toString(),
  );
  await passOnce(page);
  await expect
    .poll(async () => ((await currentView(page))?.log ?? []).join(' | '), { timeout: 10000 })
    .toContain('Synthetic Visionary resolves');
  const trigger = page.locator('.stack-panel .stk').first();
  await page.mouse.move(5, 5);
  await hoverShot(
    page,
    FEATURE,
    'stack-hover-trigger',
    'Hovering a triggered ability shows the card that is its source.',
    trigger,
    page.locator('.table-screen'),
  );
  await expect(page.locator('img.zoom')).toBeVisible();
});

test('chosen and circled colors show as mana pips on the tile', async ({ page }) => {
  test.setTimeout(150_000);
  const { me, opp } = await startSandboxGame(page, [COLORS_DECK, COLORS_DECK], {
    needs: [SPIRES, CARD.chameleon],
  });
  await takeSeat(page, me);
  await passUntil(page, (view) => view.step === 'preCombatMain');
  await clickHandCard(page, 'Synthetic Spires');
  const spires = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Spires' });
  await expect(spires).toBeVisible({ timeout: 10000 });
  await clickHandCard(page, 'Synthetic Chameleon');
  await passOnce(page);
  const dialog = page.locator('.named-choice-dialog');
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'color-choice',
    'The dialog that asks for the color as the creature enters.',
  );
  await dialog.getByRole('button', { name: 'Green' }).click();
  const chameleon = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Chameleon' });
  await expect(chameleon).toBeVisible({ timeout: 10000 });
  await expect(chameleon.locator('.chosen-colors')).toHaveAttribute(
    'aria-label',
    'Chosen color: Green',
  );
  await expect(spires.locator('.chosen-colors')).toHaveAttribute(
    'aria-label',
    'Chosen colors: White and Black',
  );
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'chosen-colors',
    'A circled land and a creature that chose green: the colors show as mana pips on the tiles.',
    page.locator('.viewer-seat-area .lanes'),
  );
  await hoverShot(
    page,
    FEATURE,
    'chosen-colors-hover-land',
    'The hover state of the pips on the land: the tooltip names the circled colors.',
    spires.locator('.chosen-colors'),
    spires,
  );
  await hoverShot(
    page,
    FEATURE,
    'chosen-colors-hover-creature',
    'The hover state of the pip on the creature: the tooltip names the chosen color.',
    chameleon.locator('.chosen-colors'),
    chameleon,
  );

  await page.setViewportSize({ width: 1024, height: 768 });
  await switchPov(page, opp.toString());
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'chosen-colors-small',
    'The same tiles on the other side of the table at 1024 by 768.',
    page.locator('.other-seats .seat').first(),
  );
  await page.setViewportSize({ width: 1600, height: 900 });
  expect((await currentView(page))?.turnNumber).toBeGreaterThan(0);
});
