import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  clickHandCard,
  passUntil,
  passUntilRequest,
  resolveWhatWasCast,
  seatTile,
  seedDeck,
  switchPov,
  syncCards,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { castAndResolve, pointerAway, startScene } from './scene';

const FEATURE = 'keyword-action-creatures';
const MARKS_DECK = 'Verify Suspect Harness Deck';
const COUNTERS_DECK = 'Verify Connive Blight Deck';
const BENDING_DECK = 'Verify Bending Deck';
const JACE_DECK = 'Verify Empower Deck';
const ASSIMILATE_DECK = 'Verify Assimilate Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    MARKS_DECK,
    '10 Synthetic Suspect\n10 Synthetic Harness\n10 Synthetic Cinder\n10 Synthetic Balm',
  );
  await seedDeck(request, COUNTERS_DECK, '10 Synthetic Rite\n10 Synthetic Rot\n20 Synthetic Stand');
  await seedDeck(
    request,
    BENDING_DECK,
    '10 Synthetic Gust\n10 Synthetic Quake\n10 Synthetic Brute\n10 Synthetic Mountain',
  );
  await seedDeck(request, JACE_DECK, '20 Synthetic Plan\n20 Synthetic Sway');
  await seedDeck(request, ASSIMILATE_DECK, '20 Synthetic Absorb\n20 Synthetic Squire');
});

async function castAt(page: Page, me: number, spell: string, target: string) {
  await clickHandCard(page, spell);
  await waitForRequest(page, 'chooseTargets');
  await tile(page, 'viewer', target).click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
}

test('suspect and harness mark a creature, and heal removes its damage', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, MARKS_DECK, {
    creatures: ['Verify Elf'],
    hand: ['suspect', 'harness', 'cinder', 'balm'],
  });
  const elf = tile(page, 'viewer', 'Verify Elf');
  await castAt(page, me, 'Synthetic Suspect', 'Verify Elf');
  await castAt(page, me, 'Synthetic Harness', 'Verify Elf');
  await expect(elf.locator('.badge-suspected')).toBeVisible();
  await expect(elf.locator('.badge-harnessed')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'suspected-harnessed', 'Suspected and Harnessed badges.');
  await hoverShot(
    page,
    FEATURE,
    'suspected-hover',
    'Hover on the suspected creature: it has menace and cannot block.',
    elf,
    page.locator('body'),
  );
  await castAt(page, me, 'Synthetic Cinder', 'Verify Elf');
  await pointerAway(page);
  await shot(page, FEATURE, 'heal-before', 'The creature has 2 damage.', elf);
  await castAt(page, me, 'Synthetic Balm', 'Verify Elf');
  await pointerAway(page);
  await shot(page, FEATURE, 'heal-after', 'The damage is healed.', elf);
});

test('connive: the order of the creatures and each discard are clicks', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, COUNTERS_DECK, {
    creatures: ['Verify Elf', 'Verify Ogre'],
    hand: ['rite'],
  });
  await clickHandCard(page, 'Synthetic Rite');
  await passUntilRequest(page, 'choosePermanent');
  await pointerAway(page);
  await shot(page, FEATURE, 'connive-order', 'Two creatures connive: click the one that is first.');
  await tile(page, 'viewer', 'Verify Elf').click();
  await passUntilRequest(page, 'discardToHandSize');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'connive-discard',
    'Connive: a card was drawn, and the hand asks for a discard.',
  );
  for (let i = 0; i < 2; i++) {
    await passUntilRequest(page, 'discardToHandSize');
    await page.locator('.hand .hand-card').first().click();
    await page.getByRole('button', { name: 'Confirm', exact: true }).click();
    await page.waitForTimeout(400);
  }
  await switchPov(page, me.toString());
  await expect(tile(page, 'viewer', 'Verify Elf').locator('.badge-plus')).toBeVisible();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'connive-done',
    'Each creature that discarded a nonland card has a +1/+1 counter.',
  );
});

test('blight: the creature is a click on the table', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, COUNTERS_DECK, {
    creatures: ['Verify Elf', 'Verify Ogre'],
    hand: ['rot'],
  });
  await clickHandCard(page, 'Synthetic Rot');
  await passUntilRequest(page, 'choosePermanent');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'blight-pick',
    'Blight 2: the pass panel says how many counters the creature gets.',
  );
  const elf = tile(page, 'viewer', 'Verify Elf');
  await hoverShot(
    page,
    FEATURE,
    'blight-pick-hover',
    'Hover on a creature that can be blighted.',
    elf,
  );
  await tile(page, 'viewer', 'Verify Ogre').click();
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'blight-done', 'The creature has the -1/-1 counters.');
});

