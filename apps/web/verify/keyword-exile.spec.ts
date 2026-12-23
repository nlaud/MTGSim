import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { openHand } from '../e2e/hand';
import {
  clickHandCard,
  passUntil,
  passUntilRequest,
  resolveStack,
  seedDeck,
  switchPov,
  syncCards,
  tile,
  viewerSeat,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-exile';
const SUSPEND_DECK = 'Verify Suspend Deck';
const CHAMPION_DECK = 'Verify Champion Deck';
const RIPPLE_DECK = 'Verify Ripple Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    SUSPEND_DECK,
    [
      '12 Synthetic Omen',
      '12 Synthetic Salve',
      '12 Synthetic Smother',
      '12 Synthetic Pupa',
      '12 Synthetic Mountain',
    ].join('\n'),
  );
  await seedDeck(
    request,
    CHAMPION_DECK,
    ['10 Synthetic Elder', '10 Synthetic Hollow', '10 Synthetic Dig', '30 Synthetic Forest'].join(
      '\n',
    ),
  );
  await seedDeck(
    request,
    RIPPLE_DECK,
    ['50 Synthetic Wavelet', '10 Synthetic Mountain'].join('\n'),
  );
});

const status = (page: Page) => page.locator('.pass-status');

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

const outsideCard = (page: Page, name: string) =>
  page.locator('.outside-hand .hand-card', {
    has: page.locator(`img[alt="${name}"]`),
  });

test('a suspended card shows its time counters next to the hand', async ({ page }) => {
  const { me } = await startScene(page, SUSPEND_DECK, {
    hand: ['omen'],
    battlefield: ['mountain'],
  });
  await openHand(page);
  await shot(page, FEATURE, 'suspend-hand', 'The card that can be suspended says so in the hand.');
  await clickHandCard(page, 'Synthetic Omen');
  const suspend = page.getByRole('dialog').getByRole('button', { name: /Suspend/ });
  await expect(suspend).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'suspend-menu', 'The menu of the card offers to suspend it.');
  await hoverShot(page, FEATURE, 'suspend-menu-hover', 'Hover on the suspend option.', suspend);
  await suspend.click();
  const card = outsideCard(page, 'Synthetic Omen');
  await expect(card).toContainText('Suspended: 3');
  await pointerAway(page);
  await shot(page, FEATURE, 'suspended', 'The suspended card and its counters, next to the hand.');
  await openHand(page, 'second');
  await hoverShot(page, FEATURE, 'suspended-hover', 'Hover on the suspended card.', card);
  await card.click();
  await pointerAway(page);
  await shot(page, FEATURE, 'suspended-click', 'A click says when the card is cast.');
  await viewerSeat(page).locator('.exile-zone .pile').click();
  await expect(page.locator('.exile-list')).toContainText('3 time counters');
  await shot(page, FEATURE, 'suspended-pile', 'The exile list names the time counters.');
  await page.locator('.exile-list .gy-close').click();
  await passUntil(page, (view) => view.turnNumber === 3 && view.stack.length > 0);
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'suspend-upkeep', 'The upkeep trigger removes a time counter.');
  await resolveStack(page);
  await switchPov(page, me.toString());
  await expect(outsideCard(page, 'Synthetic Omen')).toContainText('Suspended: 2');
  await passUntil(page, (view) => view.turnNumber === 7 && view.stack.length > 0);
  await passUntilRequest(page, 'chooseOptional');
  await pointerAway(page);
  await shot(page, FEATURE, 'suspend-cast', 'The last counter is gone: cast the card for free.');
  await page.getByRole('button', { name: /^(Yes|Cast)/ }).click();
  await expect(page.locator('.stack-panel')).toContainText('Synthetic Omen');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'suspend-stack',
    'The spell is on the stack and nothing was paid for it.',
  );
});

