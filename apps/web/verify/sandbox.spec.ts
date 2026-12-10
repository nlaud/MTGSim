import { expect, test } from '@playwright/test';
import { CARD, moveCard, seedDeck, startSandboxGame, syncCards } from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'sandbox';
const DECK = 'Verify Sandbox Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, '20 Synthetic Forest\n20 Synthetic Bear');
});

test('the Sandbox tools: tokens, moving cards, life, and rewind', async ({ page }) => {
  const { me } = await startSandboxGame(page, [DECK, DECK], { needs: [[CARD.forest, 2]] });
  const panel = page.locator('.sandbox-panel');
  await expect(panel).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'sandbox-view',
    'The Sandbox point of view: every hand face up, and the Sandbox tools.',
  );
  await shot(
    page,
    FEATURE,
    'sandbox-panel',
    'The Sandbox tools: tokens, and the rewind slider.',
    panel,
  );

  // A huge pile of tokens.
  await page.locator('#token-name').fill('Synthetic Insect');
  const creature = page.getByRole('checkbox', { name: 'Creature' });
  if (!(await creature.isChecked())) await creature.click();
  await page.locator('#token-seat').selectOption(me.toString());
  await page.locator('#token-qty').fill('1000000000000');
  const create = page.getByRole('button', { name: 'Create tokens' });
  await hoverShot(
    page,
    FEATURE,
    'create-tokens-hover',
    'The hover state of Create tokens.',
    create,
    panel,
  );
  await create.click();
  await expect(page.locator('.bf-tile .count', { hasText: 'x1,000,000,000,000' })).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'token-pile', 'A trillion tokens share one tile with a count.');

  // A click on a permanent opens the move form.
  await moveCard(page, CARD.forest, 'hand', 'battlefield', me, '2');
  await page.locator('.bf-tile', { hasText: 'Synthetic Forest' }).first().click();
  const popover = page.locator('.move-popover');
  await expect(popover).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'move-popover',
    'A click on a card in the Sandbox view moves it to another zone.',
    popover,
  );
  await page.keyboard.press('Escape');

  // A click on a life total edits it in place.
  const header = page.getByLabel('Seat 1 information', { exact: true });
  const lifeTotal = header.getByLabel(/^Life:/);
  await hoverShot(
    page,
    FEATURE,
    'life-hover',
    'The hover state of a life total in the Sandbox view.',
    lifeTotal,
    header,
  );
  await lifeTotal.click();
  const input = page.getByRole('textbox', { name: /set life/i });
  await expect(input).toBeVisible();
  await input.fill('7');
  await shot(page, FEATURE, 'set-life', 'The life total as a field, with Set.', header);
  await page.getByRole('button', { name: 'Set', exact: true }).click();
  await expect(header.getByLabel('Life: 7')).toBeVisible();

  const slider = page.getByRole('slider', { name: /rewind/i });
  await hoverShot(
    page,
    FEATURE,
    'rewind-hover',
    'The hover state of the rewind slider.',
    slider,
    panel,
  );
});