test('endure: counters or a Spirit token', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, COUNTERS_DECK, {
    creatures: ['Verify Elf'],
    hand: ['stand', 'stand'],
  });
  const cast = async () => {
    await clickHandCard(page, 'Synthetic Stand');
    await waitForRequest(page, 'chooseTargets');
    await tile(page, 'viewer', 'Verify Elf').click();
    await passUntilRequest(page, 'chooseEffectOption');
  };
  await cast();
  const dialog = page.getByRole('dialog', { name: /Endure/ });
  await pointerAway(page);
  await shot(page, FEATURE, 'endure-choice', 'Endure 3 asks for counters or a Spirit token.');
  await hoverShot(
    page,
    FEATURE,
    'endure-choice-hover',
    'Hover on one option.',
    dialog.getByRole('button').first(),
    dialog,
  );
  await dialog.getByRole('button', { name: /counter/i }).click();
  await switchPov(page, me.toString());
  await cast();
  await dialog.getByRole('button', { name: /Spirit/ }).click();
  await switchPov(page, me.toString());
  await expect(tile(page, 'viewer', 'Spirit')).toBeVisible();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'endure-done',
    'The counters on the creature, and the 3/3 Spirit token.',
  );
});

test('airbend and earthbend', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, BENDING_DECK, {
    battlefield: ['mountain', 'brute'],
    hand: ['quake', 'gust'],
  });
  await clickHandCard(page, 'Synthetic Quake');
  await waitForRequest(page, 'chooseTargets');
  await pointerAway(page);
  await shot(page, FEATURE, 'earthbend-target', 'Earthbend 3: the lands glow as targets.');
  await tile(page, 'viewer', 'Synthetic Mountain').click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await expect(tile(page, 'viewer', 'Synthetic Mountain')).toContainText('3/3');
  await pointerAway(page);
  await shot(page, FEATURE, 'earthbend-done', 'The land is a 3/3 creature and still a land.');

  await castAt(page, me, 'Synthetic Gust', 'Synthetic Brute');
  await expect(tile(page, 'viewer', 'Synthetic Brute')).toHaveCount(0);
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'airbend-castable',
    'The airbent card is in exile, and its owner can cast it for {2} from the cards next to the hand.',
  );
});

test('empower Jace makes a Jace token, and with two of them asks for a click', async ({ page }) => {
  test.setTimeout(180_000);
  const { me, opp } = await startScene(page, JACE_DECK, {
    hand: ['plan', 'plan', 'sway'],
    otherHand: ['plan'],
  });
  await castAndResolve(page, me, 'Synthetic Plan');
  await expect(tile(page, 'viewer', 'Jace')).toBeVisible();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'empower-jace-token',
    'Empower Jace 3 makes a Jace token with loyalty 3.',
  );

  await passUntil(page, (view) => view.activePlayer === opp && view.step === 'preCombatMain');
  await switchPov(page, opp.toString());
  await clickHandCard(page, 'Synthetic Plan');
  await resolveWhatWasCast(page);
  await passUntil(page, (view) => view.activePlayer === me && view.step === 'preCombatMain');
  await switchPov(page, me.toString());
  await clickHandCard(page, 'Synthetic Sway');
  await waitForRequest(page, 'chooseTargets');
  await seatTile(page, opp, 'Jace').click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await clickHandCard(page, 'Synthetic Plan');
  await passUntilRequest(page, 'choosePermanent');
  await pointerAway(page);
  await shot(page, FEATURE, 'empower-jace-pick', 'With two Jace tokens both glow for a click.');
  await tile(page, 'viewer', 'Jace').click();
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'empower-jace-done',
    'The chosen token has three more loyalty counters.',
  );
});

test('assimilate: the creature comes back as a Borg', async ({ page }) => {
  test.setTimeout(120_000);
  const { me, opp } = await startScene(page, ASSIMILATE_DECK, {
    hand: ['absorb'],
    otherBattlefield: ['squire'],
  });
  await clickHandCard(page, 'Synthetic Absorb');
  await waitForRequest(page, 'chooseTargets');
  await pointerAway(page);
  await shot(page, FEATURE, 'assimilate-target', 'Assimilate targets a creature of the opponent.');
  await seatTile(page, opp, 'Synthetic Squire').click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  const squire = tile(page, 'viewer', 'Synthetic Squire');
  await expect(squire).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'assimilate-done', 'The creature is under the control of the player.');
  await hoverShot(
    page,
    FEATURE,
    'assimilate-hover',
    'Hover on the assimilated creature says what it became.',
    squire,
    page.locator('body'),
  );
});
