import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { openHand } from '../e2e/hand';
import {
  clickHandCard,
  creature,
  passUntil,
  passUntilRequest,
  resolveWhatWasCast,
  seatHeader,
  seedDeck,
  sendDecision,
  switchPov,
  syncCards,
  takeSeat,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-costs';
const COPIES_DECK = 'Verify Replicate Deck';
const GRAVESTORM_DECK = 'Verify Gravestorm Deck';
const HAND_DECK = 'Verify Forecast Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    COPIES_DECK,
    ['10 Synthetic Refrains', '10 Synthetic Hush', '40 Synthetic Mountain'].join('\n'),
  );
  await seedDeck(
    request,
    GRAVESTORM_DECK,
    [
      '15 Synthetic Tally',
      '15 Synthetic Smother',
      '15 Synthetic Pupa',
      '15 Synthetic Mountain',
    ].join('\n'),
  );
  await seedDeck(
    request,
    HAND_DECK,
    [
      '10 Synthetic Portent',
      '10 Synthetic Cinderkin',
      '10 Synthetic Cutpurse',
      '10 Synthetic Pupa',
      '10 Synthetic Forest',
      '10 Synthetic Mountain',
    ].join('\n'),
  );
});

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

const costs = (page: Page) => page.getByRole('dialog', { name: /costs/i });

const ways = (page: Page) => page.locator('.face-choice-dialog');

test('replicate is paid any number of times and copies the spell', async ({ page }) => {
  const { opp } = await startScene(page, COPIES_DECK, {
    hand: ['refrains'],
    battlefield: ['mountain', 'mountain', 'mountain'],
  });
  await clickHandCard(page, 'Synthetic Refrains');
  await costs(page).waitFor();
  await pointerAway(page);
  await shot(page, FEATURE, 'replicate', 'Replicate is an additional cost, any number of times.');
  const more = costs(page).getByRole('button', { name: /^More/ }).first();
  await hoverShot(page, FEATURE, 'replicate-hover', 'Hover on the stepper.', more);
  await more.click();
  await more.click();
  await costs(page).getByRole('button', { name: 'Cast and pay' }).click();
  await waitForRequest(page, 'chooseTargets');
  await seatHeader(page, opp).first().click();
  await autoPay(page);
  await expect(page.locator('.stk-note').first()).toHaveText(/Replicate/);
  await pointerAway(page);
  await shot(page, FEATURE, 'replicate-stack', 'The replicate ability waits above the spell.');
  await passUntilRequest(page, 'chooseTargets');
  await pointerAway(page);
  await shot(page, FEATURE, 'replicate-copy', 'Each copy may get a new target.');
});

test('gravestorm counts the permanents of the turn', async ({ page }) => {
  await startScene(page, GRAVESTORM_DECK, {
    hand: ['tally', 'smother'],
    battlefield: ['mountain', 'pupa'],
  });
  await clickHandCard(page, 'Synthetic Smother');
  await waitForRequest(page, 'chooseTargets');
  await tile(page, 'viewer', 'Synthetic Pupa').click();
  await resolveWhatWasCast(page);
  await clickHandCard(page, 'Synthetic Tally');
  await autoPay(page);
  await expect(page.locator('.stack-panel')).toContainText('Synthetic Tally');
  await pointerAway(page);
  await shot(page, FEATURE, 'gravestorm', 'Gravestorm waits above its spell.');
  await page.getByRole('button', { name: /pass priority/i }).click();
  await passUntil(
    page,
    (view) => view.stack.length === 2 && view.stack.every((g) => g.state.kind?.kind === 'card'),
  );
  await pointerAway(page);
  await shot(page, FEATURE, 'gravestorm-copy', 'One permanent died, so there is one copy.');
});

test('split second stops the answer of the other player', async ({ page }) => {
  const { me, opp } = await startScene(page, COPIES_DECK, {
    hand: ['hush'],
    battlefield: ['mountain'],
    otherHand: ['hush'],
    otherBattlefield: ['mountain'],
  });
  await takeSeat(page, opp);
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Hush');
  await autoPay(page);
  await expect(page.locator('.stk-note')).toHaveText(/Split second/);
  await pointerAway(page);
  await shot(page, FEATURE, 'split-second', 'The spell on the stack says it has split second.');
  await page.getByRole('button', { name: /pass priority/i }).click();
  await switchPov(page, opp.toString());
  await waitForRequest(page, 'priority');
  await openHand(page);
  await page.locator('.hand .hand-card[aria-label^="Synthetic Hush"]').first().click();
  await expect(page.getByRole('alert')).toHaveText(/split second/);
  await pointerAway(page);
  await shot(page, FEATURE, 'split-second-blocked', 'The notice says why nothing can be cast.');
  await switchPov(page, me.toString());
});

