import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  clickHandCard,
  creature,
  currentView,
  passUntil,
  passUntilRequest,
  resolveWhatWasCast,
  seedDeck,
  sendDecision,
  switchPov,
  syncCards,
  takeSeat,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import type { FullView } from '../src/generated/FullView';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'picks';
const SWEEP_DECK = 'Verify Sweep Deck';
const CHOICE_DECK = 'Verify One Permanent Deck';
const DAMAGE_DECK = 'Verify Damage Order Deck';
const PRISM_DECK = 'Verify Prism Deck';
const NAME_DECK = 'Verify Card Name Deck';
const AURA_DECK = 'Verify Tapped Aura Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, SWEEP_DECK, '30 Synthetic Culling\n30 Synthetic Forest');
  await seedDeck(request, NAME_DECK, '20 Synthetic Censor\n20 Synthetic Forest');
  await seedDeck(request, AURA_DECK, '30 Synthetic Rampart\n30 Synthetic Forest');
  await seedDeck(
    request,
    CHOICE_DECK,
    ['20 Synthetic Homebody', '20 Synthetic Kindling', '20 Synthetic Double Toll'].join('\n'),
  );
  await seedDeck(
    request,
    DAMAGE_DECK,
    ['20 Synthetic Gauze', '20 Synthetic Bruiser', '20 Synthetic Forest'].join('\n'),
  );
  await seedDeck(
    request,
    PRISM_DECK,
    ['15 Synthetic Lens', '15 Synthetic Glowcap', '15 Synthetic Forest', '15 Synthetic Stag'].join(
      '\n',
    ),
  );
});

const fullView = async (page: Page) => (await currentView(page)) as FullView;

async function token(page: Page, seat: number, name: string, qty = 1) {
  await sendDecision(
    page,
    { action: 'createTokens', seat, definition: creature(name, 2), qty: qty.toString() },
    true,
  );
}

const status = (page: Page) => page.locator('.pass-status');

test('one target for each opponent, and the first opponent is left out', async ({ page }) => {
  const { me, opp, third } = await startScene(page, SWEEP_DECK, { hand: ['culling'], seats: 3 });
  await token(page, opp, 'Hill Runner');
  await token(page, third, 'River Runner');
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Culling');
  await waitForRequest(page, 'chooseTargets');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'each-opponent-first',
    'One creature of each opponent can be a target, and No target takes none at all.',
  );
  const none = page.getByRole('button', { name: 'No target' });
  await hoverShot(page, FEATURE, 'no-target-hover', 'The hover state of No target.', none);
  await page.locator('.target-legal', { hasText: 'River Runner' }).click();
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'each-opponent-second',
    'Only the creature of the second opponent is a target, and Done leaves the first one out.',
  );
  await page.getByRole('button', { name: /^Done/ }).click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'each-opponent-done', 'Only the creature of the second one is gone.');
  const names = (await fullView(page)).battlefield.map((group) => group.state.controller);
  expect(names).toEqual([opp]);
});

test('an effect asks which creature goes back to the hand', async ({ page }) => {
  const { me } = await startScene(page, CHOICE_DECK, {
    hand: ['homebody'],
    creatures: ['Hill Runner', 'River Runner'],
  });
  await clickHandCard(page, 'Synthetic Homebody');
  await passUntilRequest(page, 'choosePermanent');
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'return-one', 'Each creature that can go back to the hand glows.');
  const runner = tile(page, 'viewer', 'River Runner');
  await hoverShot(page, FEATURE, 'return-one-hover', 'Hover on one of them.', runner);
  await runner.click();
  await expect(runner).toHaveCount(0);
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'returned-one', 'Only the creature that was clicked is gone.');
  await expect(tile(page, 'viewer', 'Hill Runner')).toHaveCount(1);
});

