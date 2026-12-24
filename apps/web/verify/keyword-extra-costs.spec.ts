import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  clickHandCard,
  life,
  passUntil,
  resolveStack,
  resolveWhatWasCast,
  seedDeck,
  switchPov,
  syncCards,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { openHand } from '../e2e/hand';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-extra-costs';
const SPELL_DECK = 'Verify Casualty Deck';
const LATER_DECK = 'Verify Plot Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    SPELL_DECK,
    [
      '12 Synthetic Echo',
      '12 Synthetic Compact',
      '12 Synthetic Platoon',
      '24 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    LATER_DECK,
    [
      '12 Synthetic Rustler',
      '12 Synthetic Daredevil',
      '12 Synthetic Wraithling // Synthetic Apparition',
      '24 Synthetic Forest',
    ].join('\n'),
  );
});

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

const dialog = (page: Page) => page.getByRole('dialog');

const outsideCard = (page: Page, name: string) =>
  page
    .getByRole('list', { name: 'Cards you can use from other zones' })
    .getByRole('button', { name: new RegExp(`^${name}`) });

test('casualty sacrifices a creature on the table and copies the spell', async ({ page }) => {
  const { me } = await startScene(page, SPELL_DECK, {
    hand: ['echo'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  await clickHandCard(page, 'Synthetic Echo');
  await expect(dialog(page)).toContainText('Casualty');
  await pointerAway(page);
  await shot(page, FEATURE, 'casualty', 'Casualty is a cost that the spell can have.');
  const casualty = dialog(page).getByRole('checkbox', { name: /Casualty/ });
  await hoverShot(page, FEATURE, 'casualty-hover', 'Hover on casualty.', casualty);
  await casualty.click();
  await dialog(page).locator('.btn2.pri').click();
  await waitForRequest(page, 'chooseSacrifice');
  await pointerAway(page);
  await shot(page, FEATURE, 'casualty-pick', 'The creature to sacrifice is a click on the table.');
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'casualty-pick-hover', 'Hover on the creature.', runt);
  await runt.click();
  await page.getByRole('button', { name: /^Sacrifice/ }).click();
  await expect(page.locator('.stack-panel .stk')).toHaveCount(2);
  await pointerAway(page);
  await shot(page, FEATURE, 'casualty-stack', 'The trigger that copies the spell is on the stack.');
  await resolveStack(page);
  await expect.poll(() => life(page, me)).toBe('26');
});

test('bargain sacrifices a token on the table', async ({ page }) => {
  const { me } = await startScene(page, SPELL_DECK, {
    hand: ['compact'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  await clickHandCard(page, 'Synthetic Compact');
  await expect(dialog(page)).toContainText('Bargain');
  await pointerAway(page);
  await shot(page, FEATURE, 'bargain', 'Bargain is a cost that the spell can have.');
  const bargain = dialog(page).getByRole('checkbox', { name: /Bargain/ });
  await hoverShot(page, FEATURE, 'bargain-hover', 'Hover on bargain.', bargain);
  await bargain.click();
  await dialog(page).locator('.btn2.pri').click();
  await waitForRequest(page, 'chooseSacrifice');
  await pointerAway(page);
  await shot(page, FEATURE, 'bargain-pick', 'The permanent to sacrifice is a click on the table.');
  await tile(page, 'viewer', 'Verify Whelp').click();
  await page.getByRole('button', { name: /^Sacrifice/ }).click();
  await pointerAway(page);
  await shot(page, FEATURE, 'bargain-stack', 'The bargained spell says so on the stack.');
  await resolveStack(page);
  await expect.poll(() => life(page, me)).toBe('27');
});

test('squad is paid any number of times', async ({ page }) => {
  await startScene(page, SPELL_DECK, {
    hand: ['platoon'],
    battlefield: ['forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Platoon');
  await expect(dialog(page)).toContainText('Squad');
  await pointerAway(page);
  await shot(page, FEATURE, 'squad', 'Squad is paid as many times as the player wants.');
  const more = dialog(page)
    .getByRole('button', { name: /more|increase|\+/i })
    .first();
  await hoverShot(page, FEATURE, 'squad-hover', 'Hover on paying it once more.', more);
  await more.click();
  await more.click();
  await pointerAway(page);
  await shot(page, FEATURE, 'squad-twice', 'The cost is paid twice.');
  await dialog(page).locator('.btn2.pri').click();
  await autoPay(page);
  await expect(page.locator('.stk-note')).toHaveText(/Squad x2/);
  await passUntil(page, (view) => view.stack.length === 1 && view.battlefield.length > 1);
  await pointerAway(page);
  await shot(page, FEATURE, 'squad-stack', 'The trigger that makes the copies.');
  await resolveStack(page);
  await expect(
    page.locator('.viewer-seat-area .bf-tile').filter({ hasText: 'Synthetic Platoon' }),
  ).toHaveCount(2);
  await pointerAway(page);
  await shot(page, FEATURE, 'squad-tokens', 'The creature and a pile of two copies of it.');
});

test('blitz gives haste and a sacrifice at the end of the turn', async ({ page }) => {
  const { me } = await startScene(page, LATER_DECK, {
    hand: ['daredevil'],
    battlefield: ['forest'],
  });
  await clickHandCard(page, 'Synthetic Daredevil');
  await pointerAway(page);
  await shot(page, FEATURE, 'blitz', 'The creature is cast for its mana cost or for blitz.');
  const blitz = dialog(page).getByRole('radio', { name: /Blitz/ });
  await hoverShot(page, FEATURE, 'blitz-hover', 'Hover on the blitz cost.', blitz);
  await blitz.click();
  await dialog(page).locator('.btn2.pri').click();
  await autoPay(page);
  await expect(page.locator('.stk-note')).toHaveText(/Blitz/);
  await resolveWhatWasCast(page);
  const daredevil = tile(page, 'viewer', 'Synthetic Daredevil');
  await expect(daredevil.locator('.kw-icon[data-keyword="haste"]')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'blitz-haste', 'The creature has the haste icon.');
  await passUntil(page, (view) => view.step === 'endStep' && view.stack.length > 0);
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'blitz-sacrifice', 'Its sacrifice is a trigger of the end step.');
  await resolveStack(page);
  await expect(daredevil).toHaveCount(0);
});

test('a plotted card waits next to the hand and is cast free later', async ({ page }) => {
  const { me } = await startScene(page, LATER_DECK, {
    hand: ['rustler'],
    battlefield: ['forest'],
  });
  await clickHandCard(page, 'Synthetic Rustler');
  const plot = dialog(page).getByRole('button', { name: /Plot/ });
  await expect(plot).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'plot-menu', 'The menu of the card offers to plot it.');
  await hoverShot(page, FEATURE, 'plot-menu-hover', 'Hover on the plot option.', plot);
  await plot.click();
  const autoPayButton = page.getByRole('button', { name: 'Auto pay' });
  const card = outsideCard(page, 'Synthetic Rustler');
  await expect(autoPayButton.or(card)).toBeVisible();
  if (await autoPayButton.isVisible()) await autoPayButton.click();
  await expect(card).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'plotted', 'The plotted card is next to the hand.');
  await openHand(page, 'second');
  await hoverShot(page, FEATURE, 'plotted-hover', 'Hover on the plotted card.', card);
  await card.click();
  await pointerAway(page);
  await shot(page, FEATURE, 'plotted-click', 'A click says that it waits for a later turn.');
  await passUntil(page, (view) => view.turnNumber === 3 && view.step === 'preCombatMain');
  await switchPov(page, me.toString());
  await expect(card).toHaveClass(/castable/);
  await openHand(page, 'second');
  await shot(page, FEATURE, 'plotted-castable', 'On a later turn the card glows: it can be cast.');
  await card.click();
  await expect(page.locator('.stk-note')).toHaveText(/Plot/);
  await pointerAway(page);
  await shot(page, FEATURE, 'plotted-stack', 'The spell is on the stack without a payment.');
  await resolveWhatWasCast(page);
  await expect(tile(page, 'viewer', 'Synthetic Rustler')).toBeVisible();
});

test('disturb casts the back face from the graveyard', async ({ page }) => {
  await startScene(page, LATER_DECK, {
    graveyard: ['wraithling'],
    battlefield: ['forest'],
  });
  const card = outsideCard(page, 'Synthetic (Wraithling|Apparition)');
  await expect(card).toHaveClass(/castable/);
  await pointerAway(page);
  await shot(page, FEATURE, 'disturb', 'The card in the graveyard is next to the hand.');
  await openHand(page, 'second');
  await hoverShot(page, FEATURE, 'disturb-hover', 'Hover on the card.', card);
  await card.click();
  await autoPay(page);
  await expect(page.locator('.stk-note')).toHaveText(/Disturb/);
  await pointerAway(page);
  await shot(page, FEATURE, 'disturb-stack', 'The back face is the spell on the stack.');
  await resolveWhatWasCast(page);
  const spirit = tile(page, 'viewer', 'Synthetic Apparition');
  await expect(spirit).toContainText('2/2');
  await pointerAway(page);
  await expect(page.locator('.table-screen')).toContainText('Synthetic Apparition resolves');
  await shot(page, FEATURE, 'disturb-entered', 'The permanent has its back face up.');
});
