import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  clickHandCard,
  passUntil,
  passUntilRequest,
  resolveWhatWasCast,
  seedDeck,
  switchPov,
  syncCards,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-partners';
const PAIR_DECK = 'Verify Soulbond Deck';
const LEVEL_DECK = 'Verify Level Deck';
const UMBRA_DECK = 'Verify Umbra Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    PAIR_DECK,
    [
      '10 Synthetic Packmate',
      '10 Synthetic Gorger',
      '10 Synthetic Brawler',
      '10 Synthetic Cradle',
      '20 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    LEVEL_DECK,
    [
      '10 Synthetic Cadet',
      '15 Synthetic Devastator',
      '15 Synthetic Relapser',
      '20 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    UMBRA_DECK,
    ['14 Synthetic Shawl', '14 Synthetic Cowl', '12 Synthetic Quell', '20 Synthetic Forest'].join(
      '\n',
    ),
  );
});

const status = (page: Page) => page.locator('.pass-status');

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

test('soulbond pairs with a creature that is clicked on the table', async ({ page }) => {
  await startScene(page, PAIR_DECK, {
    hand: ['packmate'],
    battlefield: ['forest'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  await clickHandCard(page, 'Synthetic Packmate');
  await autoPay(page);
  await passUntilRequest(page, 'chooseOptional');
  await pointerAway(page);
  await shot(page, FEATURE, 'soulbond-may', 'Soulbond: the player may pair the creature.');
  await page.getByRole('button', { name: /^Yes/ }).click();
  await waitForRequest(page, 'choosePermanent');
  await expect(status(page)).toHaveText(/click the unpaired creature to pair it with/);
  await pointerAway(page);
  await shot(page, FEATURE, 'soulbond-pick', 'The partner is a click on the table.');
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'soulbond-pick-hover', 'Hover on a partner.', runt);
  await runt.click();
  await expect(runt.locator('.badge-pair')).toHaveText('Pair 1');
  await expect(tile(page, 'viewer', 'Synthetic Packmate').locator('.badge-pair')).toHaveText(
    'Pair 1',
  );
  await pointerAway(page);
  await shot(page, FEATURE, 'soulbond-paired', 'Both creatures say which pair they are.');
  await hoverShot(page, FEATURE, 'soulbond-paired-hover', 'Hover on a paired creature.', runt);
});

test('devour sacrifices creatures that are clicked on the table', async ({ page }) => {
  await startScene(page, PAIR_DECK, {
    hand: ['gorger'],
    battlefield: ['forest', 'forest'],
    creatures: ['Verify Runt', 'Verify Whelp', 'Verify Goat'],
  });
  await clickHandCard(page, 'Synthetic Gorger');
  await autoPay(page);
  await passUntilRequest(page, 'chooseSacrifice');
  await expect(status(page)).toHaveText(/click each creature to devour \(0 chosen\)/);
  await pointerAway(page);
  await shot(page, FEATURE, 'devour-pick', 'Devour: any number of creatures, or none.');
  const nothing = page.getByRole('button', { name: 'Devour nothing' });
  await hoverShot(page, FEATURE, 'devour-nothing-hover', 'Hover on devouring nothing.', nothing);
  await tile(page, 'viewer', 'Verify Runt').click();
  await tile(page, 'viewer', 'Verify Goat').click();
  await expect(status(page)).toHaveText(/\(2 chosen\)/);
  await pointerAway(page);
  await shot(page, FEATURE, 'devour-picked', 'Two creatures are picked.');
  const devour = page.getByRole('button', { name: 'Devour', exact: true });
  await hoverShot(page, FEATURE, 'devour-hover', 'Hover on the button that devours them.', devour);
  await devour.click();
  await expect(tile(page, 'viewer', 'Synthetic Gorger')).toContainText('6/6');
  await pointerAway(page);
  await shot(page, FEATURE, 'devour-done', 'The creature has two counters for each one.');
});

test('unleash asks for the counter as the creature enters', async ({ page }) => {
  await startScene(page, PAIR_DECK, { hand: ['brawler'], battlefield: ['forest'] });
  await clickHandCard(page, 'Synthetic Brawler');
  await autoPay(page);
  await passUntilRequest(page, 'chooseEffectOption');
  await pointerAway(page);
  await shot(page, FEATURE, 'unleash', 'Unleash: the counter, or a creature that can block.');
  const counter = page.getByRole('button', { name: /with a \+1\/\+1 counter/ });
  await hoverShot(page, FEATURE, 'unleash-hover', 'Hover on the counter.', counter);
  await counter.click();
  await expect(tile(page, 'viewer', 'Synthetic Brawler')).toContainText('3/3');
  await pointerAway(page);
  await shot(page, FEATURE, 'unleash-done', 'The creature entered with the counter.');
});

test('living weapon enters with its Germ', async ({ page }) => {
  await startScene(page, PAIR_DECK, { hand: ['cradle'], battlefield: ['forest'] });
  await clickHandCard(page, 'Synthetic Cradle');
  await autoPay(page);
  await resolveWhatWasCast(page);
  await expect(tile(page, 'viewer', 'Phyrexian Germ')).toContainText('2/2');
  await pointerAway(page);
  await shot(page, FEATURE, 'living-weapon', 'The Equipment is attached to its Germ token.');
});

test('a leveler shows its level and gets the abilities of that level', async ({ page }) => {
  await startScene(page, LEVEL_DECK, {
    battlefield: ['cadet', 'forest', 'forest', 'forest'],
  });
  const cadet = tile(page, 'viewer', 'Synthetic Cadet');
  await expect(cadet).toContainText('1/1');
  await pointerAway(page);
  await shot(page, FEATURE, 'level-zero', 'A leveler without level counters.');
  await cadet.click();
  await autoPay(page);
  await resolveWhatWasCast(page);
  await expect(cadet).toContainText('3/3');
  await expect(cadet).toContainText('Level 1');
  await pointerAway(page);
  await shot(page, FEATURE, 'level-one', 'Level 1: the size and ability of that level.');
  await hoverShot(page, FEATURE, 'level-one-hover', 'Hover on the leveler.', cadet);
  for (let i = 0; i < 2; i++) {
    await cadet.click();
    await autoPay(page);
    await resolveWhatWasCast(page);
  }
  await expect(cadet).toContainText('6/6');
  await pointerAway(page);
  await shot(page, FEATURE, 'level-three', 'Level 3: the last level.');
});

test('umbra armor saves the creature, and the player clicks the Aura that goes', async ({
  page,
}) => {
  await startScene(page, UMBRA_DECK, {
    hand: ['shawl', 'cowl', 'quell'],
    battlefield: ['forest', 'forest'],
    creatures: ['Verify Runt'],
  });
  for (const aura of ['Synthetic Shawl', 'Synthetic Cowl']) {
    await clickHandCard(page, aura);
    await waitForRequest(page, 'chooseTargets');
    await tile(page, 'viewer', 'Verify Runt').click();
    await autoPay(page);
    await resolveWhatWasCast(page);
  }
  await pointerAway(page);
  await shot(page, FEATURE, 'umbra-armor', 'Two Auras with umbra armor on one creature.');
  await clickHandCard(page, 'Synthetic Quell');
  await waitForRequest(page, 'chooseTargets');
  await tile(page, 'viewer', 'Verify Runt').click();
  await waitForRequest(page, 'priority');
  await passUntilRequest(page, 'choosePermanent');
  await expect(status(page)).toHaveText(/click the Aura with umbra armor/);
  await pointerAway(page);
  await shot(page, FEATURE, 'umbra-armor-pick', 'The Aura that is destroyed instead is a click.');
  const aura = page.locator('.bf-attach.target-legal, .bf-tile.target-legal').first();
  await hoverShot(page, FEATURE, 'umbra-armor-pick-hover', 'Hover on an Aura.', aura);
  await aura.click();
  await expect(tile(page, 'viewer', 'Verify Runt')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'umbra-armor-done', 'The creature and one Aura are left.');
});

test('annihilator lets the defending player click what goes', async ({ page }) => {
  const { opp } = await startScene(page, LEVEL_DECK, {
    battlefield: ['devastator', 'relapser'],
    otherBattlefield: ['forest', 'forest', 'cadet'],
  });
  const devastator = tile(page, 'viewer', 'Synthetic Devastator');
  await pointerAway(page);
  await shot(page, FEATURE, 'combat-icons', 'The icons of the combat and return keywords.');
  await hoverShot(page, FEATURE, 'combat-icons-hover', 'Hover on the attacker.', devastator);
  await hoverShot(
    page,
    FEATURE,
    'return-icons-hover',
    'Hover on persist, undying, wither and infect.',
    tile(page, 'viewer', 'Synthetic Relapser'),
  );
  await passUntil(page, (view) => view.step === 'declareAttackers');
  await waitForRequest(page, 'declareAttackers');
  await devastator.click();
  await page.getByRole('button', { name: 'Attack (1)' }).click();
  const order = page.getByRole('dialog').filter({ hasText: 'Order Simultaneous Triggers' });
  await expect(order).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'attack-triggers', 'The triggers of the attack.');
  await order.locator('.btn2.pri').click();
  await passUntilRequest(page, 'chooseSacrifice');
  await switchPov(page, opp.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'annihilator', 'The defending player sacrifices two permanents.');
});
