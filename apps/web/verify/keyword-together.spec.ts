import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  clickHandCard,
  life,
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

const FEATURE = 'keyword-together';
const ASSIST_DECK = 'Verify Assist Deck';
const PARTNER_DECK = 'Verify Partner With Deck';
const SPECTACLE_DECK = 'Verify Spectacle Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    ASSIST_DECK,
    ['15 Synthetic Barnraising', '15 Synthetic Object Lesson', '30 Synthetic Forest'].join('\n'),
  );
  await seedDeck(
    request,
    PARTNER_DECK,
    ['15 Synthetic Confidant Ada', '15 Synthetic Confidant Ben', '30 Synthetic Forest'].join('\n'),
  );
  await seedDeck(
    request,
    SPECTACLE_DECK,
    ['20 Synthetic Showstopper', '20 Synthetic Duet', '20 Synthetic Forest'].join('\n'),
  );
});

const status = (page: Page) => page.locator('.pass-status');

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

test('assist asks another player to pay', async ({ page }) => {
  const { me, third } = await startScene(page, ASSIST_DECK, {
    hand: ['barnraising'],
    battlefield: ['forest', 'forest'],
    otherBattlefield: ['forest', 'forest'],
    seats: 3,
  });
  await clickHandCard(page, 'Synthetic Barnraising');
  await waitForRequest(page, 'choosePlayer');
  await expect(status(page)).toHaveText(/Assist: click a player/);
  await pointerAway(page);
  await shot(page, FEATURE, 'assist-player', 'Assist: the helper is a click on a seat.');
  const helper = page.locator('.target-legal').first();
  await hoverShot(page, FEATURE, 'assist-player-hover', 'Hover on a helper.', helper);
  const alone = page.getByRole('button', { name: 'Cast without help' });
  if ((await alone.count()) > 0) {
    await hoverShot(page, FEATURE, 'assist-alone-hover', 'Hover on casting without help.', alone);
  }
  await helper.click();
  await passUntilRequest(page, 'chooseX');
  expect(third).not.toBe(me);
  const dialog = page.getByRole('dialog', { name: /Assist/ });
  await pointerAway(page);
  await shot(page, FEATURE, 'assist-amount', 'The helper chooses how much to pay.');
  const amount = dialog.getByRole('textbox');
  await amount.fill('2');
  await hoverShot(
    page,
    FEATURE,
    'assist-amount-hover',
    'Hover on the button that confirms.',
    dialog.locator('.btn2.pri'),
  );
  await dialog.locator('.btn2.pri').click();
  await switchPov(page, me.toString());
  await autoPay(page);
  await resolveWhatWasCast(page);
  expect(await life(page, me)).toContain('37');
});

test('demonstrate copies the spell for the player and an opponent', async ({ page }) => {
  const { me } = await startScene(page, ASSIST_DECK, {
    hand: ['objectLesson'],
    battlefield: ['forest'],
    seats: 3,
  });
  await clickHandCard(page, 'Synthetic Object Lesson');
  await autoPay(page);
  await passUntilRequest(page, 'chooseOptional');
  await pointerAway(page);
  await shot(page, FEATURE, 'demonstrate', 'Demonstrate: the player may copy the spell.');
  const yes = page.getByRole('button', { name: /^Yes/ });
  await hoverShot(page, FEATURE, 'demonstrate-hover', 'Hover on yes.', yes);
  await yes.click();
  await waitForRequest(page, 'choosePlayer');
  await pointerAway(page);
  await shot(page, FEATURE, 'demonstrate-player', 'The opponent is a click on a seat.');
  await page.locator('.target-legal').first().click();
  await pointerAway(page);
  await shot(page, FEATURE, 'demonstrate-stack', 'Both copies and the spell on the stack.');
  await resolveStack(page);
  await switchPov(page, me.toString());
  expect(await life(page, me)).toContain('52');
});

test('partner with searches for the other card', async ({ page }) => {
  await startScene(page, PARTNER_DECK, { hand: ['ada'], battlefield: ['forest'] });
  await clickHandCard(page, 'Synthetic Confidant Ada');
  await autoPay(page);
  await passUntilRequest(page, 'chooseTargets');
  await pointerAway(page);
  await shot(page, FEATURE, 'partner-with-target', 'The player who searches is a target.');
  await page.locator('.target-legal').first().click();
  await expect(tile(page, 'viewer', 'Synthetic Confidant Ada')).toBeVisible();
  await expect
    .poll(() => page.evaluate(() => window.__activeRequest?.kind ?? null))
    .not.toBe('chooseTargets');
  await pointerAway(page);
  await shot(page, FEATURE, 'partner-with', 'The trigger that searches for the partner.');
});

test('spectacle is another cost once an opponent lost life', async ({ page }) => {
  const { me, opp } = await startScene(page, SPECTACLE_DECK, {
    hand: ['showstopper', 'duet'],
    battlefield: ['forest'],
  });
  await clickHandCard(page, 'Synthetic Duet');
  const modes = page.getByRole('dialog');
  await modes.getByText('You gain 3 life.').click();
  await modes.getByText(/deals 1 damage/).click();
  await modes.locator('.btn2.pri').click();
  await waitForRequest(page, 'chooseTargets');
  await page.locator(`#seat-${opp.toString()} .who`).click();
  await resolveWhatWasCast(page);
  await clickHandCard(page, 'Synthetic Showstopper');
  await pointerAway(page);
  await shot(page, FEATURE, 'spectacle', 'Spectacle: the spell for {G}.');
  const spectacle = page.getByRole('dialog').getByRole('radio', { name: /Spectacle/ });
  await hoverShot(page, FEATURE, 'spectacle-hover', 'Hover on spectacle.', spectacle);
  await spectacle.click();
  await page.getByRole('dialog').locator('.btn2.pri').click();
  await autoPay(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'spectacle-stack', 'The stack names the cost that was paid.');
  await resolveWhatWasCast(page);
  expect(await life(page, me)).toContain('38');
});
