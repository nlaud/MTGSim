import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { openHand } from '../e2e/hand';
import {
  clickHandCard,
  passUntil,
  passUntilRequest,
  resolveWhatWasCast,
  seedDeck,
  syncCards,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-zones';
const HAND_DECK = 'Verify Ninjutsu Deck';
const MORPH_DECK = 'Verify Megamorph Deck';
const GRAVEYARD_DECK = 'Verify Dredge Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    MORPH_DECK,
    [
      '10 Synthetic Husk',
      '10 Synthetic Revenant',
      '10 Synthetic Reed Kami',
      '30 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    HAND_DECK,
    [
      '10 Synthetic Infiltrator',
      '10 Synthetic Cipherer',
      '10 Synthetic Revenant',
      '10 Synthetic Forest',
      '10 Synthetic Mountain',
    ].join('\n'),
  );
  await seedDeck(
    request,
    GRAVEYARD_DECK,
    [
      '10 Synthetic Burrower',
      '10 Synthetic Hymn',
      '10 Synthetic Revenant',
      '10 Synthetic Study',
      '10 Synthetic Smother',
      '10 Synthetic Forest',
      '10 Synthetic Mountain',
    ].join('\n'),
  );
});

const status = (page: Page) => page.locator('.pass-status');

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

const handCard = (page: Page, name: string) =>
  page.locator(`.hand .hand-card[aria-label^="${name}"]`).first();

test('ninjutsu returns an unblocked attacker that is clicked on the table', async ({ page }) => {
  await startScene(page, HAND_DECK, {
    hand: ['infiltrator', 'forest'],
    battlefield: ['mountain'],
    creatures: ['Verify Goat', 'Verify Ogre'],
  });
  await passUntil(page, (view) => view.step === 'declareAttackers');
  await waitForRequest(page, 'declareAttackers');
  await tile(page, 'viewer', 'Verify Goat').click();
  await tile(page, 'viewer', 'Verify Ogre').click();
  await page.getByRole('button', { name: 'Attack (2)' }).click();
  await passUntil(page, (view) => view.step === 'declareBlockers');
  await waitForRequest(page, 'priority');
  await openHand(page);
  const ninja = handCard(page, 'Synthetic Infiltrator');
  await expect(ninja).toHaveClass(/activatable/);
  await pointerAway(page);
  await openHand(page);
  await shot(page, FEATURE, 'ninjutsu', 'Ninjutsu: the card in hand glows after blocks.');
  await ninja.click();
  const dialog = page.getByRole('dialog');
  await expect(dialog).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'ninjutsu-menu', 'The card offers its ninjutsu ability.', dialog);
  const ability = dialog.getByRole('button', { name: /Ninjutsu/ });
  await hoverShot(page, FEATURE, 'ninjutsu-menu-hover', 'Hover on the ability.', ability, dialog);
  await ability.click();
  await expect(status(page)).toHaveText(/return/);
  const goat = tile(page, 'viewer', 'Verify Goat');
  await pointerAway(page);
  await shot(page, FEATURE, 'ninjutsu-return', 'The attacker to return is a click on the table.');
  await hoverShot(page, FEATURE, 'ninjutsu-return-hover', 'Hover on the attacker.', goat);
  await goat.click();
  await autoPay(page);
  await resolveWhatWasCast(page);
  await expect(tile(page, 'viewer', 'Synthetic Infiltrator')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'ninjutsu-attacks', 'The ninja is on the table, tapped and attacking.');
});

test('transmute finds a card with the same mana value', async ({ page }) => {
  await startScene(page, HAND_DECK, {
    hand: ['cipherer', 'mountain'],
    battlefield: ['forest'],
  });
  await openHand(page);
  await handCard(page, 'Synthetic Cipherer').click();
  const dialog = page.getByRole('dialog');
  const ability = dialog.getByRole('button', { name: /Transmute/ });
  await pointerAway(page);
  await shot(page, FEATURE, 'transmute-menu', 'The card in hand offers transmute.', dialog);
  await hoverShot(page, FEATURE, 'transmute-menu-hover', 'Hover on transmute.', ability, dialog);
  await ability.click();
  await autoPay(page);
  await passUntilRequest(page, 'chooseLibraryCards');
  await pointerAway(page);
  await shot(page, FEATURE, 'transmute-search', 'Only cards with that mana value can be taken.');
});

