import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import type { KeywordAbility } from '../src/generated/KeywordAbility';
import type { TokenDef } from '../src/generated/TokenDef';
import {
  CARD,
  clickHandCard,
  creature,
  keepEveryHand,
  moveCard,
  passUntil,
  passUntilRequest,
  resolveWhatWasCast,
  seatHeader,
  seedDeck,
  sendDecision,
  startSandboxGame,
  startSeatsGame,
  switchPov,
  syncCards,
  takeSeat,
  tile,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { castAndResolve, pointerAway, startScene } from './scene';

const FEATURE = 'keyword-abilities';
const GRID_DECK = 'Verify Keyword Deck';
const PROTECTION_DECK = 'Verify Protection Deck';
const WARD_DECK = 'Verify Ward Deck';
const UPKEEP_DECK = 'Verify Upkeep Deck';
const PLAYER_DECK = 'Verify Player Keyword Deck';

const withKeywords = (name: string, keywords: Partial<KeywordAbility>[]): TokenDef => ({
  ...creature(name, 2, ['haste']),
  abilities: keywords.map((keyword) => ({
    keywordWith: { kind: 'ward', quality: null, value: null, cost: [], ...keyword },
  })),
});

const PLAIN: [string, TokenDef['keywords']][] = [
  ['Synthetic Flier', ['flying', 'firstStrike', 'vigilance']],
  ['Synthetic Bruiser', ['trample', 'doubleStrike', 'menace', 'haste']],
  ['Synthetic Wall', ['defender', 'reach', 'indestructible']],
  ['Synthetic Fiend', ['deathtouch', 'lifelink', 'intimidate']],
  ['Synthetic Ghost', ['hexproof', 'shroud', 'trampleOverPlaneswalkers']],
];

const EIGHT_KEYWORDS: TokenDef['keywords'] = [
  'flying',
  'firstStrike',
  'vigilance',
  'trample',
  'lifelink',
  'haste',
  'menace',
  'reach',
];

const SWORN: Partial<KeywordAbility>[] = [
  { kind: 'protection', quality: 'everything' },
  { kind: 'hexproof', quality: { filter: { color: 'green' } } },
  { kind: 'ward', cost: [{ payLife: { fixed: '3' } }] },
];

const OLD_KEYWORDS: [string, TokenDef['keywords'], Partial<KeywordAbility>[]][] = [
  ['Synthetic Wraith', ['fear', 'shadow', 'horsemanship'], []],
  ['Synthetic Lancer', [], [{ kind: 'flanking' }, { kind: 'rampage', value: { fixed: '2' } }]],
  [
    'Synthetic Relic Keeper',
    [],
    [
      { kind: 'echo', cost: [{ discardCard: { fixed: '1' } }] },
      { kind: 'fading', value: { fixed: '3' } },
      { kind: 'cumulativeUpkeep', cost: [{ payLife: { fixed: '1' } }] },
    ],
  ],
];

const makeToken = (page: Page, seat: number, definition: TokenDef, qty = '1') =>
  sendDecision(page, { action: 'createTokens', seat, definition, qty }, true);

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    GRID_DECK,
    '10 Synthetic Paragon\n10 Synthetic Warding\n10 Synthetic Cinder\n10 Synthetic Wader',
  );
  await seedDeck(
    request,
    PROTECTION_DECK,
    '10 Synthetic Paragon\n10 Synthetic Warding\n10 Synthetic Splitting Flare\n10 Synthetic Mountain',
  );
  await seedDeck(
    request,
    WARD_DECK,
    '10 Synthetic Tyrant\n10 Synthetic Haggler\n20 Synthetic Smother',
  );
  await seedDeck(
    request,
    UPKEEP_DECK,
    '10 Synthetic Tithe\n10 Synthetic Rumor\n10 Synthetic Candle\n10 Synthetic Mountain',
  );
  await seedDeck(request, PLAYER_DECK, '20 Synthetic Malison\n20 Synthetic Bulwark');
});

