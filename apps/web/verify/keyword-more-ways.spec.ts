import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { openHand } from '../e2e/hand';
import {
  clickHandCard,
  creature,
  passUntil,
  passUntilRequest,
  resolveStack,
  resolveWhatWasCast,
  seedDeck,
  sendDecision,
  switchPov,
  syncCards,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-more-ways';
const COMBAT_DECK = 'Verify Sneak Deck';
const HAND_DECK = 'Verify Impending Deck';
const GRAVE_DECK = 'Verify Harmonize Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    COMBAT_DECK,
    ['20 Synthetic Stalker', '20 Synthetic Shade', '20 Synthetic Forest'].join('\n'),
  );
  await seedDeck(
    request,
    HAND_DECK,
    [
      '10 Synthetic Harbinger',
      '10 Synthetic Voyager',
      '10 Synthetic Weaver',
      '30 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    GRAVE_DECK,
    [
      '10 Synthetic Reprise',
      '10 Synthetic Vandal',
      '10 Synthetic Orders',
      '10 Synthetic Fling',
      '20 Synthetic Forest',
    ].join('\n'),
  );
});

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

const ways = (page: Page) => page.getByRole('dialog');

const status = (page: Page) => page.locator('.pass-status');

async function keepTriggerOrder(page: Page) {
  await waitForRequest(page, 'orderTriggers');
  await page.getByRole('button', { name: /confirm trigger order/i }).click();
}

const outsideCard = (page: Page, name: string) =>
  page.locator('.outside-hand .hand-card', { has: page.locator(`img[alt^="${name}"]`) }).first();

async function castFor(page: Page, way: RegExp) {
  await ways(page).getByRole('radio', { name: way }).click();
  await ways(page).locator('.btn2.pri').click();
}

async function shotWay(page: Page, key: string, way: RegExp) {
  await pointerAway(page);
  await shot(page, FEATURE, key, 'The other cost of the spell, with what follows from it.');
  await hoverShot(
    page,
    FEATURE,
    `${key}-hover`,
    'Hover on that cost.',
    ways(page).getByRole('radio', { name: way }),
  );
}

async function shotStack(page: Page, key: string, note: RegExp) {
  await expect(page.locator('.stk-note')).toHaveText(note);
  await pointerAway(page);
  await shot(page, FEATURE, `${key}-stack`, 'The stack says how the spell was cast.');
}

