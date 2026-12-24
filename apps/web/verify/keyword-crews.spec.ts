import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  clickHandCard,
  life,
  passUntil,
  resolveStack,
  resolveWhatWasCast,
  seedDeck,
  syncCards,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-crews';
const DECK = 'Verify Saddle Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    ['20 Synthetic Palfrey', '20 Synthetic Orbiter', '20 Synthetic Concert'].join('\n'),
  );
});

const status = (page: Page) => page.locator('.pass-status');

const confirm = (page: Page, name: string) => page.getByRole('button', { name, exact: true });

test('saddle taps creatures that are clicked on the table', async ({ page }) => {
  const { me } = await startScene(page, DECK, {
    battlefield: ['palfrey'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  await passUntil(page, (view) => view.step === 'preCombatMain' && view.turnNumber === 3);
  const palfrey = tile(page, 'viewer', 'Synthetic Palfrey');
  await palfrey.click();
  await waitForRequest(page, 'chooseCrew');
  await expect(status(page)).toHaveText(/Saddle 2: tap creatures with total power 2 or more/);
  await pointerAway(page);
  await shot(page, FEATURE, 'saddle-pick', 'Saddle 2: the creatures are clicks on the table.');
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'saddle-pick-hover', 'Hover on a creature that can saddle.', runt);
  await runt.click();
  const saddle = confirm(page, 'Saddle');
  await expect(saddle).toBeEnabled();
  await hoverShot(page, FEATURE, 'saddle-confirm-hover', 'Hover on the button.', saddle);
  await saddle.click();
  await pointerAway(page);
  await shot(page, FEATURE, 'saddle-stack', 'The saddle ability on the stack.');
  await resolveWhatWasCast(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'saddled', 'The Mount says that it is saddled.');
  await passUntil(page, (view) => view.step === 'declareAttackers');
  await waitForRequest(page, 'declareAttackers');
  await palfrey.click();
  await page.getByRole('button', { name: /^Attack/ }).click();
  await resolveWhatWasCast(page);
  expect(await life(page, me)).toContain('23');
});

test('station counts the power of the creature that taps', async ({ page }) => {
  await startScene(page, DECK, {
    battlefield: ['orbiter', 'palfrey'],
    creatures: ['Verify Runt'],
  });
  const orbiter = tile(page, 'viewer', 'Synthetic Orbiter');
  await pointerAway(page);
  await shot(page, FEATURE, 'station-ready', 'A Spacecraft without counters is no creature.');
  for (const [name, key] of [
    ['Synthetic Palfrey', 'first'],
    ['Verify Runt', 'second'],
  ] as const) {
    await orbiter.click();
    await pointerAway(page);
    await shot(
      page,
      FEATURE,
      `station-pick-${key}`,
      'The creature to tap is a click on the table.',
    );
    const crew = tile(page, 'viewer', name);
    await hoverShot(page, FEATURE, `station-hover-${key}`, 'Hover on that creature.', crew);
    await crew.click();
    const button = page.getByRole('button', { name: /^(Station|Tap|Confirm)/ });
    if ((await button.count()) > 0) await button.first().click();
    await pointerAway(page);
    await shot(page, FEATURE, `station-stack-${key}`, 'The station ability on the stack.');
    await resolveStack(page);
    await pointerAway(page);
    await shot(page, FEATURE, `stationed-${key}`, 'The charge counters after it.');
  }
});

test('teamwork is an additional cost of creatures', async ({ page }) => {
  const { me } = await startScene(page, DECK, {
    hand: ['concert'],
    battlefield: ['palfrey'],
    creatures: ['Verify Runt'],
  });
  await clickHandCard(page, 'Synthetic Concert');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('total power 3 or more');
  await pointerAway(page);
  await shot(page, FEATURE, 'teamwork-ask', 'Teamwork is an additional cost of the spell.');
  const option = dialog.getByRole('checkbox');
  await hoverShot(page, FEATURE, 'teamwork-ask-hover', 'Hover on teamwork.', option);
  await option.click();
  await dialog.locator('.btn2.pri').click();
  await waitForRequest(page, 'chooseCrew');
  await expect(status(page)).toHaveText(/Teamwork 3: tap creatures with total power 3 or more/);
  await pointerAway(page);
  await shot(page, FEATURE, 'teamwork-pick', 'The team is picked on the table.');
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'teamwork-pick-hover', 'Hover on a creature.', runt);
  await runt.click();
  await tile(page, 'viewer', 'Synthetic Palfrey').click();
  await pointerAway(page);
  await shot(page, FEATURE, 'teamwork-picked', 'The status counts the power of the team.');
  const go = confirm(page, 'Teamwork');
  await hoverShot(page, FEATURE, 'teamwork-confirm-hover', 'Hover on the button.', go);
  await go.click();
  await expect(page.locator('.stk-note')).toHaveText(/Teamwork/);
  await pointerAway(page);
  await shot(page, FEATURE, 'teamwork-stack', 'The spell says teamwork on the stack.');
  await resolveWhatWasCast(page);
  expect(await life(page, me)).toContain('27');
});