test('an effect asks which creature gets the counter', async ({ page }) => {
  const { me } = await startScene(page, CHOICE_DECK, {
    hand: ['kindling'],
    creatures: ['Hill Runner', 'River Runner'],
  });
  await clickHandCard(page, 'Synthetic Kindling');
  await passUntilRequest(page, 'choosePermanent');
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'counter-on-one', 'The player clicks the creature for the counters.');
  await tile(page, 'viewer', 'Hill Runner').click();
  await expect(tile(page, 'viewer', 'Hill Runner')).toContainText('5/6');
  await expect(tile(page, 'viewer', 'River Runner')).toContainText('2/3');
});

test('a double-faced card is named by its front face', async ({ page }) => {
  const { me } = await startScene(page, NAME_DECK, { hand: ['censor'] });
  await clickHandCard(page, 'Synthetic Censor');
  await passUntilRequest(page, 'chooseNamed');
  await switchPov(page, me.toString());
  const dialog = page.locator('.named-choice-dialog');
  await dialog.getByRole('textbox', { name: 'Card name' }).fill('Synthetic Da');
  const face = dialog.getByRole('button', { name: /^Synthetic Day / });
  await expect(face).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'name-front-face', 'The search finds the front face of the card.');
  await hoverShot(page, FEATURE, 'name-front-face-hover', 'Hover on the name.', face, dialog);
  await face.click();
  await expect(dialog).toBeHidden();
  const censor = tile(page, 'viewer', 'Synthetic Censor');
  await expect(censor.locator('.badge-chosen')).toHaveText('Chosen: Synthetic Day');
  await pointerAway(page);
  await shot(page, FEATURE, 'named-front-face', 'The permanent shows the chosen name.');
});

test('a cost of two creatures takes them from a pile, and never more', async ({ page }) => {
  const { me } = await startScene(page, CHOICE_DECK, { hand: ['doubleToll'] });
  await token(page, me, 'Hill Runner', 5);
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Double Toll');
  await waitForRequest(page, 'chooseSacrifice');
  const runners = tile(page, 'viewer', 'Hill Runner');
  await runners.click();
  const howMany = page.getByRole('dialog', { name: 'Sacrifice Hill Runner' });
  await pointerAway(page);
  await shot(page, FEATURE, 'sacrifice-two', 'The dialog stops at the two that the cost takes.');
  const confirm = howMany.getByRole('button', { name: 'Sacrifice 2' });
  await hoverShot(page, FEATURE, 'sacrifice-two-hover', 'The hover state.', confirm, howMany);
  await confirm.click();
  await expect(status(page)).toHaveText('Sacrifice 2: creature (2/2 chosen)');
});

test('the player who is hit orders the effects that change the damage', async ({ page }) => {
  const { me, opp } = await startScene(page, DAMAGE_DECK, {
    creatures: ['Hill Runner', 'River Runner'],
    otherBattlefield: ['gauze', 'bruiser'],
  });
  await passUntil(page, (view) => view.activePlayer === opp);
  await passUntil(page, (view) => view.activePlayer === me && view.step === 'declareAttackers');
  await waitForRequest(page, 'declareAttackers');
  await tile(page, 'viewer', 'Hill Runner').click();
  await tile(page, 'viewer', 'River Runner').click();
  await page.getByRole('button', { name: /^Attack/ }).click();
  await passUntil(page, (view) => view.step === 'combatDamage');
  await waitForRequest(page, 'chooseReplacement');
  await switchPov(page, opp.toString());
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'damage-order',
    'Two effects change the combat damage, so the player who is hit clicks the one to apply first.',
  );
  const gauze = tile(page, 'viewer', 'Synthetic Gauze');
  await hoverShot(page, FEATURE, 'damage-order-hover', 'Hover on one of the two effects.', gauze);
  await gauze.click();
  await expect.poll(async () => (await fullView(page)).players[opp]?.life).toBe('16');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'damage-ordered',
    'One answer counted for both attackers: each dealt (2 - 1) x 2.',
  );
});