test('each keyword of a permanent is an icon on its tile', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, GRID_DECK, { battlefield: ['paragon', 'wader'] });
  for (const [name, keywords] of PLAIN) await makeToken(page, me, creature(name, 2, keywords));
  await makeToken(page, me, creature('Synthetic Marvel', 5, EIGHT_KEYWORDS));
  await makeToken(page, me, withKeywords('Synthetic Sworn', SWORN), '3');
  await takeSeat(page, me);
  const paragon = tile(page, 'viewer', 'Synthetic Paragon');
  await expect(paragon.locator('.kw-icon')).toHaveCount(2);
  await pointerAway(page);
  await shot(page, FEATURE, 'icons', 'Each keyword of a permanent is an icon on its tile.');
  await shot(
    page,
    FEATURE,
    'icons-close',
    'Protection from black and from red has the colors in its icon.',
    paragon,
  );
  const marvel = tile(page, 'viewer', 'Synthetic Marvel');
  await shot(
    page,
    FEATURE,
    'icons-many',
    'More than six keywords end in a count of the others.',
    marvel,
  );
  await hoverShot(
    page,
    FEATURE,
    'icon-hover',
    'Hover on a keyword icon: the icon has a border and its title names the keyword.',
    paragon.locator('.kw-icon').first(),
  );
  await expect(paragon.locator('.kw-icon').first()).toHaveAttribute(
    'title',
    'Protection from black, protection from red',
  );
  await hoverShot(
    page,
    FEATURE,
    'icon-more-hover',
    'Hover on the count of the other keywords.',
    marvel.locator('.kw-more'),
  );
  await page.setViewportSize({ width: 1000, height: 640 });
  await pointerAway(page);
  await shot(page, FEATURE, 'icons-small', 'The keyword icons on small tiles.');
});

test('keyword icons at four seats', async ({ page }) => {
  test.setTimeout(120_000);
  await startSeatsGame(page, 4, GRID_DECK);
  await keepEveryHand(page);
  for (let seat = 0; seat < 4; seat += 1) {
    for (const [name, keywords] of PLAIN) await makeToken(page, seat, creature(name, 2, keywords));
  }
  await takeSeat(page, 0);
  await pointerAway(page);
  await shot(page, FEATURE, 'icons-four-seats', 'The keyword icons on every table at four seats.');
});

test('protection from a chosen color', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, PROTECTION_DECK, {
    hand: ['warding', 'splittingFlare'],
    battlefield: ['paragon', 'mountain'],
    creatures: ['Synthetic Squire', 'Synthetic Page'],
  });
  await clickHandCard(page, 'Synthetic Splitting Flare');
  await expect(tile(page, 'viewer', 'Synthetic Squire')).toHaveClass(/target-legal/);
  await expect(tile(page, 'viewer', 'Synthetic Paragon')).not.toHaveClass(/target-legal/);
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'protection-not-a-target',
    'A red spell offers the creature without protection, not the one with protection from red.',
  );
  await page.keyboard.press('Escape');
  await clickHandCard(page, 'Synthetic Warding');
  const paragon = tile(page, 'viewer', 'Synthetic Paragon');
  await paragon.click();
  await passUntilRequest(page, 'chooseNamed');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'protection-choose-color',
    'The color is chosen as the spell resolves.',
  );
  await page.getByRole('button', { name: /Green/ }).first().click();
  await switchPov(page, me.toString());
  await expect(paragon.locator('.kw-icon[data-keyword="reach"]')).toBeVisible();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'protection-gained',
    'The protection from green joins the protection from black and red in one icon.',
  );
  await hoverShot(
    page,
    FEATURE,
    'protection-gained-hover',
    'The hover notes name the keywords an effect gave and how long they last.',
    paragon,
    page.locator('body'),
  );
});

for (const [card, key, action] of [
  ['Synthetic Tyrant', 'tyrant', 'Sacrifice a creature'],
  ['Synthetic Haggler', 'haggler', 'Discard a card'],
] as const) {
  test(`ward with the cost ${action.toLowerCase()}`, async ({ page }) => {
    test.setTimeout(120_000);
    await startScene(page, WARD_DECK, {
      hand: ['smother', 'smother'],
      otherBattlefield: [key],
      otherHand: [key],
      creatures: ['Synthetic Squire', 'Synthetic Page'],
    });
    await clickHandCard(page, 'Synthetic Smother');
    await tile(page, 'other', card).click();
    await passUntilRequest(page, 'payWard');
    const dialog = page.locator('.ward-pay-dialog');
    await expect(dialog).toContainText(action);
    await pointerAway(page);
    await shot(page, FEATURE, `ward-${key}`, `The dialog names the cost: ${action}.`);
    const pay = dialog.getByRole('button', { name: new RegExp(`^${action}`) });
    await hoverShot(page, FEATURE, `ward-${key}-pay-hover`, `Hover on ${action}.`, pay, dialog);
    const decline = dialog.getByRole('button', { name: /Don't pay/ });
    await hoverShot(
      page,
      FEATURE,
      `ward-${key}-decline-hover`,
      "Hover on Don't pay.",
      decline,
      dialog,
    );
    await pay.click();
    await pointerAway(page);
    await shot(page, FEATURE, `ward-${key}-choose`, 'The payer chooses what the cost takes.');
  });
}

test('keywords and Auras of a player show at the seat', async ({ page }) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [PLAYER_DECK, PLAYER_DECK], {
    needs: [CARD.malison, CARD.bulwark],
  });
  await moveCard(page, CARD.bulwark, 'hand', 'battlefield', me);
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Malison');
  await expect(seatHeader(page, opp)).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'enchant-player-target', 'An Aura with enchant player targets a seat.');
  await seatHeader(page, opp).click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await expect(seatHeader(page, opp).locator('.seat-tag.enchanted')).toBeVisible();
  await expect(seatHeader(page, me).locator('.seat-tag.keyword')).toBeVisible();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'player-tags',
    'The seat shows the Aura that enchants its player, and the hexproof of a player.',
  );
  await hoverShot(
    page,
    FEATURE,
    'player-aura-hover',
    'Hover on the Aura that enchants a player: its tile says which seat it is on.',
    tile(page, 'viewer', 'Synthetic Malison'),
  );
});

