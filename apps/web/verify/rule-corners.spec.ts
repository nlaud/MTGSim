import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { openHand } from '../e2e/hand';
import {
  clickHandCard,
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

const FEATURE = 'rule-corners';
const LIBRARY_DECK = 'Verify Library Plot Deck';
const SECTOR_DECK = 'Verify Sector Deck';
const DISCARD_DECK = 'Verify Discard Deck';
const ARCHIVE_DECK = 'Verify Discard To Library Deck';
const STICKER_DECK = 'Verify Sticker Kicker Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, LIBRARY_DECK, '60 Synthetic Daydreamer');
  await seedDeck(
    request,
    SECTOR_DECK,
    ['30 Synthetic Cartographer', '30 Synthetic Forest'].join('\n'),
  );
  await seedDeck(
    request,
    DISCARD_DECK,
    [
      '15 Synthetic Bargain',
      '15 Synthetic Mishap',
      '15 Synthetic Daydreamer',
      '15 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    ARCHIVE_DECK,
    ['20 Synthetic Archive', '20 Synthetic Mishap', '20 Synthetic Daydreamer'].join('\n'),
  );
  await seedDeck(
    request,
    STICKER_DECK,
    ['20 Synthetic Festival', '20 Synthetic Daydreamer', '20 Synthetic Forest'].join('\n'),
  );
});

const topCard = (page: Page) => page.locator('.outside-hand .hand-card[data-zone="library"]');

test('a card on top of the library is plotted from the second hand', async ({ page }) => {
  await startScene(page, LIBRARY_DECK, { battlefield: ['daydreamer'] });
  await pointerAway(page);
  await expect(page.locator('.revealed-top')).toHaveCount(1);
  await expect(topCard(page)).toHaveCount(1);
  await shot(page, FEATURE, 'library-plot', 'The top card of the library is next to the hand.');
  await openHand(page, 'second');
  await hoverShot(page, FEATURE, 'library-plot-hover', 'Hover on the top card.', topCard(page));
  await topCard(page).click();
  await expect(page.getByText(/plots Synthetic Daydreamer/)).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'library-plotted', 'The card is plotted in exile.');
});

test('a sector is chosen, and each creature in it gets a counter', async ({ page }) => {
  const { me } = await startScene(page, SECTOR_DECK, {
    hand: ['cartographer'],
    creatures: ['Verify Scout', 'Verify Ranger'],
  });
  await clickHandCard(page, 'Synthetic Cartographer');
  await passUntilRequest(page, 'chooseSector');
  await switchPov(page, me.toString());
  await tile(page, 'viewer', 'Verify Scout').click();
  await tile(page, 'viewer', 'Verify Ranger').click();
  await tile(page, 'viewer', 'Verify Ranger').click();
  await pointerAway(page);
  await shot(page, FEATURE, 'sectors', 'Each creature gets a sector with clicks.');
  await page.getByRole('button', { name: /^Confirm/ }).click();
  await waitForRequest(page, 'priority');
  await tile(page, 'viewer', 'Synthetic Cartographer').click();
  await page
    .getByRole('button', { name: /sector of your choice.*counter|counter.*sector of your choice/ })
    .click();
  await passUntilRequest(page, 'chooseNamed');
  const dialog = page.getByRole('dialog', { name: 'Choose a sector' });
  const beta = dialog.getByText('Beta sector');
  await expect(beta).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'choose-sector', 'The player chooses one of the three sectors.');
  await hoverShot(page, FEATURE, 'choose-sector-hover', 'Hover on a sector.', beta);
  await beta.click();
  await expect(tile(page, 'viewer', 'Verify Ranger')).toContainText('3/4');
  await expect(tile(page, 'viewer', 'Verify Scout')).toContainText('2/3');
  await pointerAway(page);
  await shot(page, FEATURE, 'sector-counters', 'Only the creature in that sector grew.');
});

