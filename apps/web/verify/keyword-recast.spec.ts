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
  seedDeck,
  switchPov,
  syncCards,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-recast';
const GRAVEYARD_DECK = 'Verify Retrace Deck';
const SPELL_DECK = 'Verify Overload Deck';
const MIRACLE_DECK = 'Verify Miracle Deck';
const CASCADE_DECK = 'Verify Cascade Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    GRAVEYARD_DECK,
    [
      '10 Synthetic Ditty',
      '10 Synthetic Returner',
      '10 Synthetic Morsel',
      '10 Synthetic Mentor',
      '20 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    SPELL_DECK,
    [
      '10 Synthetic Chorus',
      '10 Synthetic Accord',
      '10 Synthetic Mantra',
      '10 Synthetic Morsel',
      '20 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    MIRACLE_DECK,
    ['50 Synthetic Windfall', '10 Synthetic Forest'].join('\n'),
  );
  await seedDeck(
    request,
    CASCADE_DECK,
    ['10 Synthetic Torrent', '30 Synthetic Ditty', '20 Synthetic Forest'].join('\n'),
  );
});

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

const outsideCard = (page: Page, name: string) =>
  page.locator('.outside-hand .hand-card', {
    has: page.locator(`img[alt="${name}"]`),
  });

test('retrace casts the card from the graveyard with a land of the hand', async ({ page }) => {
  await startScene(page, GRAVEYARD_DECK, {
    hand: ['forest'],
    battlefield: ['forest'],
    graveyard: ['ditty'],
  });
  const card = outsideCard(page, 'Synthetic Ditty');
  await expect(card).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'retrace', 'The card with retrace is next to the hand.');
  await openHand(page, 'second');
  await hoverShot(page, FEATURE, 'retrace-hover', 'Hover on the card.', card);
  await card.click();
  await pointerAway(page);
  await openHand(page);
  await shot(page, FEATURE, 'retrace-discard', 'A land card of the hand is the added cost.');
});

test('unearth, scavenge and reinforce are used from the graveyard and the hand', async ({
  page,
}) => {
  await startScene(page, GRAVEYARD_DECK, {
    hand: ['mentor'],
    battlefield: ['forest', 'forest', 'forest'],
    graveyard: ['returner', 'morsel'],
    creatures: ['Verify Runt'],
  });
  await pointerAway(page);
  await shot(page, FEATURE, 'graveyard-abilities', 'Unearth and scavenge are next to the hand.');
  await openHand(page, 'second');
  const returner = outsideCard(page, 'Synthetic Returner');
  await hoverShot(page, FEATURE, 'unearth-hover', 'Hover on the card with unearth.', returner);
  await returner.click();
  const unearth = page.getByRole('dialog').getByRole('button', { name: /Unearth/ });
  if ((await unearth.count()) > 0) await unearth.click();
  await autoPay(page);
  await resolveWhatWasCast(page);
  await expect(tile(page, 'viewer', 'Synthetic Returner')).toContainText('Unearthed');
  await pointerAway(page);
  await shot(page, FEATURE, 'unearthed', 'The returned creature says it is exiled later.');
  await openHand(page, 'second');
  await outsideCard(page, 'Synthetic Morsel').click();
  const scavenge = page.getByRole('dialog').getByRole('button', { name: /Scavenge/ });
  if ((await scavenge.count()) > 0) await scavenge.click();
  await waitForRequest(page, 'chooseTargets');
  await pointerAway(page);
  await shot(page, FEATURE, 'scavenge-target', 'Scavenge: the creature is a click on the table.');
  await tile(page, 'viewer', 'Verify Runt').click();
  await autoPay(page);
  await resolveWhatWasCast(page);
  await expect(tile(page, 'viewer', 'Verify Runt')).toContainText('5/6');
  await clickHandCard(page, 'Synthetic Mentor');
  const reinforce = page.getByRole('dialog').getByRole('button', { name: /Reinforce/ });
  await expect(reinforce).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'reinforce-menu', 'The card in the hand offers to reinforce.');
  await hoverShot(page, FEATURE, 'reinforce-menu-hover', 'Hover on reinforce.', reinforce);
});

