import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { openHand } from '../e2e/hand';
import { fillStartForm } from '../e2e/start_form';
import {
  clickHandCard,
  currentView,
  enableFullControl,
  keepEveryHand,
  life,
  passUntil,
  passUntilRequest,
  resolveStack,
  resolveWhatWasCast,
  seedDeck,
  sendDecision,
  switchPov,
  syncCards,
  tile,
  viewerSeat,
  waitForRequest,
} from '../e2e/table_helpers';
import type { FullView } from '../src/generated/FullView';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'combinations';
const REGENT_DECK = 'Verify Regent Deck';
const COMBAT_DECK = 'Verify Combat Corners Deck';
const PILE_DECK = 'Verify Pile Corners Deck';
const COPY_DECK = 'Verify Copy Corners Deck';
const MANA_DECK = 'Verify Mana Corners Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await request.post('/api/decks', {
    data: {
      name: REGENT_DECK,
      format: 'commander',
      text: 'Commander\n1 Synthetic Veiled Regent\nDeck\n99 Synthetic Forest',
    },
  });
  await seedDeck(
    request,
    COMBAT_DECK,
    ['20 Synthetic Breakwater', '20 Synthetic Enticement', '20 Synthetic Forest'].join('\n'),
  );
  await seedDeck(
    request,
    PILE_DECK,
    ['20 Synthetic Glutton', '20 Synthetic Pallbearer', '20 Synthetic Dress Rehearsal'].join('\n'),
  );
  await seedDeck(
    request,
    COPY_DECK,
    ['20 Synthetic Orator', '20 Synthetic Mimeograph', '20 Synthetic Purifier'].join('\n'),
  );
  await seedDeck(request, MANA_DECK, ['30 Synthetic Rootcaller', '30 Synthetic Forest'].join('\n'));
});

const fullView = async (page: Page) => (await currentView(page)) as FullView;

async function attackWith(page: Page, seat: number, name: string) {
  await passUntil(page, (view) => view.step === 'declareAttackers' && view.activePlayer === seat);
  await waitForRequest(page, 'declareAttackers');
  await tile(page, 'viewer', name).click();
  await page.getByRole('button', { name: /^Attack/ }).click();
}

test('a commander is offered for its dash cost and face down', async ({ page }) => {
  await page.goto('/');
  await fillStartForm(page, Array<string>(4).fill(REGENT_DECK), { seed: 2, format: 'commander' });
  await page.getByRole('button', { name: 'Start Game' }).click();
  await expect(page.locator('.table-screen')).toBeVisible({ timeout: 15000 });
  await keepEveryHand(page);
  const me = (await fullView(page)).activePlayer;
  await switchPov(page, me.toString());
  await enableFullControl(page, me);
  await expect.poll(async () => (await fullView(page)).step).toBe('preCombatMain');
  await switchPov(page, 'sandbox');
  for (const group of (await fullView(page)).players[me]?.hand ?? []) {
    await sendDecision(
      page,
      {
        action: 'moveObjects',
        fromZone: { kind: 'hand', seat: me },
        toZone: { kind: 'battlefield' },
        groupId: group.id,
        qty: group.qty,
      },
      true,
    );
  }
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'regent-offered', 'A commander with dash and morph, and seven lands.');
  const regent = page
    .getByRole('list', { name: 'Cards you can use from other zones' })
    .getByRole('button', { name: /^Synthetic Veiled Regent.*, in Command/ });
  await expect(regent).toBeVisible({ timeout: 10000 });
  await openHand(page, 'second');
  await regent.click();
  const dialog = page.getByRole('dialog', { name: 'Choose face' });
  await expect(dialog.getByRole('radio', { name: /Dash/ })).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'regent-choice', 'The ways to cast the commander that can be paid.');
  const faceDown = dialog.getByRole('radio', { name: /Face down/ });
  await hoverShot(page, FEATURE, 'regent-choice-hover', 'Hover on face down.', faceDown, dialog);
  await faceDown.click();
  await dialog.locator('.btn2.pri').click();
  await page.getByRole('button', { name: 'Auto pay' }).click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await expect(viewerSeat(page).locator('.bf-tile.face-down')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'regent-face-down', 'The commander is on the battlefield face down.');
});

test('combat damage goes to the creature that takes it instead', async ({ page }) => {
  const { me, opp } = await startScene(page, COMBAT_DECK, {
    creatures: ['Hill Runner'],
    otherBattlefield: ['breakwater'],
  });
  const before = await life(page, opp);
  await attackWith(page, me, 'Hill Runner');
  await passUntil(page, (view) => view.step === 'postCombatMain');
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'redirected',
    'The damage is on the wall, and the player lost no life.',
  );
  expect(await life(page, opp)).toBe(before);
});