test('the keywords of older sets are icons too', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, GRID_DECK, {});
  for (const [name, plain, own] of OLD_KEYWORDS) {
    await makeToken(page, me, { ...withKeywords(name, own), keywords: plain });
  }
  await takeSeat(page, me);
  await pointerAway(page);
  await shot(page, FEATURE, 'older-icons', 'Fear, shadow, horsemanship, flanking and others.');
  for (const [name] of OLD_KEYWORDS) {
    const keeper = tile(page, 'viewer', name);
    await expect(keeper).toBeVisible();
    const key = name.toLowerCase().replace(/ /g, '-');
    await shot(page, FEATURE, `older-${key}`, `The icons of ${name}.`, keeper);
  }
  const keeper = tile(page, 'viewer', 'Synthetic Relic Keeper');
  await expect(keeper.locator('[data-keyword="echo"]')).toHaveAttribute(
    'title',
    'Echo - Discard a card',
  );
  await expect(keeper.locator('[data-keyword="fading"]')).toHaveAttribute('title', 'Fading 3');
});

test('an upkeep cost is asked and its counters show', async ({ page }) => {
  test.setTimeout(180_000);
  const { me } = await startScene(page, UPKEEP_DECK, { hand: ['tithe', 'rumor', 'candle'] });
  await castAndResolve(page, me, 'Synthetic Tithe');
  await castAndResolve(page, me, 'Synthetic Candle');
  const candle = tile(page, 'viewer', 'Synthetic Candle');
  await expect(candle.locator('.badge-fade')).toHaveText('Fade 2');
  await castAndResolve(page, me, 'Synthetic Rumor');
  await pointerAway(page);
  await shot(page, FEATURE, 'fading-enters', 'Fading: the permanent enters with its counters.');
  await candle.click();
  await pointerAway(page);
  await shot(page, FEATURE, 'fading-cost', 'An ability that a fade counter pays for.');
  await page.keyboard.press('Escape');
  await passUntil(page, (view) => view.turnNumber === 3 && view.step === 'upkeep');
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'upkeep-triggers', 'The three upkeep triggers are put in order.');
  await page.locator('.trigger-order-dialog button').last().click();
  await passUntilRequest(page, 'payUnless');
  await pointerAway(page);
  await shot(page, FEATURE, 'echo-cost', 'The dialog of the echo cost names what is asked.');
  const dialog = page.locator('.pay-unless-dialog');
  await hoverShot(
    page,
    FEATURE,
    'echo-cost-hover',
    'Hover on the button that pays.',
    dialog.getByRole('button', { name: /^Discard a card/ }),
    dialog,
  );
  await dialog.getByRole('button', { name: /^Sacrifice/ }).click();
  await expect(tile(page, 'viewer', 'Synthetic Rumor')).toHaveCount(0);
  await passUntilRequest(page, 'payUnless');
  await expect(dialog).toContainText('Pay 1 life');
  await pointerAway(page);
  await shot(page, FEATURE, 'cumulative-cost', 'The cumulative upkeep for one age counter.');
  await dialog.getByRole('button', { name: /^Pay 1 life/ }).click();
  await expect(tile(page, 'viewer', 'Synthetic Tithe').locator('.badge-age')).toHaveText('Age 1');
  await pointerAway(page);
  await shot(page, FEATURE, 'upkeep-paid', 'The age counter stays on the tile.');
});