test('overload is another way to cast the spell', async ({ page }) => {
  await startScene(page, SPELL_DECK, {
    hand: ['chorus'],
    battlefield: ['forest', 'forest'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  await clickHandCard(page, 'Synthetic Chorus');
  await pointerAway(page);
  await shot(page, FEATURE, 'overload-ask', 'The card is cast with a target or overloaded.');
  const overload = page.getByRole('dialog').getByRole('radio', { name: /Overload/ });
  await hoverShot(page, FEATURE, 'overload-ask-hover', 'Hover on overload.', overload);
  await overload.click();
  await page.getByRole('dialog').locator('.btn2.pri').click();
  await autoPay(page);
  await expect(page.locator('.stack-panel')).toContainText('Synthetic Chorus');
  await pointerAway(page);
  await shot(page, FEATURE, 'overload-stack', 'The overloaded spell has no target.');
  await resolveStack(page);
  await expect(tile(page, 'viewer', 'Verify Runt')).toContainText('5/4');
  await expect(tile(page, 'viewer', 'Verify Whelp')).toContainText('5/4');
});

test('conspire taps two creatures that are clicked on the table', async ({ page }) => {
  await startScene(page, SPELL_DECK, {
    hand: ['accord'],
    battlefield: ['forest', 'morsel', 'morsel', 'morsel'],
  });
  await clickHandCard(page, 'Synthetic Accord');
  await waitForRequest(page, 'chooseOptionalCosts');
  await pointerAway(page);
  await shot(page, FEATURE, 'conspire-ask', 'Conspire is a cost that may be added.');
  const dialog = page.getByRole('dialog');
  await dialog.getByRole('checkbox').first().click();
  await dialog.getByRole('button', { name: 'Cast and pay' }).click();
  await waitForRequest(page, 'chooseTargets');
  await tile(page, 'viewer', 'Synthetic Morsel').click();
  await waitForRequest(page, 'choosePermanent');
  await pointerAway(page);
  await shot(page, FEATURE, 'conspire-tap', 'The creatures to tap are clicks on the table.');
  await hoverShot(
    page,
    FEATURE,
    'conspire-tap-hover',
    'Hover on a creature to tap.',
    tile(page, 'viewer', 'Synthetic Morsel'),
  );
});

test('rebound casts the spell again in the next upkeep', async ({ page }) => {
  const { me } = await startScene(page, SPELL_DECK, {
    hand: ['mantra'],
    battlefield: ['forest'],
  });
  await clickHandCard(page, 'Synthetic Mantra');
  await autoPay(page);
  await resolveWhatWasCast(page);
  expect(await life(page, me)).toContain('23');
  await pointerAway(page);
  await shot(page, FEATURE, 'rebound-exiled', 'The spell with rebound is exiled.');
  await passUntil(page, (view) => view.turnNumber === 3 && view.stack.length > 0);
  await passUntilRequest(page, 'chooseOptional');
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'rebound-cast', 'Rebound: cast the card for free.');
  const cast = page.getByRole('button', { name: /^(Yes|Cast)/ });
  await hoverShot(page, FEATURE, 'rebound-cast-hover', 'Hover on casting it.', cast);
});

test('a miracle is revealed at the moment of the draw', async ({ page }) => {
  await startScene(page, MIRACLE_DECK, { otherBattlefield: ['forest'] });
  await passUntil(page, (view) => view.turnNumber === 2 && view.step === 'draw');
  await waitForRequest(page, 'revealDrawnCard');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('Miracle: Synthetic Windfall');
  await pointerAway(page);
  await shot(page, FEATURE, 'miracle', 'The first card of the turn can be revealed.');
  const reveal = dialog.getByRole('button', { name: /^Reveal/ });
  await hoverShot(page, FEATURE, 'miracle-hover', 'Hover on revealing it.', reveal);
  await reveal.click();
  await pointerAway(page);
  await shot(page, FEATURE, 'miracle-revealed', 'Every player sees the card and its trigger.');
  await passUntilRequest(page, 'chooseOptional');
  await pointerAway(page);
  await shot(page, FEATURE, 'miracle-cast', 'The card may be cast for its miracle cost.');
  const cast = page.getByRole('button', { name: /^(Yes|Cast)/ });
  await cast.click();
  await waitForRequest(page, 'payMana');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'miracle-pay',
    'The miracle cost is paid, and the cast can be canceled.',
  );
  const cancel = page.getByRole('button', { name: /^Cancel/ });
  await hoverShot(page, FEATURE, 'miracle-pay-cancel-hover', 'Hover on canceling.', cancel);
  await cancel.click();
  await waitForRequest(page, 'chooseOptional');
  await pointerAway(page);
  await shot(page, FEATURE, 'miracle-cast-again', 'A canceled cast goes back to the question.');
});

test('cascade shows the cards and offers the one that can be cast', async ({ page }) => {
  await startScene(page, CASCADE_DECK, {
    hand: ['torrent'],
    battlefield: ['forest', 'forest', 'forest', 'forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Torrent');
  await autoPay(page);
  await waitForRequest(page, 'priority');
  await pointerAway(page);
  await shot(page, FEATURE, 'cascade-stack', 'The cascade trigger is above the spell.');
  await passUntilRequest(page, 'chooseOptional');
  await pointerAway(page);
  await shot(page, FEATURE, 'cascade-cast', 'The card that cascade found may be cast for free.');
  const cast = page.getByRole('button', { name: /^(Yes|Cast)/ });
  await hoverShot(page, FEATURE, 'cascade-cast-hover', 'Hover on casting it.', cast);
});