test('a trigger that adds mana asks for the color at once', async ({ page }) => {
  const { me } = await startScene(page, PRISM_DECK, { battlefield: ['glowcap', 'forest'] });
  await tile(page, 'viewer', 'Synthetic Forest').click();
  await waitForRequest(page, 'chooseColorChoice');
  await pointerAway(page);
  await shot(page, FEATURE, 'mana-trigger-color', 'The land is tapped, and the trigger asks.');
  expect((await fullView(page)).stack).toHaveLength(0);
  await page.getByRole('button', { name: /red/i }).first().click();
  const confirm = page.getByRole('button', { name: /^(Confirm|Add)/ });
  if (await confirm.count()) await confirm.first().click();
  await expect
    .poll(async () => Object.values((await fullView(page)).players[me]?.manaPool ?? {}))
    .toContain('1');
  await pointerAway(page);
  await shot(page, FEATURE, 'mana-trigger-added', 'Both the green and the red mana are there.');
});

test('a cast can be cancelled after a mana ability drew a card', async ({ page }) => {
  const { me } = await startScene(page, PRISM_DECK, {
    hand: ['stag'],
    battlefield: ['lens', 'forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Stag');
  await waitForRequest(page, 'payMana');
  await tile(page, 'viewer', 'Synthetic Lens').click();
  await waitForRequest(page, 'chooseColorChoice');
  await page.getByRole('button', { name: /red/i }).first().click();
  const confirm = page.getByRole('button', { name: /^(Confirm|Add)/ });
  if (await confirm.count()) await confirm.first().click();
  await waitForRequest(page, 'payMana');
  const held = (await fullView(page)).players[me]?.hand.length;
  await pointerAway(page);
  await shot(page, FEATURE, 'cancel-after-draw', 'The Lens drew a card during the payment.');
  await page.getByRole('button', { name: /^Cancel/ }).click();
  await waitForRequest(page, 'priority');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'cancelled-after-draw',
    'The spell is back in the hand, and the drawn card and the mana stay.',
  );
  expect((await fullView(page)).players[me]?.hand.length).toBeGreaterThanOrEqual(held ?? 0);
});

test('a tapped creature leaves room for the card attached to it', async ({ page }) => {
  const { me } = await startScene(page, AURA_DECK, {
    hand: ['rampart'],
    creatures: ['Hill Runner', 'River Runner', 'Marsh Runner'],
  });
  await clickHandCard(page, 'Synthetic Rampart');
  await waitForRequest(page, 'chooseTargets');
  const river = tile(page, 'viewer', 'River Runner');
  await river.click();
  await resolveWhatWasCast(page);
  await passUntil(page, (view) => view.activePlayer !== me);
  await passUntil(page, (view) => view.activePlayer === me && view.step === 'declareAttackers');
  await waitForRequest(page, 'declareAttackers');
  for (const name of ['Hill Runner', 'River Runner', 'Marsh Runner'])
    await tile(page, 'viewer', name).click();
  await page.getByRole('button', { name: /^Attack/ }).click();
  await switchPov(page, me.toString());
  await expect(river).toHaveClass(/tapped/);
  await pointerAway(page);
  await page.waitForTimeout(600);
  await shot(
    page,
    FEATURE,
    'tapped-with-aura',
    'The Aura of the tapped creature stands free of the creature beside it.',
    page.locator('.viewer-seat-area'),
  );
  const strip = await river.locator('.bf-attach').boundingBox();
  const tiles = await page.locator('.viewer-seat-area .bf-tile .face').all();
  const boxes = await Promise.all(tiles.map((face) => face.boundingBox()));
  const own = await river.locator('.face').first().boundingBox();
  const covered = boxes.filter(
    (box) =>
      box && strip && own && box.x !== own.x && box.x < strip.x && box.x + box.width > strip.x + 1,
  );
  expect(covered).toHaveLength(0);
});