test('a face-down permanent turns up for a discarded card', async ({ page }) => {
  await startScene(page, MORPH_DECK, {
    hand: ['husk', 'revenant', 'kami'],
    battlefield: ['forest', 'forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Husk');
  const face = page.getByRole('dialog', { name: /Choose face/ });
  await face.getByRole('radio', { name: /Face down/ }).click();
  await face
    .getByRole('button', { name: /confirm|choose|cast/i })
    .first()
    .click();
  await autoPay(page);
  await resolveWhatWasCast(page);
  const faceDown = page.locator('.viewer-seat-area .bf-tile.face-down');
  await expect(faceDown).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'morph-cost', 'The badge says the cost to turn the card up.');
  await hoverShot(page, FEATURE, 'morph-cost-hover', 'Hover on the face-down permanent.', faceDown);
  await faceDown.click();
  await waitForRequest(page, 'chooseHandCards');
  await openHand(page);
  const spirit = handCard(page, 'Synthetic Revenant');
  await pointerAway(page);
  await shot(page, FEATURE, 'morph-discard', 'The card to discard is a click in the hand.');
  await hoverShot(page, FEATURE, 'morph-discard-hover', 'Hover on a card to discard.', spirit);
  await spirit.click();
  await pointerAway(page);
  const discard = page.getByRole('button', { name: /^Discard/ });
  await shot(page, FEATURE, 'morph-discard-picked', 'The card to discard is picked.');
  await hoverShot(page, FEATURE, 'morph-discard-button-hover', 'Hover on Discard.', discard);
  await discard.click();
  await expect(tile(page, 'viewer', 'Synthetic Husk')).toContainText('5/5');
  await pointerAway(page);
  await shot(page, FEATURE, 'megamorph', 'The permanent is face up with a +1/+1 counter.');
});

test('a draw can be replaced with a card that has dredge', async ({ page }) => {
  await startScene(page, GRAVEYARD_DECK, {
    hand: ['study', 'forest'],
    graveyard: ['burrower'],
  });
  await clickHandCard(page, 'Synthetic Study');
  await passUntilRequest(page, 'chooseGraveyardCards');
  const dialog = page.getByRole('dialog', { name: /Dredge/ });
  await expect(dialog).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'dredge', 'Dredge: the question shows the card in the graveyard.');
  const draw = dialog.getByRole('button', { name: /Draw a card/ });
  await hoverShot(page, FEATURE, 'dredge-draw-hover', 'Hover on Draw a card.', draw);
  const card = dialog.getByRole('checkbox', { name: /Synthetic Burrower/ });
  await hoverShot(page, FEATURE, 'dredge-card-hover', 'Hover on the card.', card);
  await card.click();
  await pointerAway(page);
  await shot(page, FEATURE, 'dredge-picked', 'The card is picked and the button says the mill.');
  const dredge = dialog.getByRole('button', { name: /^Dredge: mill 2 cards/ });
  await hoverShot(page, FEATURE, 'dredge-button-hover', 'Hover on the Dredge button.', dredge);
  await dredge.click();
  await expect(dialog).toBeHidden();
  await openHand(page);
  await expect(handCard(page, 'Synthetic Burrower')).toBeVisible();
  await pointerAway(page);
  await openHand(page);
  await shot(page, FEATURE, 'dredge-done', 'The card is in the hand and two cards are milled.');
});

test('a card with haunt haunts a creature that is clicked on the table', async ({ page }) => {
  await startScene(page, GRAVEYARD_DECK, {
    hand: ['revenant', 'smother', 'smother', 'forest'],
    battlefield: ['mountain'],
    creatures: ['Verify Goat', 'Verify Ogre'],
  });
  await clickHandCard(page, 'Synthetic Revenant');
  await autoPay(page);
  await passUntil(page, (view) => view.players.some((player) => player.life === '22'));
  await clickHandCard(page, 'Synthetic Smother');
  await tile(page, 'viewer', 'Synthetic Revenant').click();
  await waitForRequest(page, 'priority');
  await passUntilRequest(page, 'chooseTargets');
  const goat = tile(page, 'viewer', 'Verify Goat');
  await pointerAway(page);
  await shot(page, FEATURE, 'haunt', 'Haunt: the creature to haunt is a click on the table.');
  await hoverShot(page, FEATURE, 'haunt-hover', 'Hover on a creature that can be haunted.', goat);
  await goat.click();
  await waitForRequest(page, 'priority');
  await resolveWhatWasCast(page);
  await expect(goat).toContainText('Haunted');
  await pointerAway(page);
  await shot(page, FEATURE, 'haunted', 'The haunted creature has a badge.');
});

test('a player who resolved a spell with epic has a tag', async ({ page }) => {
  await startScene(page, GRAVEYARD_DECK, {
    hand: ['hymn', 'smother', 'forest'],
    battlefield: ['mountain'],
  });
  await clickHandCard(page, 'Synthetic Hymn');
  await autoPay(page);
  await resolveWhatWasCast(page);
  const tag = page.locator('.seat-tag.epic').first();
  await expect(tag).toHaveText('Casts no spells');
  await pointerAway(page);
  await shot(page, FEATURE, 'epic', 'The tag says that the player casts no more spells.');
  await hoverShot(page, FEATURE, 'epic-hover', 'Hover on the tag.', tag);
  await passUntil(
    page,
    (view) => view.turnNumber === 3 && view.step === 'upkeep' && view.stack.length > 0,
  );
  await pointerAway(page);
  await shot(page, FEATURE, 'epic-trigger', 'Its ability waits on the stack in the next upkeep.');
});