test('forecast is an ability of the hand card in the upkeep', async ({ page }) => {
  const { me } = await startScene(page, HAND_DECK, {
    hand: ['portent'],
    battlefield: ['mountain'],
  });
  await passUntil(page, (view) => view.turnNumber === 3 && view.step === 'upkeep');
  await switchPov(page, me.toString());
  await openHand(page);
  await shot(
    page,
    FEATURE,
    'forecast-hand',
    'The card with forecast has an ability in the upkeep.',
  );
  await clickHandCard(page, 'Synthetic Portent');
  const forecast = page.getByRole('dialog').locator('.ability-list button').last();
  await pointerAway(page);
  await shot(page, FEATURE, 'forecast-menu', 'The menu of the card names the ability.');
  await hoverShot(page, FEATURE, 'forecast-hover', 'Hover on the ability.', forecast);
  await forecast.click();
  await autoPay(page);
  await expect(page.locator('.stack-panel')).toContainText('Synthetic Portent');
  await pointerAway(page);
  await shot(page, FEATURE, 'forecast-stack', 'The revealed card shows while the ability waits.');
});

test('transfigure searches the library for a creature with the same mana value', async ({
  page,
}) => {
  await startScene(page, HAND_DECK, { battlefield: ['forest', 'pupa'] });
  await tile(page, 'viewer', 'Synthetic Pupa').click();
  await autoPay(page);
  await passUntilRequest(page, 'chooseLibraryCards');
  await pointerAway(page);
  await shot(page, FEATURE, 'transfigure', 'Transfigure: choose a creature in the library.');
});

test('evoke is another way to cast the creature', async ({ page }) => {
  await startScene(page, HAND_DECK, { hand: ['cinderkin'], battlefield: ['mountain'] });
  await clickHandCard(page, 'Synthetic Cinderkin');
  await expect(ways(page)).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'evoke', 'Evoke is the only cost that can be paid.');
  const evoke = ways(page).getByRole('radio', { name: /Evoke/ });
  await hoverShot(page, FEATURE, 'evoke-hover', 'Hover on the evoke cost.', evoke);
  await evoke.click();
  await ways(page).locator('.btn2.pri').click();
  await autoPay(page);
  await expect(page.locator('.stk-note')).toHaveText(/Evoke/);
  await pointerAway(page);
  await shot(page, FEATURE, 'evoke-stack', 'The spell on the stack says it is evoked.');
  await passUntilRequest(page, 'orderTriggers');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'evoke-triggers',
    'It enters, and its sacrifice is one of its triggers.',
  );
});

test('prowl costs less after a Rogue dealt combat damage', async ({ page }) => {
  const { me } = await startScene(page, HAND_DECK, {
    hand: ['cutpurse'],
    battlefield: ['mountain'],
  });
  await sendDecision(
    page,
    {
      action: 'createTokens',
      seat: me,
      definition: creature('Verify Thief', 2, ['haste'], ['Rogue']),
      qty: '1',
    },
    true,
  );
  await passUntil(page, (view) => view.step === 'declareAttackers');
  await waitForRequest(page, 'declareAttackers');
  await tile(page, 'viewer', 'Verify Thief').click();
  await page.getByRole('button', { name: 'Attack (1)' }).click();
  await passUntil(page, (view) => view.step === 'postCombatMain');
  await switchPov(page, me.toString());
  await clickHandCard(page, 'Synthetic Cutpurse');
  await expect(ways(page)).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'prowl', 'A Rogue dealt combat damage: the prowl cost can be paid.');
  const prowl = ways(page).getByRole('radio', { name: /Prowl/ });
  await hoverShot(page, FEATURE, 'prowl-hover', 'Hover on the prowl cost.', prowl);
  await prowl.click();
  await ways(page).locator('.btn2.pri').click();
  await autoPay(page);
  await expect(page.locator('.stk-note')).toHaveText(/Prowl/);
  await pointerAway(page);
  await shot(page, FEATURE, 'prowl-stack', 'The spell on the stack says it was cast with prowl.');
});
