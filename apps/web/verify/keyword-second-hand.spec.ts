import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { openHand } from '../e2e/hand';
import {
  CARD,
  clickHandCard,
  life,
  moveCard,
  passUntil,
  resolveWhatWasCast,
  seedDeck,
  switchPov,
  syncCards,
  takeSeat,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-second-hand';
const SPELL_DECK = 'Verify Jump-start Deck';
const TOKEN_DECK = 'Verify Embalm Deck';
const ESCAPE_DECK = 'Verify Escape Deck';
const FORETELL_DECK = 'Verify Foretell Deck';
const MILL_DECK = 'Verify Milled Cards Deck';
const COMPANION_DECK = 'Verify Companion Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    SPELL_DECK,
    [
      '20 Synthetic Vault Leap',
      '20 Synthetic Sowing // Synthetic Reaping',
      '20 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    TOKEN_DECK,
    [
      '14 Synthetic Reverberant',
      '14 Synthetic Anointed',
      '14 Synthetic Evermore',
      '18 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    ESCAPE_DECK,
    ['20 Synthetic Fugitive', '20 Synthetic Cog', '20 Synthetic Forest'].join('\n'),
  );
  await seedDeck(request, FORETELL_DECK, ['30 Synthetic Augury', '30 Synthetic Forest'].join('\n'));
  await seedDeck(
    request,
    MILL_DECK,
    ['20 Synthetic Prospector', '20 Synthetic Cog', '20 Synthetic Forest'].join('\n'),
  );
  await seedDeck(
    request,
    COMPANION_DECK,
    'Companion\n1 Synthetic Tagalong\n\nDeck\n30 Synthetic Cog\n30 Synthetic Forest',
  );
});

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

const outsideCard = (page: Page, name: string) =>
  page.locator('.outside-hand .hand-card', { has: page.locator(`img[alt^="${name}"]`) }).first();

test('jump-start and aftermath cast the card from the graveyard', async ({ page }) => {
  const { me } = await startScene(page, SPELL_DECK, {
    hand: ['forest', 'vaultLeap'],
    battlefield: ['forest', 'forest'],
    graveyard: ['vaultLeap', 'sowing'],
  });
  await pointerAway(page);
  await shot(page, FEATURE, 'graveyard-spells', 'Both cards are next to the hand.');
  await openHand(page, 'second');
  const leap = outsideCard(page, 'Synthetic Vault Leap');
  await hoverShot(page, FEATURE, 'jump-start-hover', 'Hover on the card with jump-start.', leap);
  await leap.click();
  await waitForRequest(page, 'chooseHandCards');
  await pointerAway(page);
  await shot(page, FEATURE, 'jump-start-discard', 'Any card of the hand is the added cost.');
  await openHand(page);
  await page
    .locator('.hand-wrapper:not(.outside-hand) .hand-card', {
      has: page.locator('img[alt="Synthetic Forest"]'),
    })
    .first()
    .click();
  const discard = page.getByRole('button', { name: /^Discard/ });
  if ((await discard.count()) > 0) await discard.click();
  await autoPay(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'jump-start-stack', 'The spell on the stack says jump-start.');
  await resolveWhatWasCast(page);
  expect(await life(page, me)).toContain('32');
  await openHand(page, 'second');
  const reaping = outsideCard(page, 'Synthetic Sowing');
  await hoverShot(page, FEATURE, 'aftermath-hover', 'Hover on the split card.', reaping);
  await reaping.click();
  await autoPay(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'aftermath-stack', 'Only the half with aftermath is cast.');
  await resolveWhatWasCast(page);
  expect(await life(page, me)).toContain('51');
});

test('embalm, eternalize and encore make tokens of the card', async ({ page }) => {
  const { me } = await startScene(page, TOKEN_DECK, {
    battlefield: ['forest', 'forest', 'forest'],
    graveyard: ['reverberant', 'anointed', 'evermore'],
    seats: 3,
  });
  await pointerAway(page);
  await shot(page, FEATURE, 'token-abilities', 'The three cards are next to the hand.');
  for (const [name, key] of [
    ['Synthetic Anointed', 'embalm'],
    ['Synthetic Evermore', 'eternalize'],
    ['Synthetic Reverberant', 'encore'],
  ] as const) {
    await openHand(page, 'second');
    const card = outsideCard(page, name);
    await hoverShot(page, FEATURE, `${key}-hover`, `Hover on the card with ${key}.`, card);
    await card.click();
    await autoPay(page);
    await resolveWhatWasCast(page);
    await switchPov(page, me.toString());
    await expect(tile(page, 'viewer', name).first()).toBeVisible();
  }
  await pointerAway(page);
  await shot(page, FEATURE, 'tokens', 'The tokens: encore made one for each opponent.');
  await hoverShot(
    page,
    FEATURE,
    'embalmed-hover',
    'Hover on the white token of embalm.',
    tile(page, 'viewer', 'Synthetic Anointed'),
  );
  await hoverShot(
    page,
    FEATURE,
    'eternalized-hover',
    'Hover on the 4/4 token of eternalize.',
    tile(page, 'viewer', 'Synthetic Evermore'),
  );
});

