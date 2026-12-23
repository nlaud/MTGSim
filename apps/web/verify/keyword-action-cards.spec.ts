import { expect, test } from '../e2e/fixtures';
import {
  clickHandCard,
  passUntilRequest,
  resolveWhatWasCast,
  seedDeck,
  switchPov,
  syncCards,
  tile,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { castAndResolve, pointerAway, startScene } from './scene';

const FEATURE = 'keyword-action-cards';
const DISCOVER_DECK = 'Verify Discover Deck';
const FACE_DOWN_DECK = 'Verify Cloak Dread Deck';
const TOKEN_DECK = 'Verify Incubate Recruit Deck';
const SCHEME_DECK = 'Verify Villainous Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DISCOVER_DECK, '10 Synthetic Delve\n30 Synthetic Squire');
  await seedDeck(
    request,
    FACE_DOWN_DECK,
    '5 Synthetic Shroud\n5 Synthetic Dread\n20 Synthetic Squire',
  );
  await seedDeck(
    request,
    TOKEN_DECK,
    '10 Synthetic Clutch\n10 Synthetic Enlist\n20 Synthetic Mountain\n10 Synthetic Squire',
  );
  await seedDeck(request, SCHEME_DECK, '20 Synthetic Scheme\n20 Synthetic Squire');
});

test('discover: cast the card, or put it into the hand', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, DISCOVER_DECK, { hand: ['delve'] });
  await clickHandCard(page, 'Synthetic Delve');
  await passUntilRequest(page, 'chooseEffectOption');
  const dialog = page.getByRole('dialog', { name: /Discover/ });
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'discover-choice',
    'Discover names the card and asks to cast it or keep it.',
  );
  const buttons = dialog.locator('.vote-option-btn');
  await hoverShot(
    page,
    FEATURE,
    'discover-cast-hover',
    'Hover on casting it.',
    buttons.nth(0),
    dialog,
  );
  await hoverShot(
    page,
    FEATURE,
    'discover-hand-hover',
    'Hover on the hand.',
    buttons.nth(1),
    dialog,
  );
  await buttons.nth(0).click();
  await expect(dialog).toBeHidden();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
});

test('villainous choice: the opponent reads both options', async ({ page }) => {
  test.setTimeout(120_000);
  const { opp } = await startScene(page, SCHEME_DECK, { hand: ['scheme'] });
  await clickHandCard(page, 'Synthetic Scheme');
  await passUntilRequest(page, 'chooseTargets');
  await page.getByRole('button', { name: `Seat ${(opp + 1).toString()} information` }).click();
  await passUntilRequest(page, 'chooseEffectOption');
  const dialog = page.getByRole('dialog', { name: /villainous choice/i });
  await expect(dialog).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'villainous-choice', 'The villainous choice lists both options.');
  const option = dialog.getByRole('button').first();
  await hoverShot(page, FEATURE, 'villainous-choice-hover', 'Hover on one option.', option, dialog);
  await option.click();
  await expect(dialog).toBeHidden();
});

test('cloak: a face-down creature with ward', async ({ page }) => {
  test.setTimeout(120_000);
  const { me, opp } = await startScene(page, FACE_DOWN_DECK, { hand: ['shroud'] });
  await castAndResolve(page, me, 'Synthetic Shroud');
  const hidden = tile(page, 'viewer', 'Face-down 2/2');
  await expect(hidden.locator('.kw-icon[data-keyword="ward"]')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'cloak-controller', 'The cloaked card is a face-down 2/2 with ward.');
  await hoverShot(
    page,
    FEATURE,
    'cloak-hover',
    'Hover shows the hidden card to its controller, with its ward.',
    hidden,
    page.locator('body'),
  );
  await switchPov(page, opp.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'cloak-opponent', 'The opponent sees a face-down 2/2 and its ward.');
});

test('manifest dread: one of the top two cards goes face down', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, FACE_DOWN_DECK, { hand: ['dread'] });
  await clickHandCard(page, 'Synthetic Dread');
  await passUntilRequest(page, 'choosePile');
  const dialog = page.getByRole('dialog');
  await pointerAway(page);
  await shot(page, FEATURE, 'manifest-dread-choice', 'Manifest dread shows the top two cards.');
  const card = dialog.getByRole('button').first();
  await hoverShot(
    page,
    FEATURE,
    'manifest-dread-card-hover',
    'Hover on a card that can be manifested.',
    card,
    dialog,
  );
  await card.click();
  await switchPov(page, me.toString());
  await expect(tile(page, 'viewer', 'Face-down 2/2')).toBeVisible();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'manifest-dread-done',
    'The picked card is face down, and the other is in the graveyard.',
  );
});

test('incubate: the Incubator token transforms with a click', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, TOKEN_DECK, {
    battlefield: ['mountain', 'mountain'],
    hand: ['clutch'],
  });
  await castAndResolve(page, me, 'Synthetic Clutch');
  const incubator = tile(page, 'viewer', 'Incubator');
  await expect(incubator).toBeVisible();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'incubator',
    'Incubate 2 makes an Incubator token with two +1/+1 counters.',
  );
  await hoverShot(page, FEATURE, 'incubator-hover', 'Hover on the token.', incubator);
  await incubator.click();
  await passUntilRequest(page, 'payMana');
  await pointerAway(page);
  await shot(page, FEATURE, 'incubator-pay', 'A click asks for the {2} of its ability.');
  await page
    .getByRole('button', { name: /auto|pay/i })
    .first()
    .click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await expect(tile(page, 'viewer', 'Phyrexian')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'incubator-transformed', 'The token is a 2/2 Phyrexian creature now.');
});

test('recruit: draw, discard, and a Soldier for a nonland card', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startScene(page, TOKEN_DECK, { hand: ['enlist', 'squire'] });
  await clickHandCard(page, 'Synthetic Enlist');
  await passUntilRequest(page, 'discardToHandSize');
  await pointerAway(page);
  await shot(page, FEATURE, 'recruit-discard', 'Recruit: the hand asks for a discard.');
  await page.locator('.hand .hand-card[aria-label^="Synthetic Squire"]').first().click();
  await page.getByRole('button', { name: 'Confirm', exact: true }).click();
  await switchPov(page, me.toString());
  await expect(tile(page, 'viewer', 'Soldier')).toBeVisible();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'recruit-done',
    'A nonland card was discarded, so a Soldier token joined.',
  );
});
