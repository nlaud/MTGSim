import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  clickHandCard,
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

const FEATURE = 'keyword-gear-and-faces';
const GEAR_DECK = 'Verify Backup Deck';
const FACE_DECK = 'Verify Craft Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    GEAR_DECK,
    [
      '9 Synthetic Marshal',
      '9 Synthetic Preceptor',
      '9 Synthetic Latcher',
      '9 Synthetic Stinger',
      '24 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    FACE_DECK,
    [
      '12 Synthetic Kiln // Synthetic Effigy',
      '12 Synthetic Rover // Synthetic Hauler',
      '12 Synthetic Shambler',
      '24 Synthetic Forest',
    ].join('\n'),
  );
});

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

const dialog = (page: Page) => page.getByRole('dialog');

const status = (page: Page) => page.locator('.pass-status');

test('enlist taps a creature that stays at home', async ({ page }) => {
  const { me } = await startScene(page, GEAR_DECK, {
    battlefield: ['marshal'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  await passUntil(page, (view) => view.turnNumber === 3 && view.step === 'declareAttackers');
  await waitForRequest(page, 'declareAttackers');
  await switchPov(page, me.toString());
  const marshal = tile(page, 'viewer', 'Synthetic Marshal');
  await marshal.click();
  await page.getByRole('button', { name: 'Attack (1)' }).click();
  await waitForRequest(page, 'choosePermanent');
  await expect(status(page)).toHaveText(/Enlist/);
  await pointerAway(page);
  await shot(page, FEATURE, 'enlist', 'Enlist: a creature on the table to tap, or none.');
  const decline = page.getByRole('button', { name: /^Don't/ });
  await hoverShot(page, FEATURE, 'enlist-decline-hover', 'Hover on declining it.', decline);
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'enlist-hover', 'Hover on the creature to tap.', runt);
  await runt.click();
  await expect(page.locator('.stack-panel .stk')).toHaveCount(1);
  await pointerAway(page);
  await shot(page, FEATURE, 'enlist-stack', 'The trigger that adds the power.');
  await resolveStack(page);
  await expect(marshal).toContainText('3/1');
});

test('backup puts its counter and its abilities on another creature', async ({ page }) => {
  await startScene(page, GEAR_DECK, {
    hand: ['preceptor'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  await clickHandCard(page, 'Synthetic Preceptor');
  await passUntilRequest(page, 'chooseTargets');
  await pointerAway(page);
  await shot(page, FEATURE, 'backup', 'The target of backup is a click on the table.');
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'backup-hover', 'Hover on the creature.', runt);
  await runt.click();
  await expect(page.locator('.stack-panel .stk')).toHaveCount(1);
  await pointerAway(page);
  await shot(page, FEATURE, 'backup-stack', 'The trigger with its target.');
  await resolveStack(page);
  await expect(runt).toContainText('3/4');
  await expect(runt.locator('.kw-icon[data-keyword="flying"]')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'backup-done', 'The creature has the counter and flying.');
});

test('reconfigure attaches the creature, and takes it off again', async ({ page }) => {
  await startScene(page, GEAR_DECK, {
    battlefield: ['latcher', 'forest', 'forest'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  await tile(page, 'viewer', 'Synthetic Latcher').click();
  await pointerAway(page);
  await shot(page, FEATURE, 'reconfigure-menu', 'The menu offers to attach the creature.');
  const attach = dialog(page).getByRole('button', { name: /: Attach/ });
  await hoverShot(page, FEATURE, 'reconfigure-menu-hover', 'Hover on attaching it.', attach);
  await attach.click();
  await waitForRequest(page, 'chooseTargets');
  await pointerAway(page);
  await shot(page, FEATURE, 'reconfigure', 'The creature to attach to is a click on the table.');
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'reconfigure-hover', 'Hover on the creature.', runt);
  await runt.click();
  await autoPay(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'reconfigure-stack', 'The attach ability on the stack.');
  await resolveStack(page);
  await expect(runt).toContainText('4/6');
  await pointerAway(page);
  await shot(page, FEATURE, 'reconfigured', 'It is an Equipment under its creature.');
  const gear = page.getByRole('button', { name: /Synthetic Latcher, attached/ }).first();
  await hoverShot(page, FEATURE, 'reconfigured-hover', 'Hover on the Equipment.', gear);
  await gear.click();
  const unattach = dialog(page).getByRole('button', { name: /: Unattach/ });
  await expect(unattach).toBeEnabled();
  await pointerAway(page);
  await shot(page, FEATURE, 'reconfigure-off', 'The click on the Equipment offers to unattach it.');
  await hoverShot(page, FEATURE, 'reconfigure-off-hover', 'Hover on unattaching it.', unattach);
  await unattach.click();
  await autoPay(page);
  await expect(page.locator('.stack-panel .stk')).toHaveCount(1);
  await resolveStack(page);
  await expect(runt).toContainText('2/3');
  await expect(tile(page, 'viewer', 'Synthetic Latcher')).toContainText('1/1');
});

test('training and toxic work as the creature attacks with a stronger one', async ({ page }) => {
  const { me, opp } = await startScene(page, GEAR_DECK, {
    battlefield: ['stinger'],
    creatures: ['Verify Runt'],
  });
  await passUntil(page, (view) => view.turnNumber === 3 && view.step === 'declareAttackers');
  await waitForRequest(page, 'declareAttackers');
  await switchPov(page, me.toString());
  const stinger = tile(page, 'viewer', 'Synthetic Stinger');
  await stinger.click();
  await tile(page, 'viewer', 'Verify Runt').click();
  await page.getByRole('button', { name: 'Attack (2)' }).click();
  await expect(page.locator('.stack-panel .stk')).toHaveCount(1);
  await pointerAway(page);
  await shot(page, FEATURE, 'training-stack', 'The training trigger.');
  await resolveStack(page);
  await expect(stinger).toContainText('2/2');
  await passUntil(page, (view) => view.step === 'postCombatMain');
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(
    page,
    FEATURE,
    'toxic',
    `The poison counter of player ${(opp + 1).toString()} after the damage.`,
  );
});

test('craft exiles materials from the table and the graveyard', async ({ page }) => {
  await startScene(page, FACE_DECK, {
    battlefield: ['kiln', 'forest'],
    graveyard: ['shambler'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  await tile(page, 'viewer', 'Synthetic Kiln').click();
  await waitForRequest(page, 'chooseSacrifice');
  await expect(status(page)).toHaveText(/click each creature to exile, or use cards/);
  await pointerAway(page);
  await shot(page, FEATURE, 'craft', 'The materials on the table are clicks.');
  const fromGraveyard = page.getByRole('button', { name: 'Use the graveyard' });
  await hoverShot(page, FEATURE, 'craft-graveyard-hover', 'Hover on the graveyard.', fromGraveyard);
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'craft-hover', 'Hover on a creature.', runt);
  await runt.click();
  const exile = page.getByRole('button', { name: /^Exile/ });
  await hoverShot(page, FEATURE, 'craft-confirm-hover', 'Hover on the confirm button.', exile);
  await exile.click();
  await waitForRequest(page, 'chooseGraveyardCards');
  await pointerAway(page);
  await shot(page, FEATURE, 'craft-cards', 'Then cards of the graveyard can go too.');
  await dialog(page)
    .getByRole('checkbox', { name: /Synthetic Shambler/ })
    .first()
    .click();
  await dialog(page).locator('.btn2.pri').click();
  await autoPay(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'craft-stack', 'The craft ability on the stack.');
  await resolveStack(page);
  await expect(tile(page, 'viewer', 'Synthetic Effigy')).toContainText('5/5');
  await expect(runt).toHaveCount(0);
  await pointerAway(page);
  await shot(page, FEATURE, 'crafted', 'The card is back with its other face up.');
});

test('a card is cast converted, and its living metal makes it a creature', async ({ page }) => {
  await startScene(page, FACE_DECK, { hand: ['rover'], battlefield: ['forest'] });
  await clickHandCard(page, 'Synthetic Rover');
  await pointerAway(page);
  await shot(page, FEATURE, 'converted', 'The card is cast for its mana cost or converted.');
  const way = dialog(page).getByRole('radio', { name: /More Than Meets the Eye/i });
  await hoverShot(page, FEATURE, 'converted-hover', 'Hover on the converted cast.', way);
  await way.click();
  await dialog(page).locator('.btn2.pri').click();
  await autoPay(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'converted-stack', 'The back face is the spell on the stack.');
  await resolveWhatWasCast(page);
  await expect(tile(page, 'viewer', 'Synthetic Hauler')).toContainText('6/5');
  await pointerAway(page);
  await shot(page, FEATURE, 'living-metal', 'The Vehicle is a creature on its own turn.');
});

test('a creature with decayed shows it and dies after its attack', async ({ page }) => {
  const { me } = await startScene(page, FACE_DECK, { battlefield: ['shambler'] });
  const shambler = tile(page, 'viewer', 'Synthetic Shambler');
  await hoverShot(page, FEATURE, 'decayed-hover', 'Hover on the creature.', shambler);
  await passUntil(page, (view) => view.turnNumber === 3 && view.step === 'declareAttackers');
  await waitForRequest(page, 'declareAttackers');
  await switchPov(page, me.toString());
  await shambler.click();
  await page.getByRole('button', { name: 'Attack (1)' }).click();
  await passUntil(page, (view) => view.step === 'endOfCombat' && view.stack.length > 0);
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'decayed-sacrifice', 'Its sacrifice is a trigger at end of combat.');
  await resolveStack(page);
  await expect(shambler).toHaveCount(0);
});