test('a stolen attacker leaves the combat', async ({ page }) => {
  const { me, opp } = await startScene(page, COMBAT_DECK, {
    creatures: ['Hill Runner'],
    otherHand: ['enticement'],
  });
  await attackWith(page, me, 'Hill Runner');
  await pointerAway(page);
  await shot(page, FEATURE, 'stolen-attack', 'The creature attacks.');
  await passUntil(page, (view) => view.step === 'declareAttackers' && view.priorityPlayer === opp);
  await switchPov(page, opp.toString());
  await clickHandCard(page, 'Synthetic Enticement');
  await waitForRequest(page, 'chooseTargets');
  await page.locator('.target-legal').first().click();
  await resolveWhatWasCast(page);
  await switchPov(page, opp.toString());
  await expect(tile(page, 'viewer', 'Hill Runner')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'stolen', 'The creature changed sides and attacks no more.');
  expect(
    (await currentView(page))?.battlefield.some((group) => group.state.attacking !== null),
  ).toBe(false);
  await switchPov(page, me.toString());
});

test('a creature sacrifices another one of its own pile', async ({ page }) => {
  const { me } = await startScene(page, PILE_DECK, {
    battlefield: ['glutton', 'glutton'],
  });
  const glutton = tile(page, 'viewer', 'Synthetic Glutton');
  await pointerAway(page);
  await shot(page, FEATURE, 'pile-sacrifice', 'A pile of two creatures that eat each other.');
  await hoverShot(page, FEATURE, 'pile-sacrifice-hover', 'Hover on the pile.', glutton);
  await glutton.click();
  const ability = page.getByRole('button', { name: /^ability: Sacrifice another creature/ });
  await ability.click();
  await expect.poll(async () => (await currentView(page))?.stack.length).toBe(1);
  await resolveStack(page);
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'pile-sacrificed', 'One is left, and its controller gained life.');
  expect(await life(page, me)).toContain('23');
});

test('each creature of a pile sees one of them sacrificed', async ({ page }) => {
  const { me } = await startScene(page, PILE_DECK, {
    battlefield: ['pallbearer', 'pallbearer'],
  });
  await tile(page, 'viewer', 'Synthetic Pallbearer').click();
  await page.getByRole('button', { name: /^ability: .*Sacrifice a creature/ }).click();
  await waitForRequest(page, 'chooseSacrifice');
  await page
    .locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Pallbearer' })
    .last()
    .click();
  await page.getByRole('button', { name: 'Sacrifice 1' }).click();
  await page.locator('.pass-btn', { hasText: 'Sacrifice' }).click();
  await expect.poll(async () => (await currentView(page))?.stack.length).toBeGreaterThan(0);
  await pointerAway(page);
  await shot(page, FEATURE, 'pile-mourns', 'Two triggers for one sacrificed creature of the pile.');
  await page.getByRole('button', { name: /^Confirm/ }).click();
  await expect.poll(async () => (await currentView(page))?.stack.length).toBe(3);
  await resolveStack(page);
  await switchPov(page, me.toString());
  expect(await life(page, me)).toContain('27');
});

test('a second Role of the same kind replaces the first one', async ({ page }) => {
  const { me } = await startScene(page, PILE_DECK, {
    hand: ['rehearsal', 'rehearsal'],
    creatures: ['Hill Runner'],
  });
  for (let cast = 0; cast < 2; cast++) {
    await clickHandCard(page, 'Synthetic Dress Rehearsal');
    await waitForRequest(page, 'chooseTargets');
    await page.locator('.target-legal').first().click();
    await resolveWhatWasCast(page);
    await switchPov(page, me.toString());
  }
  await pointerAway(page);
  await shot(page, FEATURE, 'same-role', 'The creature has one Role and is 3/4.');
  await expect(tile(page, 'viewer', 'Hill Runner')).toContainText('3/4');
});

test('a copy of a planeswalker enters with its loyalty', async ({ page }) => {
  const { me } = await startScene(page, COPY_DECK, {
    hand: ['mimeograph'],
    battlefield: ['orator'],
  });
  await clickHandCard(page, 'Synthetic Mimeograph');
  await waitForRequest(page, 'chooseTargets');
  await page.locator('.target-legal').first().click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'walker-copy', 'The planeswalker and its copy have 4 loyalty each.');
  const walkers = (await currentView(page))?.battlefield ?? [];
  expect(walkers.reduce((sum, group) => sum + Number(group.qty), 0)).toBe(2);
});

test('a spell is exiled when no card can go to a graveyard', async ({ page }) => {
  const { me } = await startScene(page, COPY_DECK, {
    hand: ['mimeograph'],
    battlefield: ['orator', 'purifier'],
  });
  await clickHandCard(page, 'Synthetic Mimeograph');
  await waitForRequest(page, 'chooseTargets');
  await page.locator('.target-legal').first().click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'spell-exiled', 'The spell is in exile and the graveyard is empty.');
  const seen = await currentView(page);
  expect(seen?.players[me]?.graveyard).toHaveLength(0);
  expect(seen?.exile).toHaveLength(1);
});

test('a trigger of a land that adds mana waits on the stack, and then asks for the color', async ({
  page,
}) => {
  const { me } = await startScene(page, MANA_DECK, {
    hand: ['forest'],
    battlefield: ['rootcaller'],
  });
  await clickHandCard(page, 'Synthetic Forest');
  await expect.poll(async () => (await currentView(page))?.stack.length).toBe(1);
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'land-mana-stack',
    'The trigger is on the stack, so players can respond.',
  );
  await passUntilRequest(page, 'chooseColorChoice');
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'land-mana-color', 'The trigger resolves and asks for the color.');
});
