import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { openHand } from '../e2e/hand';
import {
  clickHandCard,
  life,
  passUntil,
  passUntilRequest,
  resolveStack,
  resolveWhatWasCast,
  seatTile,
  seedDeck,
  switchPov,
  syncCards,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-modes-and-gifts';
const MODE_DECK = 'Verify Spree Deck';
const GIFT_DECK = 'Verify Gift Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    MODE_DECK,
    [
      '10 Synthetic Rampage',
      '10 Synthetic Ember',
      '10 Synthetic Lesson',
      '30 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    GIFT_DECK,
    ['20 Synthetic Present', '20 Synthetic Donor', '20 Synthetic Forest'].join('\n'),
  );
});

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

const status = (page: Page) => page.locator('.pass-status');

test('spree and tiered say what each mode adds to the cost', async ({ page }) => {
  const { opp } = await startScene(page, MODE_DECK, {
    hand: ['rampage', 'ember'],
    battlefield: ['forest', 'forest', 'forest'],
  });
  const dialog = page.getByRole('dialog');
  await clickHandCard(page, 'Synthetic Rampage');
  await expect(dialog).toContainText('+ {1}');
  await pointerAway(page);
  await shot(page, FEATURE, 'spree', 'Spree: each mode has its own cost.');
  const mode = dialog.getByRole('checkbox', { name: /3 damage/ });
  await hoverShot(page, FEATURE, 'spree-hover', 'Hover on a mode.', mode);
  await mode.click();
  await dialog.getByRole('checkbox', { name: /5 life/ }).click();
  await pointerAway(page);
  await shot(page, FEATURE, 'spree-picked', 'Two modes are chosen.');
  await dialog.locator('.btn2.pri').click();
  await waitForRequest(page, 'chooseTargets');
  await page.locator('.other-seats .target-legal').first().click();
  await pointerAway(page);
  await shot(page, FEATURE, 'spree-cost', 'The cost has the mana of both modes.');
  await autoPay(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'spree-stack', 'The stack entry names the chosen modes.');
  await resolveWhatWasCast(page);
  await passUntil(page, (view) => view.step === 'preCombatMain' && view.turnNumber === 3);
  await clickHandCard(page, 'Synthetic Ember');
  await expect(dialog).toContainText('Flame');
  await pointerAway(page);
  await shot(page, FEATURE, 'tiered', 'Tiered: one mode, and one that costs too much is off.');
  const flame = dialog.getByRole('radio', { name: /Flame/ });
  await hoverShot(page, FEATURE, 'tiered-hover', 'Hover on a mode.', flame);
  await flame.click();
  await dialog.locator('.btn2.pri').click();
  await waitForRequest(page, 'chooseTargets');
  await page.locator('.other-seats .target-legal').first().click();
  await autoPay(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'tiered-stack', 'The spell with its mode on the stack.');
  await resolveWhatWasCast(page);
  expect(opp).toBeGreaterThanOrEqual(0);
});

test('paradigm offers a free copy in each later main phase', async ({ page }) => {
  const { me } = await startScene(page, MODE_DECK, { hand: ['lesson'], battlefield: ['forest'] });
  await clickHandCard(page, 'Synthetic Lesson');
  await waitForRequest(page, 'chooseTargets');
  await page.locator('.other-seats .target-legal').first().click();
  await autoPay(page);
  await resolveWhatWasCast(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'paradigm-exiled', 'The spell is in exile after it resolved.');
  await passUntil(
    page,
    (view) => view.step === 'preCombatMain' && view.turnNumber === 3 && view.stack.length > 0,
  );
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'paradigm-trigger', 'The trigger of the main phase.');
  await passUntilRequest(page, 'chooseOptional');
  await pointerAway(page);
  await shot(page, FEATURE, 'paradigm-ask', 'The player may cast the copy.');
  const yes = page.getByRole('button', { name: /^(Yes|Cast)/ });
  await hoverShot(page, FEATURE, 'paradigm-ask-hover', 'Hover on the choice to cast it.', yes);
  await yes.click();
  await waitForRequest(page, 'chooseTargets');
  await page.locator('.other-seats .target-legal').first().click();
  await pointerAway(page);
  await shot(page, FEATURE, 'paradigm-copy', 'The copy on the stack.');
  await resolveStack(page);
});

test('the opponent who gets the gift is a click on a seat', async ({ page }) => {
  const { me, third } = await startScene(page, GIFT_DECK, {
    hand: ['present', 'donor'],
    seats: 3,
  });
  const dialog = page.getByRole('dialog');
  const promise = async () => {
    await dialog.getByRole('checkbox').click();
    await dialog.locator('.btn2.pri').click();
    await waitForRequest(page, 'choosePlayer');
  };
  const seat = page.locator(`.seat[data-seat="${third.toString()}"]`);
  await clickHandCard(page, 'Synthetic Present');
  await expect(dialog).toContainText('Promise an opponent a tapped Fish');
  await pointerAway(page);
  await shot(page, FEATURE, 'gift', 'Gift is an additional cost: a promise.');
  const option = dialog.getByRole('checkbox');
  await hoverShot(page, FEATURE, 'gift-hover', 'Hover on the gift.', option);
  await promise();
  await expect(status(page)).toHaveText(/click the opponent who gets a tapped Fish/);
  await pointerAway(page);
  await shot(page, FEATURE, 'gift-seat', 'The opponent is a click on a seat.');
  const target = seat.locator('.target-legal').first();
  await hoverShot(page, FEATURE, 'gift-seat-hover', 'Hover on a seat.', target);
  await target.click();
  await expect(page.locator('.stk-note')).toHaveText(
    new RegExp(`Gift for Seat ${(third + 1).toString()}`),
  );
  await pointerAway(page);
  await shot(page, FEATURE, 'gift-stack', 'The spell says who gets the gift.');
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  expect(await life(page, me)).toContain('27');
  await expect(seatTile(page, third, 'Fish')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'gift-given', 'The opponent has a tapped Fish.');
  await openHand(page);
  await clickHandCard(page, 'Synthetic Donor');
  await promise();
  await seat.locator('.target-legal').first().click();
  await passUntilRequest(page, 'orderTriggers');
  await page.getByRole('button', { name: /confirm trigger order/i }).click();
  await pointerAway(page);
  await shot(page, FEATURE, 'gift-trigger', 'A creature gives the gift with a trigger.');
  await resolveStack(page);
});
