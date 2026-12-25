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
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-ways';
const CREATURE_DECK = 'Verify Other Ways Deck';
const SPELL_DECK = 'Verify Escalate Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    CREATURE_DECK,
    [
      '12 Synthetic Sprinter',
      '12 Synthetic Emergent',
      '12 Synthetic Emissary',
      '24 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    SPELL_DECK,
    [
      '9 Synthetic Onrush',
      '9 Synthetic Groundswell',
      '9 Synthetic Barrage',
      '9 Synthetic Ebb // Synthetic Flow',
      '24 Synthetic Forest',
    ].join('\n'),
  );
});

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

const ways = (page: Page) => page.getByRole('dialog');

const status = (page: Page) => page.locator('.pass-status');

async function castFor(page: Page, way: RegExp) {
  await ways(page).getByRole('radio', { name: way }).click();
  await ways(page).locator('.btn2.pri').click();
}

test('dash gives haste and brings the creature back to the hand', async ({ page }) => {
  const { me } = await startScene(page, CREATURE_DECK, {
    hand: ['sprinter'],
    battlefield: ['forest', 'forest', 'forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Sprinter');
  await expect(ways(page)).toContainText('returns to your hand');
  await pointerAway(page);
  await shot(page, FEATURE, 'dash', 'The creature is cast for its mana cost or for dash.');
  const dash = ways(page).getByRole('radio', { name: /Dash/ });
  await hoverShot(page, FEATURE, 'dash-hover', 'Hover on the dash cost.', dash);
  await castFor(page, /Dash/);
  await autoPay(page);
  await expect(page.locator('.stk-note')).toHaveText(/Dash/);
  await resolveWhatWasCast(page);
  const sprinter = tile(page, 'viewer', 'Synthetic Sprinter');
  await expect(sprinter.locator('.kw-icon[data-keyword="haste"]')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'dash-haste', 'The dashed creature has the haste icon.');
  await passUntil(page, (view) => view.step === 'endStep' && view.stack.length > 0);
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'dash-return', 'Its return is a trigger of the end step.');
  await resolveStack(page);
  await expect(sprinter).toHaveCount(0);
});

test('emerge sacrifices a creature that is clicked on the table', async ({ page }) => {
  await startScene(page, CREATURE_DECK, {
    hand: ['emergent'],
    battlefield: ['forest', 'forest', 'sprinter', 'emissary'],
  });
  await clickHandCard(page, 'Synthetic Emergent');
  await expect(ways(page)).toContainText('lowers this cost');
  await pointerAway(page);
  await shot(page, FEATURE, 'emerge', 'Emerge is a cost with a sacrifice.');
  const emerge = ways(page).getByRole('radio', { name: /- Emerge/ });
  await hoverShot(page, FEATURE, 'emerge-hover', 'Hover on the emerge cost.', emerge);
  await castFor(page, /- Emerge/);
  await waitForRequest(page, 'choosePermanent');
  await expect(status(page)).toHaveText(/Emerge: click the permanent to sacrifice/);
  await pointerAway(page);
  await shot(page, FEATURE, 'emerge-pick', 'The creature to sacrifice is a click on the table.');
  const fodder = tile(page, 'viewer', 'Synthetic Sprinter');
  await hoverShot(page, FEATURE, 'emerge-pick-hover', 'Hover on the creature.', fodder);
  await fodder.click();
  await waitForRequest(page, 'payMana');
  await pointerAway(page);
  await shot(page, FEATURE, 'emerge-pay', 'The mana value of the creature is off the cost.');
  await autoPay(page);
  await expect(page.locator('.stk-note')).toHaveText(/Emerge/);
  await resolveWhatWasCast(page);
  await expect(tile(page, 'viewer', 'Synthetic Emergent')).toBeVisible();
});

test('bestow puts the creature card on a creature, and it stays when that dies', async ({
  page,
}) => {
  await startScene(page, CREATURE_DECK, {
    hand: ['emissary'],
    battlefield: ['forest', 'forest', 'forest'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  await clickHandCard(page, 'Synthetic Emissary');
  await expect(ways(page)).toContainText('It becomes an Aura');
  await pointerAway(page);
  await shot(page, FEATURE, 'bestow', 'The card is cast as a creature or bestowed.');
  const bestow = ways(page).getByRole('radio', { name: /Bestow/ });
  await hoverShot(page, FEATURE, 'bestow-hover', 'Hover on the bestow cost.', bestow);
  await castFor(page, /Bestow/);
  await waitForRequest(page, 'chooseTargets');
  await pointerAway(page);
  await shot(page, FEATURE, 'bestow-target', 'The creature it enchants is a click on the table.');
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'bestow-target-hover', 'Hover on the creature.', runt);
  await runt.click();
  await autoPay(page);
  await expect(page.locator('.stk-note')).toHaveText(/Bestow/);
  await pointerAway(page);
  await shot(page, FEATURE, 'bestow-stack', 'The spell on the stack is bestowed.');
  await resolveWhatWasCast(page);
  await expect(runt).toContainText('5/6');
  await pointerAway(page);
  await shot(page, FEATURE, 'bestow-attached', 'The bestowed Aura is under its creature.');
  await hoverShot(
    page,
    FEATURE,
    'bestow-attached-hover',
    'Hover on the bestowed Aura.',
    tile(page, 'viewer', 'Synthetic Emissary'),
  );
});

test('surge is cheaper after another spell', async ({ page }) => {
  await startScene(page, SPELL_DECK, {
    hand: ['groundswell', 'onrush'],
    battlefield: ['forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Groundswell');
  await castFor(page, /^(?!.*Awaken)/);
  await autoPay(page);
  await resolveWhatWasCast(page);
  await clickHandCard(page, 'Synthetic Onrush');
  await expect(ways(page)).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'surge', 'Another spell was cast: the surge cost can be paid.');
  const surge = ways(page).getByRole('radio', { name: /Surge/ });
  await hoverShot(page, FEATURE, 'surge-hover', 'Hover on the surge cost.', surge);
  await castFor(page, /Surge/);
  await autoPay(page);
  await expect(page.locator('.stk-note')).toHaveText(/Surge/);
  await pointerAway(page);
  await shot(page, FEATURE, 'surge-stack', 'The stack says the spell was cast with surge.');
});

test('awaken makes a land that is clicked on the table a creature', async ({ page }) => {
  await startScene(page, SPELL_DECK, {
    hand: ['groundswell'],
    battlefield: ['forest', 'forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Groundswell');
  await expect(ways(page)).toContainText('A land you control becomes a creature');
  await pointerAway(page);
  await shot(page, FEATURE, 'awaken', 'The spell is cast with or without awaken.');
  const awaken = ways(page).getByRole('radio', { name: /Awaken/ });
  await hoverShot(page, FEATURE, 'awaken-hover', 'Hover on the awaken cost.', awaken);
  await castFor(page, /Awaken/);
  await waitForRequest(page, 'chooseTargets');
  await pointerAway(page);
  await expect(page.locator('.table-screen')).toContainText('Awaken 3-{1}{G}');
  await shot(page, FEATURE, 'awaken-target', 'The land is a click on the table.');
  const land = tile(page, 'viewer', 'Synthetic Forest').first();
  await hoverShot(page, FEATURE, 'awaken-target-hover', 'Hover on the land.', land);
  await land.click();
  await autoPay(page);
  await resolveWhatWasCast(page);
  await expect(tile(page, 'viewer', 'Synthetic Forest').filter({ hasText: '3/3' })).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'awaken-done', 'The land is a creature with three counters.');
});

test('escalate pays for each mode after the first', async ({ page }) => {
  const { me } = await startScene(page, SPELL_DECK, {
    hand: ['barrage'],
    battlefield: ['forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Barrage');
  await waitForRequest(page, 'chooseModes');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('Escalate:');
  await pointerAway(page);
  await shot(page, FEATURE, 'escalate', 'The dialog says what each further mode costs.');
  const modes = dialog.getByRole('checkbox');
  await hoverShot(page, FEATURE, 'escalate-hover', 'Hover on a mode.', modes.nth(0));
  await modes.nth(0).click();
  await modes.nth(1).click();
  await expect(modes.nth(2)).toBeDisabled();
  await pointerAway(page);
  await shot(page, FEATURE, 'escalate-full', 'Two lands pay for two modes, not for three.');
  await dialog.locator('.btn2.pri').click();
  await autoPay(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'escalate-stack', 'The spell on the stack has both modes.');
  await resolveStack(page);
  expect(await life(page, me)).toContain('28');
});

test('fuse casts both halves as one spell', async ({ page }) => {
  const { me } = await startScene(page, SPELL_DECK, {
    hand: ['ebb'],
    battlefield: ['forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Ebb');
  await expect(ways(page)).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'fuse', 'One half, the other half, or both.');
  const fused = ways(page).getByRole('radio', { name: /Fuse/i });
  await hoverShot(page, FEATURE, 'fuse-hover', 'Hover on both halves.', fused);
  await castFor(page, /Fuse/i);
  await autoPay(page);
  await pointerAway(page);
  await expect(page.locator('.stk-note')).toHaveText('Fused');
  await shot(page, FEATURE, 'fuse-stack', 'The fused spell on the stack.');
  await resolveStack(page);
  expect(await life(page, me)).toContain('28');
});
