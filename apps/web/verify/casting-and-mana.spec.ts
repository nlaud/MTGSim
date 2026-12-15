import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  CARD,
  clickHandCard,
  makeTokens,
  moveCard,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeSeat,
  tile,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'casting-and-mana';
const BOLT_DECK = 'Verify Flare Deck';
const MODES_DECK = 'Verify Modes Deck';
const X_DECK = 'Verify X Deck';
const SACRIFICE_DECK = 'Verify Sacrifice Deck';
const WAYROCK_DECK = 'Verify Wayrock Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, BOLT_DECK, '20 Synthetic Flare\n20 Synthetic Mountain');
  await seedDeck(request, MODES_DECK, '20 Synthetic Charm\n20 Synthetic Duet');
  await seedDeck(request, X_DECK, '20 Synthetic Surge\n20 Synthetic Forest');
  await seedDeck(request, SACRIFICE_DECK, '20 Synthetic Altar\n20 Synthetic Squire');
  await seedDeck(
    request,
    WAYROCK_DECK,
    '10 Synthetic Wayrock\n10 Synthetic Mending\n20 Synthetic Mountain',
  );
});

async function sitDown(page: Page, seat: number) {
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, seat);
}

test('a spell with a target: the target, the payment by hand, and the stack', async ({ page }) => {
  const { me } = await startSandboxGame(page, [BOLT_DECK, BOLT_DECK], {
    needs: [CARD.flare, [CARD.mountain, 2]],
  });
  await moveCard(page, CARD.mountain, 'hand', 'battlefield', me, '2');
  await sitDown(page, me);

  await clickHandCard(page, 'Synthetic Flare');
  const opponent = page.locator('.other-seats .who.target-legal');
  await expect(opponent).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'choose-target',
    'Casting a spell with a target: legal targets glow, and the prompt shows the rules text.',
  );
  await hoverShot(
    page,
    FEATURE,
    'target-hover',
    'The hover state of a legal target.',
    opponent,
    page.locator('.other-seats'),
  );
  await opponent.click();

  const autoPay = page.getByRole('button', { name: 'Auto pay' });
  await expect(autoPay).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'pay-mana',
    'Paying the cost: the lands that can pay glow, with Auto pay and Cancel in the pass control.',
  );
  await hoverShot(
    page,
    FEATURE,
    'auto-pay-hover',
    'The hover state of Auto pay.',
    autoPay,
    page.locator('div.pass'),
  );
  const mountain = tile(page, 'viewer', 'Synthetic Mountain');
  await hoverShot(
    page,
    FEATURE,
    'land-to-tap-hover',
    'The hover state of a land that pays when clicked.',
    mountain,
    page.locator('.viewer-seat-area'),
  );

  await mountain.click();
  const entry = page.locator('.stack-panel .stk', { hasText: 'Synthetic Flare' });
  await expect(entry).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'on-stack',
    'Paid by hand: the land taps and the spell goes on the stack.',
  );
  await hoverShot(
    page,
    FEATURE,
    'stack-entry-hover',
    'The hover state of a stack entry: arrows to its source and target.',
    entry,
    page.locator('.table-screen'),
  );
});

test('a modal spell asks for its mode', async ({ page }) => {
  const { me } = await startSandboxGame(page, [MODES_DECK, MODES_DECK], {
    needs: [CARD.charm],
  });
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Charm');
  const modes = page.getByRole('dialog', { name: 'Modes: Synthetic Charm' });
  await expect(modes).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'modes',
    'A modal spell asks for its mode. Confirm waits for a pick.',
    modes,
  );
  const lifeMode = modes.getByRole('radio', { name: /gain 3 life/ });
  await hoverShot(page, FEATURE, 'mode-hover', 'The hover state of a mode.', lifeMode, modes);
  await lifeMode.click();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'mode-picked', 'A mode picked: Confirm is ready.', modes);
  await page.keyboard.press('Escape');
});

test('an X spell asks for X', async ({ page }) => {
  const { me } = await startSandboxGame(page, [X_DECK, X_DECK], {
    needs: [CARD.surge, [CARD.forest, 2]],
  });
  await moveCard(page, CARD.forest, 'hand', 'battlefield', me, '2');
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Surge');
  const dialog = page.getByRole('dialog', { name: 'Choose X: Synthetic Surge' });
  await dialog.getByLabel('X', { exact: true }).fill('123456789012345678901234567890');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'x-value',
    'X can be any number, and the dialog reads it back.',
    dialog,
  );
  await dialog.getByLabel('X', { exact: true }).fill('12x');
  await shot(
    page,
    FEATURE,
    'x-invalid',
    'A value that is not a number cannot be confirmed.',
    dialog,
  );
});

test('a cost that sacrifices part of a pile', async ({ page }) => {
  const { me } = await startSandboxGame(page, [SACRIFICE_DECK, SACRIFICE_DECK], {
    needs: [CARD.altar],
  });
  await makeTokens(page, 'Synthetic Squire', me, '5');
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Altar');
  const squires = tile(page, 'viewer', 'Synthetic Squire');
  await expect(squires).toHaveClass(/target-legal/);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'sacrifice-pick',
    'A sacrifice cost: the creatures that can pay it glow on the table.',
  );
  await squires.click();
  const howMany = page.getByRole('dialog', { name: 'Sacrifice Synthetic Squire' });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'sacrifice-how-many',
    'A pile asks how many of it to sacrifice.',
    howMany,
  );
  await howMany.getByRole('button', { name: 'Sacrifice 1' }).click();
  await expect(squires.locator('.badge-picked')).toHaveText('1 chosen');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'sacrifice-picked',
    'The pile shows how many are chosen.',
    page.locator('.viewer-seat-area'),
  );
});

test('a land in the graveyard gives lands a second mana ability', async ({ page }) => {
  const { me } = await startSandboxGame(page, [WAYROCK_DECK, WAYROCK_DECK], {
    needs: [CARD.wayrock, CARD.mending, CARD.mountain],
  });
  await moveCard(page, CARD.mountain, 'hand', 'battlefield', me);
  await moveCard(page, CARD.wayrock, 'hand', 'graveyard', me);
  await sitDown(page, me);

  await clickHandCard(page, 'Synthetic Mending');
  const mountain = tile(page, 'viewer', 'Synthetic Mountain');
  await expect(mountain).toHaveClass(/mana-clickable/);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'granted-mana-pay',
    'Synthetic Wayrock is in the graveyard: the Mountain can pay {W}, so it glows.',
  );
  await mountain.click();
  const menu = page.getByRole('dialog', { name: 'Abilities: Synthetic Mountain' });
  await expect(menu).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'granted-mana-menu',
    'Clicking the Mountain offers its own mana ability and the one the graveyard card gives.',
    menu,
  );
  const granted = menu.getByRole('button', { name: 'Mana ability: {T}: Add {W} or {U}.' });
  await hoverShot(
    page,
    FEATURE,
    'granted-mana-hover',
    'The hover state of the granted mana ability.',
    granted,
    menu,
  );
  await granted.click();
  const color = page.getByRole('dialog', { name: 'Choose a mana color' });
  await expect(color).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'granted-mana-color',
    'The granted ability adds one mana of two colors, so it asks which.',
    color,
  );
  await color.getByRole('button', { name: 'White' }).click();
  const entry = page.locator('.stack-panel .stk', { hasText: 'Synthetic Mending' });
  await expect(entry).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'granted-mana-paid',
    'The granted ability paid {W}: the Mountain is tapped and the spell is on the stack.',
  );
});