test('champion exiles a creature that is clicked on the table', async ({ page }) => {
  await startScene(page, CHAMPION_DECK, {
    hand: ['elder'],
    battlefield: ['forest', 'forest', 'forest'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  await clickHandCard(page, 'Synthetic Elder');
  await autoPay(page);
  await passUntilRequest(page, 'payUnless');
  await pointerAway(page);
  await shot(page, FEATURE, 'champion-ask', 'Champion: exile another creature or lose this one.');
  const pay = page.getByRole('dialog').getByRole('button', { name: /exile/i });
  await hoverShot(page, FEATURE, 'champion-ask-hover', 'Hover on the choice to exile one.', pay);
  const decline = page.getByRole('button', { name: 'Sacrifice Synthetic Elder' });
  await hoverShot(page, FEATURE, 'champion-decline-hover', 'Declining says it.', decline);
  await pay.click();
  await waitForRequest(page, 'choosePermanent');
  await expect(status(page)).toHaveText(/click the permanent to exile/);
  await pointerAway(page);
  await shot(page, FEATURE, 'champion-pick', 'The creature to exile is a click on the table.');
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'champion-pick-hover', 'Hover on the creature to exile.', runt);
  await runt.click();
  await expect(runt).toHaveCount(0);
  await pointerAway(page);
  await shot(page, FEATURE, 'champion-done', 'The champion stays and the creature is exiled.');
});

test('hideaway hides a card and plays it later', async ({ page }) => {
  const { me } = await startScene(page, CHAMPION_DECK, {
    hand: ['hollow'],
    battlefield: ['forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Hollow');
  await autoPay(page);
  await passUntilRequest(page, 'chooseLibraryCards');
  await pointerAway(page);
  await shot(page, FEATURE, 'hideaway-look', 'Hideaway: one of the top cards is exiled face down.');
  const card = page.getByRole('dialog').locator('.card-choice').first();
  await hoverShot(page, FEATURE, 'hideaway-look-hover', 'Hover on a card to hide.', card);
  await card.click();
  await pointerAway(page);
  await shot(page, FEATURE, 'hideaway-picked', 'One card is picked to be hidden.');
  await page.getByRole('dialog').locator('.btn2.pri').click();
  await waitForRequest(page, 'priority');
  await viewerSeat(page).locator('.exile-zone .pile').click();
  await pointerAway(page);
  await shot(page, FEATURE, 'hideaway-exile', 'Its player sees which card is hidden.');
  await page.locator('.exile-list .gy-close').click();
  await tile(page, 'viewer', 'Synthetic Hollow').click();
  await autoPay(page);
  await passUntilRequest(page, 'chooseOptional');
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'hideaway-play', 'The hidden card may be played for free.');
});

test('delve exiles cards that are picked in the graveyard', async ({ page }) => {
  await startScene(page, CHAMPION_DECK, {
    hand: ['dig'],
    battlefield: ['forest', 'forest'],
    graveyard: ['forest', 'forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Dig');
  await waitForRequest(page, 'chooseGraveyardCards');
  await pointerAway(page);
  await shot(page, FEATURE, 'delve', 'Delve: the cards of the graveyard can pay for the spell.');
  const cards = page.getByRole('dialog').locator('.card-choice');
  await hoverShot(page, FEATURE, 'delve-hover', 'Hover on a card to exile.', cards.first());
  for (let i = 0; i < 3; i++) await cards.nth(i).click();
  await pointerAway(page);
  await shot(page, FEATURE, 'delve-picked', 'Three cards are picked.');
  await page.getByRole('dialog').locator('.btn2.pri').click();
  await waitForRequest(page, 'payMana');
  await pointerAway(page);
  await shot(page, FEATURE, 'delve-pay', 'The cost left counts the exiled cards.');
});

test('recover asks to pay for the card in the graveyard', async ({ page }) => {
  await startScene(page, SUSPEND_DECK, {
    hand: ['smother'],
    battlefield: ['mountain', 'pupa'],
    graveyard: ['salve'],
  });
  await clickHandCard(page, 'Synthetic Smother');
  await waitForRequest(page, 'chooseTargets');
  await tile(page, 'viewer', 'Synthetic Pupa').click();
  await waitForRequest(page, 'priority');
  await passUntilRequest(page, 'payUnless');
  await pointerAway(page);
  await shot(page, FEATURE, 'recover', 'Recover: pay to return the card, or it is exiled.');
  const pay = page.getByRole('dialog').getByRole('button', { name: /^Pay/ });
  await hoverShot(page, FEATURE, 'recover-hover', 'Hover on the choice to pay.', pay);
});

test('ripple shows the cards and casts the ones with the same name', async ({ page }) => {
  await startScene(page, RIPPLE_DECK, { hand: ['wavelet'], battlefield: ['mountain'] });
  await clickHandCard(page, 'Synthetic Wavelet');
  await autoPay(page);
  await passUntilRequest(page, 'chooseOptional');
  await pointerAway(page);
  await shot(page, FEATURE, 'ripple-may', 'Ripple: the player may reveal the top cards.');
  await page.getByRole('button', { name: /^Yes/ }).click();
  await pointerAway(page);
  await shot(page, FEATURE, 'ripple-cards', 'A revealed card with the same name may be cast.');
  await page
    .getByRole('button', { name: /^(Yes|Cast)/ })
    .first()
    .click();
  await expect(page.getByRole('dialog')).toContainText('Cast Synthetic Wavelet?');
  await expect(page.locator('.stack-panel .stk')).toHaveCount(3);
  await pointerAway(page);
  await shot(page, FEATURE, 'ripple-next', 'Each other card is asked for in turn.');
});