test('impending and warp put the permanent on the table for a while', async ({ page }) => {
  const { me } = await startScene(page, HAND_DECK, {
    hand: ['harbinger', 'voyager'],
    battlefield: ['forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Harbinger');
  await castIfAsked(page, 'impending', /Impending/);
  await autoPay(page);
  await shotStack(page, 'impending', /Impending/);
  await resolveWhatWasCast(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'impending-table', 'An enchantment with time counters, no creature.');
  await clickHandCard(page, 'Synthetic Voyager');
  await castIfAsked(page, 'warp', /Warp/);
  await autoPay(page);
  await shotStack(page, 'warp', /Warp/);
  await resolveWhatWasCast(page);
  await passUntil(page, (view) => view.step === 'endStep');
  await keepTriggerOrder(page);
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'end-triggers',
    'The end step: the time counter and the exile of warp.',
  );
  await resolveStack(page);
  await switchPov(page, me.toString());
  const voyager = outsideCard(page, 'Synthetic Voyager');
  await expect(voyager).toBeVisible();
  await pointerAway(page);
  await openHand(page, 'second');
  await shot(page, FEATURE, 'warp-exile', 'The warped card is next to the hand.');
  await hoverShot(page, FEATURE, 'warp-exile-hover', 'Hover on the warped card.', voyager);
});

test('web-slinging returns a tapped creature that is clicked on the table', async ({ page }) => {
  await startScene(page, HAND_DECK, {
    hand: ['weaver'],
    battlefield: ['forest'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  await passUntil(page, (view) => view.step === 'declareAttackers' && view.turnNumber === 3);
  await waitForRequest(page, 'declareAttackers');
  await tile(page, 'viewer', 'Verify Runt').click();
  await tile(page, 'viewer', 'Verify Whelp').click();
  await page.getByRole('button', { name: /^Attack/ }).click();
  await passUntil(page, (view) => view.step === 'postCombatMain');
  await clickHandCard(page, 'Synthetic Weaver');
  await castIfAsked(page, 'web-slinging', /Web-slinging/);
  await waitForRequest(page, 'choosePermanent');
  await expect(status(page)).toHaveText(/return/);
  await pointerAway(page);
  await shot(page, FEATURE, 'web-slinging-return', 'The tapped creature is a click on the table.');
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'web-slinging-return-hover', 'Hover on the creature.', runt);
  await runt.click();
  await autoPay(page);
  await shotStack(page, 'web-slinging', /Web-slinging/);
  await resolveWhatWasCast(page);
});

test('sneak in the declare blockers step, and freerunning after the damage', async ({ page }) => {
  const { me } = await startScene(page, COMBAT_DECK, {
    hand: ['shade', 'stalker'],
    battlefield: ['forest', 'forest'],
  });
  for (const [name, subtype] of [
    ['Verify Agent', 'Assassin'],
    ['Verify Runt', 'Goat'],
  ] as const) {
    await sendDecision(
      page,
      {
        action: 'createTokens',
        seat: me,
        definition: creature(name, 2, ['haste'], [subtype]),
        qty: '1',
      },
      true,
    );
  }
  await passUntil(page, (view) => view.step === 'declareAttackers');
  await waitForRequest(page, 'declareAttackers');
  await tile(page, 'viewer', 'Verify Agent').click();
  await tile(page, 'viewer', 'Verify Runt').click();
  await page.getByRole('button', { name: /^Attack/ }).click();
  await passUntil(page, (view) => view.step === 'declareBlockers');
  await waitForRequest(page, 'priority');
  await clickHandCard(page, 'Synthetic Shade');
  await waitForRequest(page, 'choosePermanent');
  await expect(status(page)).toHaveText(/return/);
  await pointerAway(page);
  await shot(page, FEATURE, 'sneak-return', 'The unblocked attacker is a click on the table.');
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'sneak-return-hover', 'Hover on the attacker.', runt);
  await runt.click();
  await autoPay(page);
  await shotStack(page, 'sneak', /Sneak/);
  await resolveWhatWasCast(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'sneak-attacks', 'The creature is tapped and attacking.');
  await passUntil(page, (view) => view.step === 'postCombatMain');
  await clickHandCard(page, 'Synthetic Stalker');
  await castIfAsked(page, 'freerunning', /Freerunning/);
  await autoPay(page);
  await shotStack(page, 'freerunning', /Freerunning/);
});

test('harmonize casts a card from the graveyard, with a creature for a part of the cost', async ({
  page,
}) => {
  await startScene(page, GRAVE_DECK, {
    battlefield: ['forest', 'forest', 'forest'],
    graveyard: ['reprise'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  await pointerAway(page);
  await openHand(page, 'second');
  const reprise = outsideCard(page, 'Synthetic Reprise');
  await shot(page, FEATURE, 'harmonize', 'The card is next to the hand.');
  await hoverShot(page, FEATURE, 'harmonize-hover', 'Hover on it.', reprise);
  await reprise.click();
  await pointerAway(page);
  await shot(page, FEATURE, 'harmonize-tap', 'Harmonize: a creature that taps lowers the cost.');
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'harmonize-tap-hover', 'Hover on a creature.', runt);
  await runt.click();
  const tap = page.getByRole('button', { name: /^(Tap|Confirm|Harmonize)/ });
  if ((await tap.count()) > 0) await tap.first().click();
  await pointerAway(page);
  await shot(page, FEATURE, 'harmonize-paid', 'The cost after the creature tapped.');
  await autoPay(page);
  await shotStack(page, 'harmonize', /Harmonize/);
  await resolveWhatWasCast(page);
});

test('mayhem casts a card that was discarded this turn', async ({ page }) => {
  const { me } = await startScene(page, GRAVE_DECK, {
    hand: ['fling', 'vandal'],
    battlefield: ['forest'],
  });
  await clickHandCard(page, 'Synthetic Fling');
  await passUntilRequest(page, 'discardToHandSize');
  await openHand(page);
  await page.locator('.hand .hand-card[aria-label^="Synthetic Vandal"]').first().click();
  await page.getByRole('button', { name: 'Confirm', exact: true }).click();
  await switchPov(page, me.toString());
  const vandal = outsideCard(page, 'Synthetic Vandal');
  await expect(vandal).toBeVisible();
  await pointerAway(page);
  await openHand(page, 'second');
  await shot(page, FEATURE, 'mayhem', 'The discarded card can be cast for its mayhem cost.');
  await hoverShot(page, FEATURE, 'mayhem-hover', 'Hover on it.', vandal);
  await vandal.click();
  await autoPay(page);
  await shotStack(page, 'mayhem', /Mayhem/);
  await resolveWhatWasCast(page);
});

test('beam me up returns a creature with the spell', async ({ page }) => {
  await startScene(page, GRAVE_DECK, {
    battlefield: ['forest'],
    graveyard: ['orders'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  await openHand(page, 'second');
  const orders = outsideCard(page, 'Synthetic Orders');
  await shot(page, FEATURE, 'beam-me-up', 'The card is next to the hand.');
  await hoverShot(page, FEATURE, 'beam-me-up-hover', 'Hover on it.', orders);
  await orders.click();
  await waitForRequest(page, 'choosePermanent');
  await pointerAway(page);
  await shot(page, FEATURE, 'beam-me-up-target', 'The creature is a click on the table.');
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'beam-me-up-target-hover', 'Hover on the creature.', runt);
  await runt.click();
  await autoPay(page);
  await shotStack(page, 'beam-me-up', /Beam me up/);
  await passUntilRequest(page, 'priority');
  await resolveStack(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'beamed-up', 'After the spell.');
});

async function castIfAsked(page: Page, key: string, way: RegExp) {
  await shotWay(page, key, way);
  await castFor(page, way);
}