test('sticker kicker puts a sticker on the spell', async ({ page }) => {
  await startScene(page, STICKER_DECK, {
    hand: ['daydreamer', 'daydreamer'],
    battlefield: ['festival', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Daydreamer');
  await waitForRequest(page, 'chooseOptionalCosts');
  await pointerAway(page);
  await shot(page, FEATURE, 'sticker-kicker', 'The spell can be kicked.');
  await page.getByRole('checkbox').first().click();
  await page.getByRole('button', { name: /^(Confirm|Cast)/ }).click();
  await waitForRequest(page, 'chooseSticker');
  await pointerAway(page);
  await shot(page, FEATURE, 'kicker-sticker', 'A sticker for the spell, or none.');
  await hoverShot(
    page,
    FEATURE,
    'no-sticker-hover',
    'Hover on the button that leaves the sticker out.',
    page.getByRole('button', { name: 'No sticker' }),
  );
  await page
    .getByRole('radio', { name: /Name sticker/ })
    .first()
    .click();
  await page.getByRole('button', { name: /^Confirm/ }).click();
  await waitForRequest(page, 'chooseStickerPosition');
  await pointerAway(page);
  await shot(page, FEATURE, 'sticker-place', 'The place of the word in the name.');
  await page.getByRole('radio').first().click();
  await page.getByRole('button', { name: /^Confirm/ }).click();
  await page.getByRole('button', { name: 'Auto pay' }).click();
  await expect(page.locator('.stk').first()).toContainText('Mighty Synthetic Daydreamer');
  await pointerAway(page);
  await shot(page, FEATURE, 'sticker-spell', 'The kicked spell with its sticker on the stack.');
  await resolveWhatWasCast(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'sticker-permanent', 'The permanent keeps the sticker.');
});

test('three cards are discarded to pay for a spell', async ({ page }) => {
  await startScene(page, DISCARD_DECK, {
    hand: ['bargain', 'daydreamer', 'forest', 'mishap', 'mishap'],
  });
  await clickHandCard(page, 'Synthetic Bargain');
  await waitForRequest(page, 'chooseHandCards');
  await pointerAway(page);
  await shot(page, FEATURE, 'discard-cost', 'The spell asks for cards to discard.');
  for (const card of ['Daydreamer', 'Forest', 'Mishap']) {
    await clickHandCard(page, `Synthetic ${card}`);
  }
  await pointerAway(page);
  await shot(page, FEATURE, 'discard-cost-picked', 'The cards are picked.');
  await hoverShot(
    page,
    FEATURE,
    'discard-cost-hover',
    'Hover on the button that pays the cost.',
    page.getByRole('button', { name: 'Discard 3' }),
  );
  await page.getByRole('button', { name: 'Discard 3' }).click();
  await resolveWhatWasCast(page);
});

test('a discarded card is put on top of the library', async ({ page }) => {
  await startScene(page, ARCHIVE_DECK, {
    hand: ['mishap', 'daydreamer', 'daydreamer'],
    battlefield: ['archive'],
  });
  await clickHandCard(page, 'Synthetic Mishap');
  await passUntilRequest(page, 'discardToHandSize');
  await openHand(page);
  const daydreamers = page.locator('.hand .hand-card[aria-label^="Synthetic Daydreamer"]');
  await daydreamers.nth(0).click();
  await daydreamers.nth(1).click();
  await page.getByRole('button', { name: 'Confirm' }).click();
  await waitForRequest(page, 'chooseHandCards');
  await pointerAway(page);
  await shot(page, FEATURE, 'discard-to-library', 'The two discarded cards wait for a choice.');
  await hoverShot(
    page,
    FEATURE,
    'all-to-graveyard-hover',
    'Hover on the button that leaves the library alone.',
    page.getByRole('button', { name: 'All to graveyard' }),
  );
  await clickHandCard(page, 'Synthetic Daydreamer');
  await pointerAway(page);
  await shot(page, FEATURE, 'discard-to-library-picked', 'One card goes on top of the library.');
  await page.getByRole('button', { name: 'Put on library 1' }).click();
  await waitForRequest(page, 'priority');
  await expect(page.getByText(/puts 1 discarded card on top of their library/)).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'discarded-to-library', 'The other card is in the graveyard.');
});
