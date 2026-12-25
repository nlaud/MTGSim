import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  clickHandCard,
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

const FEATURE = 'keyword-attackers';
const ATTACK_DECK = 'Verify Mobilize Deck';
const ENTER_DECK = 'Verify Offspring Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    ATTACK_DECK,
    ['20 Synthetic Warlord', '20 Synthetic Kindler', '20 Synthetic Forest'].join('\n'),
  );
  await seedDeck(
    request,
    ENTER_DECK,
    [
      '15 Synthetic Nestling',
      '15 Synthetic Halberd',
      '15 Synthetic Pupil',
      '15 Synthetic Forest',
    ].join('\n'),
  );
});

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

async function keepTriggerOrder(page: Page) {
  await waitForRequest(page, 'orderTriggers');
  await page.getByRole('button', { name: /confirm trigger order/i }).click();
}

async function resolveTopSpell(page: Page) {
  const top = () => page.evaluate(() => window.__currentView?.stack.at(-1)?.id ?? null);
  await expect.poll(top).not.toBeNull();
  const spell = await top();
  await passUntil(page, (view) => view.stack.length > 0 && view.stack.at(-1)?.id !== spell);
}

test('mobilize and firebending trigger as the creatures attack', async ({ page }) => {
  const { me } = await startScene(page, ATTACK_DECK, { battlefield: ['warlord', 'kindler'] });
  await pointerAway(page);
  await shot(page, FEATURE, 'attackers', 'The icons of mobilize and firebending.');
  await passUntil(page, (view) => view.step === 'declareAttackers' && view.turnNumber === 3);
  await waitForRequest(page, 'declareAttackers');
  await tile(page, 'viewer', 'Synthetic Warlord').click();
  await tile(page, 'viewer', 'Synthetic Kindler').click();
  await page.getByRole('button', { name: /^Attack/ }).click();
  await keepTriggerOrder(page);
  await expect(page.locator('.stack-panel')).toContainText('Synthetic Warlord');
  await pointerAway(page);
  await shot(page, FEATURE, 'attack-triggers', 'Both triggers on the stack.');
  await resolveStack(page);
  await switchPov(page, me.toString());
  await expect(tile(page, 'viewer', 'Warrior').first()).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'mobilized', 'The Warriors attack, and the red mana is in the pool.');
  await passUntil(page, (view) => view.step === 'endStep' && view.stack.length > 0);
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'mobilize-end', 'The trigger that sacrifices the Warriors.');
});

test('offspring, job select and increment', async ({ page }) => {
  await startScene(page, ENTER_DECK, {
    hand: ['nestling', 'halberd'],
    battlefield: ['pupil', 'forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Halberd');
  await resolveTopSpell(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'job-select-stack', 'The trigger that makes the Hero.');
  await resolveStack(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'job-select', 'The Hero token carries the Equipment.');
  await clickHandCard(page, 'Synthetic Nestling');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('1/1 copy');
  await pointerAway(page);
  await shot(page, FEATURE, 'offspring', 'Offspring is an additional cost.');
  const option = dialog.getByRole('checkbox');
  await hoverShot(page, FEATURE, 'offspring-hover', 'Hover on offspring.', option);
  await option.click();
  await dialog.locator('.btn2.pri').click();
  await autoPay(page);
  await pointerAway(page);
  const nestling = await page.evaluate(() => window.__currentView?.stack.at(-1)?.id);
  await shot(page, FEATURE, 'offspring-stack', 'The spell, with the increment trigger above it.');
  await resolveTopSpell(page);
  await passUntil(page, (view) => view.stack.length === 1 && view.stack[0]?.id !== nestling);
  await pointerAway(page);
  await shot(page, FEATURE, 'offspring-trigger', 'The trigger that makes the token.');
  await resolveWhatWasCast(page);
  await expect(tile(page, 'viewer', 'Synthetic Pupil')).toContainText('2/2');
  await pointerAway(page);
  await shot(page, FEATURE, 'offspring-token', 'The creature and its 1/1 token.');
});