test('escape exiles cards that are picked in the graveyard', async ({ page }) => {
  await startScene(page, ESCAPE_DECK, {
    battlefield: ['forest'],
    graveyard: ['fugitive', 'cog', 'cog', 'cog'],
  });
  await openHand(page, 'second');
  const fugitive = outsideCard(page, 'Synthetic Fugitive');
  await hoverShot(page, FEATURE, 'escape-hover', 'Hover on the card with escape.', fugitive);
  await fugitive.click();
  await expect
    .poll(() => page.evaluate(() => window.__activeRequest?.kind ?? null))
    .not.toBe('priority');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'escape-pick',
    'Escape: the cards to exile are picks in the graveyard.',
  );
  const dialog = page.getByRole('dialog');
  const cards = dialog.locator('button:has(img), [role="option"], [role="checkbox"]');
  await cards.nth(0).click();
  await cards.nth(1).click();
  await pointerAway(page);
  await shot(page, FEATURE, 'escape-picked', 'Two cards are picked.');
  await dialog.locator('.btn2.pri').click();
  await autoPay(page);
  await resolveWhatWasCast(page);
  await expect(tile(page, 'viewer', 'Synthetic Fugitive')).toContainText('5/5');
  await pointerAway(page);
  await shot(page, FEATURE, 'escaped', 'The creature escaped with four counters.');
});

test('foretell exiles the card face down, and its owner casts it on a later turn', async ({
  page,
}) => {
  const { me, opp } = await startScene(page, FORETELL_DECK, {
    hand: ['augury'],
    battlefield: ['forest', 'forest'],
  });
  await openHand(page);
  await shot(page, FEATURE, 'foretell-tag', 'A card that can be foretold has a tag.');
  await clickHandCard(page, 'Synthetic Augury');
  const dialog = page.getByRole('dialog');
  const foretell = dialog.getByRole('button', { name: /Foretell/ });
  if ((await foretell.count()) > 0) {
    await pointerAway(page);
    await shot(page, FEATURE, 'foretell-menu', 'The menu of the card.');
    await hoverShot(page, FEATURE, 'foretell-menu-hover', 'Hover on foretell.', foretell);
    await foretell.click();
  }
  const card = outsideCard(page, 'Synthetic Augury');
  await expect(card).toBeVisible();
  await openHand(page, 'second');
  await hoverShot(page, FEATURE, 'foretold-hover', 'The owner sees the foretold card.', card);
  await switchPov(page, opp.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'foretold-other', 'The other player sees a face-down card.');
  await passUntil(page, (view) => view.turnNumber === 3 && view.step === 'preCombatMain');
  await switchPov(page, me.toString());
  await waitForRequest(page, 'priority');
  await openHand(page, 'second');
  await pointerAway(page);
  await shot(page, FEATURE, 'foretold-castable', 'On a later turn the card can be cast.');
  await card.click();
  await autoPay(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'foretold-stack', 'The foretold spell on the stack, face up.');
  await resolveWhatWasCast(page);
  expect(await life(page, me)).toContain('33');
});

test('a companion waits next to the hand and goes to the hand for {3}', async ({ page }) => {
  await startScene(page, COMPANION_DECK, { battlefield: ['forest', 'forest', 'forest'] });
  const card = outsideCard(page, 'Synthetic Tagalong');
  await expect(card).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'companion', 'The companion is next to the hand.');
  await openHand(page, 'second');
  await hoverShot(page, FEATURE, 'companion-hover', 'Hover on the companion.', card);
  await card.click();
  await openHand(page);
  await expect(
    page.locator('.hand-wrapper:not(.outside-hand) img[alt="Synthetic Tagalong"]'),
  ).toBeVisible();
  await shot(page, FEATURE, 'companion-taken', 'The companion is in the hand.');
});

test('milled cards that may be played this turn are next to the hand', async ({ page }) => {
  const { me } = await startScene(page, MILL_DECK, {
    hand: ['prospector', 'forest', 'cog'],
    battlefield: ['forest'],
  });
  await switchPov(page, 'sandbox');
  await moveCard(page, CARD.forest, 'hand', 'library', me);
  await moveCard(page, CARD.cog, 'hand', 'library', me);
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Prospector');
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await openHand(page, 'second');
  const land = outsideCard(page, 'Synthetic Forest');
  const spell = outsideCard(page, 'Synthetic Cog');
  await expect(spell).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'milled-playable', 'The milled land and artifact can be played.');
  await openHand(page, 'second');
  await hoverShot(page, FEATURE, 'milled-land-hover', 'Hover on the milled land.', land);
  await land.click();
  await expect(tile(page, 'viewer', 'Synthetic Forest').first()).toBeVisible();
  await expect(land).toHaveCount(0);
  await openHand(page, 'second');
  await spell.click();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'milled-spell-stack',
    'The milled artifact is cast from the graveyard.',
  );
  await resolveWhatWasCast(page);
  await expect(tile(page, 'viewer', 'Synthetic Cog')).toBeVisible();
});
