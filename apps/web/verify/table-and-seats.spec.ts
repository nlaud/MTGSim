import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { openHand } from '../e2e/hand';
import {
  CARD,
  clickHandCard,
  passOnce,
  passUntil,
  povSelect,
  seedDeck,
  startSandboxGame,
  syncCards,
  takeSeat,
  tile,
} from '../e2e/table_helpers';
import { clip, hoverShot, shot } from './evidence';

const FEATURE = 'table-and-seats';
const DECKS = ['Verify Alpha', 'Verify Beta', 'Verify Gamma', 'Verify Delta'];
const REINS_DECK = 'Verify Reins';
const CONTROLLED_DECK = 'Verify Controlled';
const SIZES = [
  { name: '1920', width: 1920, height: 1080 },
  { name: '1280', width: 1280, height: 720 },
] as const;

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  for (const name of DECKS) await seedDeck(request, name, '20 Synthetic Plains\n20 Synthetic Bear');
  await seedDeck(request, REINS_DECK, '20 Synthetic Reins\n20 Synthetic Squire');
  await seedDeck(request, CONTROLLED_DECK, '20 Synthetic Forest\n20 Synthetic Squire');
});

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

async function keepAll(page: Page, seats: number) {
  for (let s = 0; s < seats; s++) {
    await povSelect(page).selectOption(String(s));
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
    await page.getByRole('button', { name: 'Keep', exact: true }).click();
  }
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1');
}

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

test('controlling another player: switching perspective and acting for them at 2 seats', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [REINS_DECK, CONTROLLED_DECK], {
    needs: [CARD.reins],
    otherNeeds: [CARD.forest, CARD.squire],
  });
  const meName = `Seat ${(me + 1).toString()}`;
  const oppName = `Seat ${(opp + 1).toString()}`;

  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Reins');
  await page.locator(`#seat-${opp.toString()} .who`).click();
  await passOnce(page);

  const passMode = page.locator('.pass-mode');
  if ((await passMode.getAttribute('aria-pressed')) === 'true') {
    await passMode.click();
  }
  await passUntil(page, (v) => v.activePlayer === opp && v.step === 'preCombatMain');

  await expect(povSelect(page)).toHaveValue(me.toString());
  await expect(page.locator(`#seat-${opp.toString()} .seat-tag.controlled`)).toBeVisible();
  const perspectiveBtn = page.locator('.pass-perspective');
  await expect(perspectiveBtn).toBeVisible();
  await expect(perspectiveBtn).toHaveText(`Switch to ${oppName}`);
  await expect(perspectiveBtn).toHaveAttribute('aria-pressed', 'false');

  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'control-perspective-own',
    `Controlling ${oppName} from ${meName}'s perspective: the Switch to ${oppName} button is shown while Point of view stays on ${meName}.`,
  );
  await hoverShot(
    page,
    FEATURE,
    'control-perspective-own-hover',
    `The hover state of the Switch to ${oppName} button.`,
    perspectiveBtn,
    page.locator('div.pass'),
  );

  await clip(
    page,
    FEATURE,
    'control-perspective-switch',
    `Switching from ${meName}'s perspective to ${oppName}'s controlled perspective.`,
    async () => {
      await perspectiveBtn.click();
      await page.waitForFunction(() => !document.documentElement.classList.contains('vt-pov'));
    },
  );

  await expect(povSelect(page)).toHaveValue(me.toString());
  await expect(page.locator('.viewer-seat-area .seat')).toHaveAttribute(
    'data-seat',
    opp.toString(),
  );
  await expect(perspectiveBtn).toHaveText(`Back to ${meName}`);
  await expect(perspectiveBtn).toHaveAttribute('aria-pressed', 'true');

  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'control-perspective-controlled',
    `In ${oppName}'s controlled perspective, ${meName} sees ${oppName}'s hand and board at the bottom and acts on their behalf.`,
  );
  await hoverShot(
    page,
    FEATURE,
    'control-perspective-controlled-hover',
    `The hover state of the Back to ${meName} button in the controlled perspective.`,
    perspectiveBtn,
    page.locator('div.pass'),
  );

  await clickHandCard(page, 'Synthetic Forest');
  await expect(tile(page, 'viewer', 'Synthetic Forest')).toBeVisible({ timeout: 10000 });
  await clickHandCard(page, 'Synthetic Squire');
  await passOnce(page);
  await expect(tile(page, 'viewer', 'Synthetic Squire')).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'control-perspective-acted',
    `${meName} played Synthetic Forest and cast Synthetic Squire for ${oppName}.`,
  );
  await passOnce(page);

  await passUntil(page, (v) => v.activePlayer === me && v.step === 'preCombatMain');
  await expect(perspectiveBtn).toHaveCount(0);
});

test('controlling another player at 3 seats', async ({ page }) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [REINS_DECK, CONTROLLED_DECK, CONTROLLED_DECK], {
    needs: [CARD.reins],
    otherNeeds: [CARD.forest, CARD.squire],
  });
  const meName = `Seat ${(me + 1).toString()}`;
  const oppName = `Seat ${(opp + 1).toString()}`;

  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Reins');
  await page.locator(`#seat-${opp.toString()} .who`).click();
  await passOnce(page);

  const passMode = page.locator('.pass-mode');
  if ((await passMode.getAttribute('aria-pressed')) === 'true') {
    await passMode.click();
  }
  await passUntil(page, (v) => v.activePlayer === opp && v.step === 'preCombatMain');

  await expect(povSelect(page)).toHaveValue(me.toString());
  const perspectiveBtn = page.locator('.pass-perspective');
  await expect(perspectiveBtn).toBeVisible();
  await expect(perspectiveBtn).toHaveText(`Switch to ${oppName}`);

  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'control-perspective-3-seats-own',
    `At 3 seats, ${meName} sees the Switch to ${oppName} button while ${oppName} is controlled.`,
  );

  await perspectiveBtn.click();
  await page.waitForFunction(() => !document.documentElement.classList.contains('vt-pov'));
  await expect(page.locator('.viewer-seat-area .seat')).toHaveAttribute(
    'data-seat',
    opp.toString(),
  );
  await expect(perspectiveBtn).toHaveText(`Back to ${meName}`);

  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'control-perspective-3-seats-controlled',
    `At 3 seats, switching to ${oppName}'s perspective puts ${oppName} at the bottom and ${meName} with the third seat above.`,
  );

  await clickHandCard(page, 'Synthetic Forest');
  await expect(tile(page, 'viewer', 'Synthetic Forest')).toBeVisible({ timeout: 10000 });
});
