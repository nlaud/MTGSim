import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { openHand } from '../e2e/hand';
import { povSelect, seedDeck, syncCards } from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'table-and-seats';
const DECKS = ['Verify Alpha', 'Verify Beta', 'Verify Gamma', 'Verify Delta'];
const SIZES = [
  { name: '1920', width: 1920, height: 1080 },
  { name: '1280', width: 1280, height: 720 },
] as const;

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  for (const name of DECKS) await seedDeck(request, name, '20 Synthetic Plains\n20 Synthetic Bear');
});

/** Opens the New Game form, sets the seats and a fixed seed, and starts the game. */
async function startGame(page: Page, seats: 2 | 3 | 4, capture = false) {
  await page.goto('/');
  const form = page.getByRole('heading', { name: 'Start a New Game' });
  await expect(form).toBeVisible();
  if (seats > 2) await page.getByRole('button', { name: `${seats.toString()} seats` }).click();
  for (let i = 0; i < seats; i++) {
    await page
      .locator(`#seat-deck-${i.toString()}`)
      .selectOption({ label: `${DECKS[i] ?? ''} (40 cards)` });
  }
  const seed = page.getByLabel('Seed (optional)');
  await seed.fill('42');
  await seed.blur();
  const start = page.getByRole('button', { name: 'Start Game' });
  if (capture) {
    await page.mouse.move(5, 5);
    await shot(
      page,
      FEATURE,
      'new-game',
      'The New Game form: the decks of each seat, the seats and the seed.',
    );
    await hoverShot(page, FEATURE, 'new-game-start-hover', 'The hover state of Start Game.', start);
  }
  await start.click();
  await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
}

/** Every seat keeps its hand, then play runs to the first stop: Seat 1 in Main 1. */
async function keepAll(page: Page, seats: number) {
  for (let s = 0; s < seats; s++) {
    await povSelect(page).selectOption(String(s));
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
    await page.getByRole('button', { name: 'Keep', exact: true }).click();
  }
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1');
}

/** The table at the window sizes the layout changes at. */
async function atSizes(page: Page, name: string, caption: string) {
  for (const size of SIZES) {
    await page.setViewportSize({ width: size.width, height: size.height });
    await page.mouse.move(5, 5);
    await shot(
      page,
      FEATURE,
      `${name}-${size.name}`,
      `${caption} At ${size.width.toString()} by ${size.height.toString()}.`,
    );
  }
  await page.setViewportSize({ width: 1600, height: 900 });
}

test('a 2 seat game: the New Game form, the opening hand, and the table', async ({ page }) => {
  await startGame(page, 2, true);

  // The opening hand: Keep and Mulligan sit next to the hand.
  const keep = page.getByRole('button', { name: 'Keep', exact: true });
  await expect(keep).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'opening-hand', 'The opening hand, with Keep and Mulligan next to it.');
  const passControl = page.locator('div.pass');
  await hoverShot(page, FEATURE, 'keep-hover', 'The hover state of Keep.', keep, passControl);
  await hoverShot(
    page,
    FEATURE,
    'mulligan-hover',
    'The hover state of Mulligan.',
    page.getByRole('button', { name: 'Mulligan' }),
    passControl,
  );
  await keep.click();

  // The other seat shows its hand as a count, never its cards.
  await povSelect(page).selectOption('1');
  await page.getByRole('button', { name: 'Keep', exact: true }).click();
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'table-2-seats',
    'A 2 seat game in Main 1: the seats, the turn bar, the stack and log, the pass control.',
  );
  await hoverShot(
    page,
    FEATURE,
    'pov-hover',
    'The hover state of the point of view menu.',
    povSelect(page),
    page.getByRole('toolbar', { name: 'Turn and phase controls' }),
  );
  await hoverShot(
    page,
    FEATURE,
    'seat-menu-hover',
    'The hover state of the menu of a seat.',
    page.getByRole('button', { name: /^Menu for Seat/ }).first(),
    page.getByLabel('Seat 1 information', { exact: true }),
  );
  await page
    .getByRole('button', { name: /^Menu for Seat/ })
    .first()
    .click();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'seat-menu', 'The menu of a seat: concede and the other seat actions.');
  await page.keyboard.press('Escape');

  // The point of view: each seat, or the Sandbox view that sees everything.
  await povSelect(page).selectOption('sandbox');
  await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'pov-sandbox',
    'The Sandbox point of view: every hand face up, and the Sandbox tools.',
  );
  await povSelect(page).selectOption('0');
  await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
  await atSizes(page, 'table-2-seats', 'A 2 seat game.');
});

for (const seats of [3, 4] as const) {
  test(`a ${seats.toString()} seat game: every seat fits the table`, async ({ page }) => {
    await startGame(page, seats);
    await keepAll(page, seats);
    await povSelect(page).selectOption('0');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
    await expect(page.locator('.other-seats .seat')).toHaveCount(seats - 1);
    await page.mouse.move(5, 5);
    await shot(
      page,
      FEATURE,
      `table-${seats.toString()}-seats`,
      `A ${seats.toString()} seat game: the other seats side by side above the viewer.`,
    );
    await openHand(page);
    await page.locator('.hand-card').first().hover();
    await expect(page.locator('img.zoom')).toBeVisible();
    await shot(
      page,
      FEATURE,
      `hand-zoom-${seats.toString()}-seats`,
      `The open hand and the zoom of a card at ${seats.toString()} seats.`,
    );
    await atSizes(page, `table-${seats.toString()}-seats`, `A ${seats.toString()} seat game.`);
  });
}
