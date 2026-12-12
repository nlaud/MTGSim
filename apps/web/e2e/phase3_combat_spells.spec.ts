import fs from 'node:fs';
import path from 'node:path';
import type { Locator, Page } from '@playwright/test';
import { expect, test } from './fixtures';
import { openHand } from './hand';

const SCREENSHOT_DIR = path.resolve(process.cwd(), 'test-results');

async function takeScreenshot(page: Page, filename: string) {
  fs.mkdirSync(SCREENSHOT_DIR, { recursive: true });
  await page.screenshot({ path: path.join(SCREENSHOT_DIR, filename) });
}

/**
 * Clicks a button that may come and go as play moves on. A plain click waits for the button
 * until the test times out, so a loop that polls the table would stall.
 */
async function tryClick(button: Locator): Promise<void> {
  await button.click({ timeout: 500 }).catch(() => undefined);
}

function povSelect(page: Page) {
  return page.getByRole('combobox', { name: /point of view/i });
}

async function createTokens(
  page: Page,
  opts: {
    name: string;
    seat: string;
    qty: string;
    creature: boolean;
    power?: string;
    toughness?: string;
    keywords?: string[];
  },
) {
  await page.locator('#token-name').fill(opts.name);
  const creature = page.getByRole('checkbox', { name: 'Creature' });
  if ((await creature.isChecked()) !== opts.creature) {
    await creature.click();
  }
  if (opts.power !== undefined) {
    await page.locator('#token-p').fill(opts.power);
  }
  if (opts.toughness !== undefined) {
    await page.locator('#token-t').fill(opts.toughness);
  }
  // The keyword toggles keep their state between tokens, so each one is set as asked.
  for (const chip of await page.locator('.token-keyword').all()) {
    const want = (opts.keywords ?? []).includes((await chip.textContent()) ?? '');
    if ((await chip.getAttribute('aria-pressed')) !== String(want)) {
      await chip.click();
    }
  }
  await page.locator('#token-seat').selectOption(opts.seat);
  await page.locator('#token-qty').fill(opts.qty);
  await page.getByRole('button', { name: /create tokens/i }).click();
}

/** Starts a game with both seats kept, in the sandbox. */
async function startSandboxGame(page: Page) {
  await page.goto('/');
  await page.getByLabel('Seat 1').selectOption({ label: 'Red Combat Deck (40 cards)' });
  await page.getByLabel('Seat 2').selectOption({ label: 'Green Combat Deck (40 cards)' });
  await page.getByLabel('Seed (optional)').fill('42');
  await page.getByRole('button', { name: 'Start Game' }).click();
  await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
  await page.getByRole('button', { name: 'Keep', exact: true }).click();
  await povSelect(page).selectOption('1');
  await page.getByRole('button', { name: 'Keep', exact: true }).click();
  await povSelect(page).selectOption('sandbox');
}

/** Seat 1 attacks with its creatures named `name`, and Seat 2 is shown to block. */
async function attackAndShowBlocker(page: Page, name: string, count: number) {
  await povSelect(page).selectOption('0');
  await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
  const noAttackers = page.getByRole('button', { name: 'No attackers' });
  await expect(async () => {
    if (!(await noAttackers.isVisible())) {
      await tryClick(page.getByRole('button', { name: 'Pass priority' }));
    }
    await expect(noAttackers).toBeVisible({ timeout: 1000 });
  }).toPass({ timeout: 20000 });
  await page.locator('.viewer-seat-area .bf-tile.legal-attacker', { hasText: name }).click();
  if (count > 1) {
    await page
      .getByRole('dialog', { name: `Attack with ${name}` })
      .getByRole('button', { name: `Attack with ${count.toString()}` })
      .click();
  }
  await page.getByRole('button', { name: `Attack (${count.toString()})` }).click();
  await povSelect(page).selectOption('1');
  await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
  await expect(page.getByRole('button', { name: 'No blockers' })).toBeVisible({ timeout: 10000 });
}

/** The creatures that the tiles show, counting each pile. */
async function creatureCount(tiles: Locator): Promise<number> {
  return tiles.evaluateAll((els) =>
    els.reduce(
      (sum, el) => sum + Number(/^(\d+)/.exec(el.getAttribute('aria-label') ?? '')?.[1] ?? 0),
      0,
    ),
  );
}

test.describe('Phase 3 Playable Core E2E', () => {
  test.beforeAll(async ({ request }) => {
    const statusRes = await request.get('/api/cards/status');
    const status = (await statusRes.json()) as { state: string };
    if (status.state !== 'ready') {
      await request.post('/api/cards/update');
      for (let i = 0; i < 40; i++) {
        await new Promise((r) => setTimeout(r, 500));
        const res = await request.get('/api/cards/status');
        const s = (await res.json()) as { state: string };
        if (s.state === 'ready') {
          break;
        }
      }
    }

    // Seed test decks with Phase 3 invented cards
    await request.post('/api/decks', {
      data: {
        name: 'Red Combat Deck',
        format: 'freeform',
        text: '20 Synthetic Mountain\n10 Synthetic Bolt\n10 Synthetic Giant',
      },
    });

    await request.post('/api/decks', {
      data: {
        name: 'Green Combat Deck',
        format: 'freeform',
        text: '15 Synthetic Forest\n15 Synthetic Trampler\n10 Synthetic Beast',
      },
    });

    await request.post('/api/decks', {
      data: {
        name: 'Insight Deck',
        format: 'freeform',
        text: '24 Synthetic Mountain\n16 Synthetic Insight',
      },
    });

    fs.mkdirSync(SCREENSHOT_DIR, { recursive: true });
  });

  test('A card drawn by a spell stays hidden until it flies in from the library', async ({
    page,
  }) => {
    await page.goto('/');
    await page.getByLabel('Seat 1').selectOption({ label: 'Insight Deck (40 cards)' });
    await page.getByLabel('Seat 2').selectOption({ label: 'Green Combat Deck (40 cards)' });
    await page.getByLabel('Seed (optional)').fill('42');
    await page.getByRole('button', { name: 'Start Game' }).click();
    await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
    await page.getByRole('button', { name: 'Keep', exact: true }).click();
    await povSelect(page).selectOption('1');
    await page.getByRole('button', { name: 'Keep', exact: true }).click();
    await expect(page.locator('.second-bar .phase > .on')).toContainText('Main 1');
    await expect(page.locator('.viewer-seat-area .who')).toContainText('Seat 1');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));

    // Full control keeps Seat 1 on screen while it casts and the spell resolves.
    await page.locator('.pass-mode').click();
    await expect(page.locator('.pass-mode')).toContainText('Seat 1: Full control');
    await openHand(page);
    await page.locator('.hand .hand-card[aria-label^="Synthetic Mountain"]').first().click();
    await expect(page.locator('.viewer-seat-area .bf-tile')).toHaveCount(1);
    await openHand(page);
    await page.locator('.hand .hand-card[aria-label^="Synthetic Insight"]').first().click();
    await page.getByRole('button', { name: 'Auto pay' }).click();
    await expect(page.locator('.stack-panel .stk')).toHaveCount(1);
    await page.waitForFunction(() => !document.querySelector('.flying-card'));

    // Record each frame: whether each card new to the hand shows, and whether a drawn card
    // is flying to it.
    await page.evaluate(() => {
      const w = window as unknown as { frames: string[] };
      w.frames = [];
      const old = new Set(
        [...document.querySelectorAll<HTMLElement>('.hand [data-card-key]')].map(
          (el) => el.dataset.cardKey,
        ),
      );
      const tick = () => {
        const fresh = [...document.querySelectorAll<HTMLElement>('.hand [data-card-key]')].filter(
          (el) => !old.has(el.dataset.cardKey),
        );
        const flying = document.querySelectorAll(
          '.flying-card:not(.flying-zone):not(.flying-play):not(.flying-back)',
        ).length;
        for (const el of fresh) {
          const shown = getComputedStyle(el).visibility !== 'hidden';
          w.frames.push(`${shown ? 'shown' : 'hidden'}${flying > 0 ? ' flying' : ''}`);
        }
        requestAnimationFrame(tick);
      };
      requestAnimationFrame(tick);
    });
    await page.getByRole('button', { name: 'Pass priority' }).click();
    await expect(page.locator('.stack-panel .stk')).toHaveCount(0, { timeout: 10000 });
    await page.waitForFunction(
      () => (window as unknown as { frames: string[] }).frames.at(-1) === 'shown',
    );
    const frames = await page.evaluate(() => (window as unknown as { frames: string[] }).frames);
    // The drawn card hides from its first frame while its copy flies, then shows for good.
    const runs = frames.filter((f, i) => f !== frames[i - 1]);
    expect(runs).toEqual(['hidden flying', 'shown']);
  });

  test('Cast with target, auto pay & manual pay, stack hover arrows, and respond on stack', async ({
    page,
  }) => {
    // 1. Start game with Red Combat Deck and Green Combat Deck
    await page.goto('/');
    await page.getByLabel('Seat 1').selectOption({ label: 'Red Combat Deck (40 cards)' });
    await page.getByLabel('Seat 2').selectOption({ label: 'Green Combat Deck (40 cards)' });
    await page.getByLabel('Seed (optional)').fill('42');
    await page.getByRole('button', { name: 'Start Game' }).click();
    await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });

    // 2. Both seats keep opening hands. Each prompt says where the seat plays in turn order.
    await expect(page.getByRole('button', { name: 'Keep', exact: true })).toBeVisible();
    await expect(page.locator('.mulligan-info')).toContainText(
      'Seat 1: Keep opening hand? (1st, on the play)',
    );
    await page.getByRole('button', { name: 'Keep', exact: true }).click();
    await povSelect(page).selectOption('1');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
    await expect(page.getByRole('button', { name: 'Keep', exact: true })).toBeVisible();
    await expect(page.locator('.mulligan-info')).toContainText(
      'Seat 2: Keep opening hand? (2nd, on the draw)',
    );
    await takeScreenshot(page, 'mulligan-turn-order.png');
    await page.getByRole('button', { name: 'Keep', exact: true }).click();

    // Reached Main 1
    await expect(page.locator('.second-bar .phase > .on')).toContainText('Main 1');
    await povSelect(page).selectOption('0');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));

    // Enable Full Control so auto pass does not skip priority
    await page.locator('.pass-mode').click();

    // 3. Seat 1 plays a land (Synthetic Mountain)
    const land = page.locator('.hand-card.playable').first();
    await expect(land).toBeVisible({ timeout: 5000 });
    await openHand(page);
    await land.click();
    await expect(
      page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Mountain' }),
    ).toBeVisible();

    // 4. Seat 1 casts Synthetic Bolt by clicking it in hand
    const boltInHand = page.locator('.hand-card.castable').first();
    await expect(boltInHand).toBeVisible();
    await openHand(page);
    await boltInHand.click();

    // Legal targets get target-legal outline (Seat 2 player)
    const opponentSeat = page.locator('.other-seats .who.target-legal');
    await expect(opponentSeat).toBeVisible();
    await takeScreenshot(page, 'cast-target.png');

    // Click opponent to target Seat 2
    await opponentSeat.click();

    // 5. Pay panel appears. Cancel puts the spell back, with nothing tapped.
    const autoPayBtn = page.getByRole('button', { name: 'Auto pay' });
    await expect(autoPayBtn).toBeVisible();
    await page.getByRole('button', { name: 'Cancel' }).click();
    await expect(autoPayBtn).toBeHidden();
    await expect(page.locator('.hand-card.castable').first()).toBeVisible();
    await expect(
      page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Mountain' }),
    ).not.toHaveAttribute('aria-label', /tapped/);

    // Cast it again, and pay with Space.
    await openHand(page);
    await page.locator('.hand-card.castable').first().click();
    await page.locator('.other-seats .who.target-legal').click();
    await expect(autoPayBtn).toBeVisible();
    await takeScreenshot(page, 'auto-pay.png');
    await page.keyboard.press('Space');

    // 6. Spell moves to stack
    const stackEntry = page.locator('.stack-list .stk', { hasText: 'Synthetic Bolt' });
    await expect(stackEntry).toBeVisible();
    await takeScreenshot(page, 'respond-stack.png');

    // 7. Hover stack entry to reveal stack hover arrows
    await stackEntry.hover();
    await expect(page.locator('.table-arrows-overlay')).toBeVisible();
    await takeScreenshot(page, 'stack-hover-arrows.png');
  });

  test('Space pays and passes after a click leaves focus on the creature targeted', async ({
    page,
  }) => {
    await page.goto('/');
    await page.getByLabel('Seat 1').selectOption({ label: 'Red Combat Deck (40 cards)' });
    await page.getByLabel('Seat 2').selectOption({ label: 'Green Combat Deck (40 cards)' });
    await page.getByLabel('Seed (optional)').fill('42');
    await page.getByRole('button', { name: 'Start Game' }).click();
    await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
    await page.getByRole('button', { name: 'Keep', exact: true }).click();
    await povSelect(page).selectOption('1');
    await page.getByRole('button', { name: 'Keep', exact: true }).click();

    await povSelect(page).selectOption('sandbox');
    await createTokens(page, {
      name: 'Synthetic Wall',
      seat: '1',
      qty: '1',
      creature: true,
      power: '0',
      toughness: '5',
    });
    await povSelect(page).selectOption('0');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
    await expect(page.locator('.second-bar .phase > .on')).toContainText('Main 1');
    await page.locator('.pass-mode').click();
    await openHand(page);
    await page.locator('.hand-card.playable').first().click();
    await openHand(page);
    await page.locator('.hand-card.castable').first().click();

    // Every card that changes zones flies. Record the flights as they start.
    await page.evaluate(() => {
      const w = window as unknown as { flights: string[] };
      w.flights = [];
      new MutationObserver((records) => {
        for (const r of records) {
          for (const n of r.addedNodes) {
            if (n instanceof HTMLElement && n.classList.contains('flying-zone')) {
              w.flights.push(n.querySelector('img') ? 'face' : 'back');
            }
          }
        }
      }).observe(document.body, { childList: true });
    });
    const flights = () =>
      page.evaluate(() => (window as unknown as { flights: string[] }).flights.length);

    // Space pays once the creature is picked as the target.
    const wall = page.locator('.other-seats .bf-tile', { hasText: 'Synthetic Wall' });
    await wall.and(page.locator('.target-legal')).click();
    await expect(page.getByRole('button', { name: 'Auto pay' })).toBeVisible();
    await page.keyboard.press('Space');
    await expect(page.locator('.stack-list .stk', { hasText: 'Synthetic Bolt' })).toBeVisible();
    // The bolt flew from the hand to the stack.
    await expect.poll(flights).toBe(1);

    // A click on a card in hand leaves focus on it, and so do clicks on a button that stays,
    // such as Full control turned off and on again. Space still passes priority instead of
    // pressing that button, and the bolt resolves once Seat 2 passes too.
    // A card that cannot be played now, so the click only moves focus.
    const handCard = page.locator('.hand-card:not(.castable):not(.playable)').first();
    await openHand(page);
    await handCard.click();
    await expect(handCard).toBeFocused();
    const fullControl = page.locator('.pass-mode');
    await fullControl.click();
    await fullControl.click();
    await expect(fullControl).toBeFocused();
    await expect(fullControl).toContainText('Full control');
    await expect(page.getByRole('button', { name: 'Pass priority' })).toBeEnabled();
    await page.keyboard.press('Space');
    await expect(page.locator('.stack-list .stk', { hasText: 'Synthetic Bolt' })).toBeHidden();
    // It resolved and flew from the stack to the graveyard.
    await expect.poll(flights).toBe(2);
    await expect(page.getByLabel(/Seat 1's graveyard, 1 card\./)).toBeVisible();
    await expect(fullControl).toContainText('Full control');
  });

  test('Attack and block with part of a pile, and win with combat damage', async ({ page }) => {
    await page.goto('/');
    await page.getByLabel('Seat 1').selectOption({ label: 'Red Combat Deck (40 cards)' });
    await page.getByLabel('Seat 2').selectOption({ label: 'Green Combat Deck (40 cards)' });
    await page.getByLabel('Seed (optional)').fill('42');
    await page.getByRole('button', { name: 'Start Game' }).click();
    await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });

    await page.getByRole('button', { name: 'Keep', exact: true }).click();
    await povSelect(page).selectOption('1');
    await page.getByRole('button', { name: 'Keep', exact: true }).click();

    // Set up the board in the sandbox: five attackers, two blockers and a defender at 6 life.
    await povSelect(page).selectOption('sandbox');
    await createTokens(page, {
      name: 'Synthetic Giant',
      seat: '0',
      qty: '5',
      creature: true,
      power: '3',
      toughness: '2',
    });
    await createTokens(page, {
      name: 'Synthetic Trampler',
      seat: '1',
      qty: '2',
      creature: true,
      power: '4',
      toughness: '3',
    });
    const seat2Life = page.locator('.who', { hasText: 'Seat 2' }).locator('.life.editable');
    await seat2Life.click();
    await page.getByRole('textbox', { name: 'Set life for Seat 2' }).fill('6');
    await page.getByRole('button', { name: 'Set', exact: true }).click();
    await expect(seat2Life).toHaveText('6');

    // Seat 1 passes until it declares attackers.
    await povSelect(page).selectOption('0');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
    const noAttackers = page.getByRole('button', { name: 'No attackers' });
    await expect(async () => {
      if (!(await noAttackers.isVisible())) {
        await tryClick(page.getByRole('button', { name: 'Pass priority' }));
      }
      await expect(noAttackers).toBeVisible({ timeout: 1000 });
    }).toPass({ timeout: 20000 });

    // A pile asks how many of its creatures attack.
    await page
      .locator('.viewer-seat-area .bf-tile.legal-attacker', { hasText: 'Synthetic Giant' })
      .click();
    const attackDialog = page.getByRole('dialog', { name: 'Attack with Synthetic Giant' });
    const attackCount = attackDialog.getByLabel('How many Synthetic Giant');
    await expect(attackCount).toHaveValue('5');
    await attackCount.fill('6');
    await expect(attackDialog.getByText('Enter a whole number from 1 to 5.')).toBeVisible();
    await expect(attackDialog.getByRole('button', { name: 'Attack', exact: true })).toBeDisabled();
    await attackCount.fill('3');
    await takeScreenshot(page, 'attack-pile-picker.png');
    await attackDialog.getByRole('button', { name: 'Attack with 3' }).click();
    await expect(attackDialog).toBeHidden();
    // Before the declaration, the pile already shows as the 3 that attack and the 2 that stay.
    await expect(
      page.getByRole('button', { name: '3 Synthetic Giant, tapped, attacking' }),
    ).toBeVisible();
    await expect(page.getByRole('button', { name: '2 Synthetic Giant' })).toBeVisible();
    // Space declares the attackers, even though the click left focus on the pile.
    await page.keyboard.press('Space');
    await expect(page.getByRole('button', { name: 'Attack (3)' })).toBeHidden();

    // Seat 2 blocks one of the three attackers with one of its two blockers.
    await povSelect(page).selectOption('1');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
    const noBlockers = page.getByRole('button', { name: 'No blockers' });
    await expect(noBlockers).toBeVisible({ timeout: 10000 });
    const trampler = page.locator('.viewer-seat-area .bf-tile.legal-blocker', {
      hasText: 'Synthetic Trampler',
    });
    const attacker = page.locator('.other-seats .bf-tile.attacking').first();
    const field = await page.locator('.table-field').boundingBox();
    if (!field) throw new Error('The battlefield has no box');
    // Empty space in the middle of the field, left of the creatures.
    const empty = { x: field.x + 12, y: field.y + field.height / 2 };
    const aimArrow = page.locator('.combat-arrow.block');
    const arrowEnd = async () => ({
      x: Number(await aimArrow.getAttribute('x2')),
      y: Number(await aimArrow.getAttribute('y2')),
    });

    // A picked blocker's arrow follows the pointer, and a click on empty space drops it.
    await trampler.click();
    await expect(page.locator('.bf-tile.selected-blocker')).toHaveCount(1);
    await page.mouse.move(empty.x, empty.y, { steps: 4 });
    await expect(aimArrow).toHaveCount(1);
    expect(await arrowEnd()).toEqual(empty);
    await page.mouse.move(empty.x + 40, empty.y - 30, { steps: 4 });
    await expect.poll(arrowEnd).toEqual({ x: empty.x + 40, y: empty.y - 30 });
    // Over an attacker, the arrow lands on its edge.
    await attacker.hover();
    const giant = await attacker.locator('.face').boundingBox();
    if (!giant) throw new Error('The attacker has no box');
    await expect
      .poll(async () => {
        const end = await arrowEnd();
        return (
          end.x >= giant.x - 8 &&
          end.x <= giant.x + giant.width + 8 &&
          end.y >= giant.y - 8 &&
          end.y <= giant.y + giant.height + 8
        );
      })
      .toBe(true);
    await page.mouse.click(empty.x, empty.y);
    await expect(aimArrow).toHaveCount(0);
    await expect(page.locator('.bf-tile.selected-blocker')).toHaveCount(0);

    await trampler.click();
    await attacker.click();
    const blockDialog = page.getByRole('dialog', { name: 'Block Synthetic Giant' });
    // The defender picks how many of the three attackers to block, and how many blockers go
    // on each. It starts at one blocker on each of two attackers.
    const blockCount = blockDialog.getByLabel('How many Synthetic Giant to block');
    await expect(blockCount).toHaveValue('2');
    await expect(blockDialog.getByLabel('Synthetic Trampler on each Synthetic Giant')).toHaveValue(
      '1',
    );
    await blockCount.fill('1');
    await blockDialog.getByRole('button', { name: 'Block with 1' }).click();
    await expect(page.getByRole('button', { name: 'Block (1)' })).toBeVisible();

    // Clicking the blocking creature picks it back up, and a click away undoes the block.
    const blocking = page.locator('.viewer-seat-area .bf-tile[data-part="block"]');
    await blocking.click();
    await expect(blocking).toHaveCount(0);
    await expect(page.locator('.bf-tile.selected-blocker')).toHaveCount(1);
    await page.mouse.click(empty.x, empty.y);
    await expect(noBlockers).toBeVisible();
    await expect(aimArrow).toHaveCount(0);

    await trampler.click();
    await attacker.click();
    await blockCount.fill('1');
    await blockDialog.getByRole('button', { name: 'Block with 1' }).click();
    // Arrows show the picked block and the declared attack.
    await expect(page.locator('.combat-arrow.block')).toHaveCount(1);
    await expect(page.locator('.combat-arrow.attack').first()).toBeVisible();
    await takeScreenshot(page, 'block-declaration.png');
    await page.getByRole('button', { name: 'Block (1)' }).click();

    // Auto pass moves through combat damage: two unblocked attackers deal 6 and win the game.
    const banner = page.getByRole('status').filter({ hasText: 'Game over' });
    await expect(banner).toBeVisible({ timeout: 10000 });
    await expect(banner).toContainText('Seat 1 wins');
    await expect(banner).toContainText('Seat 2 lost');
    // Combat arrows do not cross the winner banner.
    await expect(page.locator('.combat-arrow')).toHaveCount(0);
    await expect(page.locator('.pass-status')).toContainText('Game over');
    await expect(page.getByLabel('Life: 0')).toBeVisible();
    // The loser's board stays on the table when the game ends.
    await expect(page.getByLabel('Seat 2 battlefield')).toContainText('Synthetic Trampler');
    await takeScreenshot(page, 'game-over-lethal.png');

    // New game goes back to the start screen.
    await page.getByRole('button', { name: 'New game' }).click();
    await expect(page.getByRole('heading', { name: 'Start a New Game' })).toBeVisible();
  });

  test('Highlights only mana sources for the deciding seat, taps picked attackers, and smashes once', async ({
    page,
  }) => {
    await page.goto('/');
    await page.getByLabel('Seat 1').selectOption({ label: 'Red Combat Deck (40 cards)' });
    await page.getByLabel('Seat 2').selectOption({ label: 'Green Combat Deck (40 cards)' });
    await page.getByLabel('Seed (optional)').fill('42');
    await page.getByRole('button', { name: 'Start Game' }).click();
    await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
    await page.getByRole('button', { name: 'Keep', exact: true }).click();
    await povSelect(page).selectOption('1');
    await page.getByRole('button', { name: 'Keep', exact: true }).click();

    await povSelect(page).selectOption('sandbox');
    await createTokens(page, {
      name: 'Synthetic Giant',
      seat: '0',
      qty: '3',
      creature: true,
      power: '3',
      toughness: '2',
    });
    await povSelect(page).selectOption('0');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
    const land = page.locator('.hand .hand-card.playable').first();
    await expect(async () => {
      if (!(await land.isVisible())) {
        await tryClick(page.getByRole('button', { name: 'Pass priority' }));
      }
      await expect(land).toBeVisible({ timeout: 1000 });
    }).toPass({ timeout: 20000 });
    await page.locator('.pass-mode').click();

    // Seat 1 plays a land. Only the land, a mana source, lights up, and only for Seat 1.
    await openHand(page);
    await land.click();
    const mountain = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Mountain' });
    await expect(mountain).toHaveClass(/mana-clickable/);
    const giants = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Giant' });
    await expect(giants).not.toHaveClass(/mana-clickable/);
    await povSelect(page).selectOption('1');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
    await expect(page.locator('.bf-tile.mana-clickable')).toHaveCount(0);
    await povSelect(page).selectOption('0');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));

    // Count every combat smash from here on.
    await page.evaluate(() => {
      const w = window as unknown as { smashes: number; lifeAtSmash: string[]; turns: number };
      w.smashes = 0;
      w.lifeAtSmash = [];
      w.turns = 0;
      // The original method is called with the right element below.
      // eslint-disable-next-line @typescript-eslint/unbound-method
      const animate = Element.prototype.animate;
      Element.prototype.animate = function (this: Element, frames, options) {
        if (JSON.stringify(frames).includes('"rotate"') && this.closest('.bf-tile, .tap-ghost')) {
          w.turns += 1;
        }
        if (JSON.stringify(frames).includes('"scale":"1.08"')) {
          w.smashes += 1;
          for (const life of document.querySelectorAll('[aria-label^="Life: "]')) {
            w.lifeAtSmash.push(life.textContent);
          }
        }
        return animate.call(this, frames, options);
      };
    });

    const noAttackers = page.getByRole('button', { name: 'No attackers' });
    await expect(async () => {
      if (!(await noAttackers.isVisible())) {
        await tryClick(page.getByRole('button', { name: 'Pass priority' }));
      }
      await expect(noAttackers).toBeVisible({ timeout: 1000 });
    }).toPass({ timeout: 20000 });

    // A picked attacker taps at once and moves up. It may reach past its lane, in front of the
    // board, but stays whole on the table.
    await giants.click();
    const dialog = page.getByRole('dialog', { name: 'Attack with Synthetic Giant' });
    await dialog.getByRole('button', { name: 'Attack with 3' }).click();
    await expect(giants).toHaveAttribute('aria-label', /tapped, attacking/);
    await page.waitForTimeout(400);
    const onTable = await giants.evaluate((tile) => {
      const field = tile.closest('.table-field');
      const face = tile.querySelector('.face');
      if (!field || !face) return false;
      const box = face.getBoundingClientRect();
      const area = field.getBoundingClientRect();
      return box.top >= area.top && box.bottom <= area.bottom;
    });
    expect(onTable).toBe(true);
    await takeScreenshot(page, 'attacker-picked.png');
    // The picked attackers already show tapped, so declaring them does not turn them again.
    await page.evaluate(() => {
      (window as unknown as { turns: number }).turns = 0;
    });
    await page.getByRole('button', { name: 'Attack (3)' }).click();
    await expect(page.getByRole('button', { name: 'Attack (3)' })).toBeHidden();
    await page.waitForTimeout(500);
    expect(await page.evaluate(() => (window as unknown as { turns: number }).turns)).toBe(0);

    // Full control stops Seat 1 at each step, so it passes until combat damage is dealt.
    // The smash plays once, and later updates do not play it again.
    const damaged = page.getByLabel('Life: 11');
    await expect(async () => {
      if (!(await damaged.isVisible())) {
        await tryClick(page.getByRole('button', { name: 'Pass priority' }));
      }
      await expect(damaged).toBeVisible({ timeout: 1000 });
    }).toPass({ timeout: 20000 });
    await expect
      .poll(() => page.evaluate(() => (window as unknown as { smashes: number }).smashes))
      .toBe(1);
    // Life totals change only after the smash: while it plays, both still read 20.
    const lifeAtSmash = await page.evaluate(
      () => (window as unknown as { lifeAtSmash: string[] }).lifeAtSmash,
    );
    expect(lifeAtSmash).toEqual(['20', '20']);
    for (let i = 0; i < 3; i++) {
      await tryClick(page.getByRole('button', { name: 'Pass priority' }));
      await page.waitForTimeout(300);
    }
    expect(await page.evaluate(() => (window as unknown as { smashes: number }).smashes)).toBe(1);
  });

  test('Only creatures that attack move or smash, in every later combat too', async ({ page }) => {
    test.setTimeout(120000);
    await page.goto('/');
    await page.getByLabel('Seat 1').selectOption({ label: 'Red Combat Deck (40 cards)' });
    await page.getByLabel('Seat 2').selectOption({ label: 'Green Combat Deck (40 cards)' });
    await page.getByLabel('Seed (optional)').fill('42');
    await page.getByRole('button', { name: 'Start Game' }).click();
    await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
    await page.getByRole('button', { name: 'Keep', exact: true }).click();
    await povSelect(page).selectOption('1');
    await page.getByRole('button', { name: 'Keep', exact: true }).click();

    await povSelect(page).selectOption('sandbox');
    await createTokens(page, {
      name: 'Synthetic Giant',
      seat: '0',
      qty: '3',
      creature: true,
      power: '3',
      toughness: '2',
    });
    await createTokens(page, {
      name: 'Synthetic Trampler',
      seat: '1',
      qty: '2',
      creature: true,
      power: '4',
      toughness: '3',
    });
    await povSelect(page).selectOption('0');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));

    // Record each tile that starts to show as attacking, and each smash, with the turn.
    await page.evaluate(() => {
      const w = window as unknown as { motion: string[] };
      w.motion = [];
      const turn = () => document.querySelector('.second-bar .turn-label')?.textContent ?? '';
      const seen = new WeakSet<Element>();
      const scan = () => {
        for (const tile of document.querySelectorAll('.bf-tile.attacking')) {
          if (!seen.has(tile)) {
            seen.add(tile);
            w.motion.push(`${turn()} attacking ${tile.getAttribute('aria-label') ?? ''}`);
          }
        }
        for (const tile of document.querySelectorAll('.bf-tile:not(.attacking)')) {
          seen.delete(tile);
        }
      };
      new MutationObserver(scan).observe(document.body, {
        subtree: true,
        childList: true,
        attributes: true,
        attributeFilter: ['class'],
      });
      // The original method is called with the right element below.
      // eslint-disable-next-line @typescript-eslint/unbound-method
      const animate = Element.prototype.animate;
      Element.prototype.animate = function (this: Element, frames, options) {
        if (JSON.stringify(frames).includes('"scale":"1.08"')) {
          w.motion.push(`${turn()} smash ${this.getAttribute('aria-label') ?? ''}`);
        }
        return animate.call(this, frames, options);
      };
    });

    const passUntil = async (target: ReturnType<typeof page.getByRole>) => {
      await expect(async () => {
        if (!(await target.isVisible())) {
          await tryClick(page.getByRole('button', { name: 'Pass priority' }));
        }
        await expect(target).toBeVisible({ timeout: 1000 });
      }).toPass({ timeout: 30000 });
    };

    // Turn 1: Seat 1 attacks with its Giants, and Seat 2 does not block.
    const noAttackers = page.getByRole('button', { name: 'No attackers' });
    await passUntil(noAttackers);
    await page
      .locator('.viewer-seat-area .bf-tile.legal-attacker', { hasText: 'Synthetic Giant' })
      .click();
    await page
      .getByRole('dialog', { name: 'Attack with Synthetic Giant' })
      .getByRole('button', { name: 'Attack with 3' })
      .click();
    await page.getByRole('button', { name: 'Attack (3)' }).click();
    await passUntil(page.getByRole('button', { name: 'No blockers' }));
    await page.getByRole('button', { name: 'No blockers' }).click();
    await expect(page.getByLabel('Life: 11')).toBeVisible({ timeout: 10000 });

    // Turns 2 and 3: nobody attacks. Play goes on until turn 4 starts.
    await expect(async () => {
      if (await noAttackers.isVisible()) {
        await tryClick(noAttackers);
      } else if (await page.getByText(/^Discard \d+ card/).isVisible()) {
        await openHand(page);
        await tryClick(page.locator('.hand .hand-card').first());
        await tryClick(page.getByRole('button', { name: 'Confirm' }));
      } else {
        await tryClick(page.getByRole('button', { name: 'Pass priority' }));
      }
      await expect(page.locator('.second-bar .turn-label')).toContainText('Turn 4', {
        timeout: 300,
      });
    }).toPass({ timeout: 90000 });

    const motion = await page.evaluate(() => (window as unknown as { motion: string[] }).motion);
    const later = motion.filter((m) => !m.startsWith('Turn 1 '));
    expect(later, motion.join(' | ')).toEqual([]);
    expect(motion.filter((m) => m.includes(' smash '))).toHaveLength(1);
  });

  test('Split a blocking pile over attackers, gang up from two piles, and undo a block', async ({
    page,
  }) => {
    test.setTimeout(90000);
    await startSandboxGame(page);
    const token = (name: string, seat: string, qty: string, power: string, toughness: string) =>
      createTokens(page, { name, seat, qty, creature: true, power, toughness });
    await token('Synthetic Ogre', '0', '3', '3', '3');
    await token('Synthetic Squire', '1', '4', '2', '1');
    await token('Synthetic Knight', '1', '1', '2', '2');
    await token('Synthetic Wall', '1', '1', '0', '4');
    await attackAndShowBlocker(page, 'Synthetic Ogre', 3);

    const mine = (name: string) =>
      page.locator('.viewer-seat-area .bf-tile:not([data-part])', { hasText: name });
    const ogres = page.locator('.other-seats .bf-tile', { hasText: 'Synthetic Ogre' });
    const ogreRest = page.locator('.other-seats .bf-tile.attacking:not([data-part])');
    const ogresBlocked = page.locator('.other-seats .bf-tile[data-part="blocked"]');

    // A single Wall blocks one Ogre: that Ogre leaves the pile for a tile of its own.
    await mine('Synthetic Wall').click();
    await ogres.first().click();
    await expect(ogresBlocked).toHaveCount(1);
    await expect(ogreRest).toHaveAttribute('aria-label', /^2 Synthetic Ogre/);
    expect(await creatureCount(ogres)).toBe(3);

    // The Squires split three on one Ogre and one on the other, in two groups.
    await mine('Synthetic Squire').click();
    await ogreRest.click();
    const dialog = page.getByRole('dialog', { name: 'Block Synthetic Ogre' });
    await dialog.getByRole('button', { name: 'All on one' }).click();
    await expect(dialog.getByLabel('Synthetic Squire on each Synthetic Ogre')).toHaveValue('4');
    await dialog.getByLabel('Synthetic Squire on each Synthetic Ogre').fill('3');
    await dialog.getByRole('button', { name: 'Add a group' }).click();
    await expect(dialog.getByLabel('Synthetic Squire on each Synthetic Ogre, group 2')).toHaveValue(
      '1',
    );
    await expect(dialog.getByRole('status')).toHaveText(
      'Uses 4 of 4 Synthetic Squire on 2 of 2 Synthetic Ogre.',
    );
    await takeScreenshot(page, 'block-groups.png');
    await dialog.getByRole('button', { name: 'Block with 4' }).click();
    await expect(ogresBlocked).toHaveCount(3);
    await expect(ogreRest).toHaveCount(0);
    await expect(
      page.locator('.viewer-seat-area .bf-tile[data-part="block"]', { hasText: 'Squire' }),
    ).toHaveCount(2);

    // The Knight joins the Wall on its Ogre, so no Ogre is left unblocked or taken twice.
    await mine('Synthetic Knight').click();
    await ogresBlocked.first().click();
    await expect(ogresBlocked).toHaveCount(3);
    await expect(page.locator('.combat-arrow.block')).toHaveCount(4);
    await expect(page.getByRole('button', { name: 'Block (6)' })).toBeVisible();
    await takeScreenshot(page, 'block-plan.png');

    // Clicking the lone blocking Squire picks it up, and a click away undoes its block.
    const field = await page.locator('.table-field').boundingBox();
    if (!field) throw new Error('The battlefield has no box');
    await page
      .locator('.viewer-seat-area .bf-tile[data-part="block"][aria-label^="1 Synthetic Squire"]')
      .click();
    await expect(page.getByRole('button', { name: 'Block (5)' })).toBeVisible();
    await page.mouse.click(field.x + 12, field.y + field.height / 2);
    await expect(page.locator('.bf-tile.selected-blocker')).toHaveCount(0);
    await expect(ogreRest).toHaveAttribute('aria-label', /^1 Synthetic Ogre/);
    await mine('Synthetic Squire').click();
    await ogreRest.click();
    await expect(page.getByRole('button', { name: 'Block (6)' })).toBeVisible();
    await page.getByRole('button', { name: 'Block (6)' }).click();

    // Seat 1 divides the damage of the Ogres blocked by more than one creature, and takes the
    // suggestion: lethal damage to each blocker in the order they blocked.
    const damage = page.getByRole('dialog', { name: 'Assign combat damage' });
    await expect(damage).toBeVisible({ timeout: 10000 });
    await expect(damage.getByRole('region')).toHaveCount(2);
    await damage.getByRole('button', { name: 'Assign damage' }).click();

    // The Ogre with three Squires dies and kills them; the Ogre with one Squire kills it; the
    // Wall takes the third Ogre's 3 and the Knight takes nothing. Play moves on, and the view
    // may follow it to another seat, so the seats are named.
    const onSeat = (seat: number, name: string) =>
      page.locator(`.seat[data-seat="${seat.toString()}"] .bf-tile`, { hasText: name });
    await expect(async () => {
      await tryClick(page.getByRole('button', { name: 'Pass priority' }));
      expect(await creatureCount(onSeat(0, 'Synthetic Ogre'))).toBe(2);
      await expect(onSeat(1, 'Synthetic Squire')).toHaveCount(0, { timeout: 300 });
    }).toPass({ timeout: 20000 });
    await expect(onSeat(1, 'Synthetic Wall')).toHaveCount(1);
    await expect(onSeat(1, 'Synthetic Knight')).toHaveCount(1);
    await expect(page.locator('.seat[data-seat="1"] .who .life')).toHaveText('20');
  });

  test('A deathtouch trampler hits each blocker in order, then the player', async ({ page }) => {
    test.setTimeout(90000);
    await startSandboxGame(page);
    await createTokens(page, {
      name: 'Synthetic Viper',
      seat: '0',
      qty: '1',
      creature: true,
      power: '5',
      toughness: '6',
      keywords: ['Trample', 'Deathtouch'],
    });
    await createTokens(page, {
      name: 'Synthetic Bear',
      seat: '1',
      qty: '2',
      creature: true,
      power: '2',
      toughness: '2',
    });
    await createTokens(page, {
      name: 'Synthetic Guard',
      seat: '1',
      qty: '1',
      creature: true,
      power: '1',
      toughness: '4',
    });
    await attackAndShowBlocker(page, 'Synthetic Viper', 1);

    // Record the Viper's charge and every damage number, in the order they show.
    await page.evaluate(() => {
      const w = window as unknown as { charges: number[]; floats: string[] };
      w.charges = [];
      w.floats = [];
      // The original method is called with the right element below.
      // eslint-disable-next-line @typescript-eslint/unbound-method
      const animate = Element.prototype.animate;
      Element.prototype.animate = function (this: Element, frames, options) {
        if ((this.getAttribute('aria-label') ?? '').includes('Viper') && Array.isArray(frames)) {
          const stops = frames.filter((f) => String(f.scale) === '1.08');
          if (stops.length > 0) w.charges.push(stops.length);
        }
        return animate.call(this, frames, options);
      };
      new MutationObserver((records) => {
        for (const r of records) {
          for (const n of r.addedNodes) {
            if (n instanceof HTMLElement && n.classList.contains('damage-float')) {
              w.floats.push(n.textContent);
            }
          }
        }
      }).observe(document.body, { childList: true });
    });

    const mine = (name: string) =>
      page.locator('.viewer-seat-area .bf-tile:not([data-part])', { hasText: name });
    const viper = page.locator('.other-seats .bf-tile', { hasText: 'Synthetic Viper' });
    await mine('Synthetic Bear').click();
    const dialog = page.getByRole('dialog', { name: 'Block Synthetic Viper' });
    await viper.click();
    await expect(dialog.getByLabel('How many Synthetic Bear')).toHaveValue('2');
    await dialog.getByRole('button', { name: 'Block with 2' }).click();
    await mine('Synthetic Guard').click();
    await viper.click();
    await page.getByRole('button', { name: 'Block (3)' }).click();
    // The trampler's controller divides its damage. The suggestion is lethal damage to each
    // blocker in the order they blocked, and the rest over to the player.
    const damageDialog = page.getByRole('dialog', { name: 'Assign combat damage' });
    await expect(damageDialog).toBeVisible({ timeout: 10000 });
    await expect(damageDialog.getByLabel('Damage to each Synthetic Bear')).toHaveValue('1');
    await expect(damageDialog.getByLabel('Damage to Synthetic Guard')).toHaveValue('1');
    await expect(damageDialog.getByLabel('Damage to Seat 2')).toHaveValue('2');
    await damageDialog.getByRole('button', { name: 'Assign damage' }).click();

    // Deathtouch makes 1 lethal: 1 to each Bear, 1 to the Guard, and 2 trample over.
    await expect(page.locator('.seat[data-seat="1"] .who .life')).toHaveText('18', {
      timeout: 20000,
    });
    const seen = await page.evaluate(() => {
      const w = window as unknown as { charges: number[]; floats: string[] };
      return { charges: w.charges, floats: w.floats };
    });
    // One charge through three stops: the Bears, the Guard, then the player. Each blocker
    // hits back as the Viper reaches it.
    expect(seen.charges).toEqual([3]);
    expect(seen.floats).toEqual(['-2', '-4', '-1', '-1', '-2']);
    // Play moves on, and the view may follow it to another seat, so the seats are named.
    await expect(page.locator('.seat[data-seat="1"] .bf-tile')).toHaveCount(0);
    await expect(page.locator('.seat[data-seat="0"] .bf-tile', { hasText: 'Viper' })).toHaveCount(
      1,
    );
  });

  test('A hurt creature slides out of its pile, and flies back in when the damage wears off', async ({
    page,
  }) => {
    test.setTimeout(90000);
    // The view of one connection arrives late, as from a busy server. The table must still wait
    // for it, or the new board shows with nothing moving.
    await page.routeWebSocket(/\/ws\?view=full$/, (socket) => {
      const server = socket.connectToServer();
      server.onMessage((message) => {
        setTimeout(() => {
          socket.send(message);
        }, 300);
      });
    });
    await startSandboxGame(page);
    await createTokens(page, {
      name: 'Synthetic Ogre',
      seat: '1',
      qty: '3',
      creature: true,
      power: '2',
      toughness: '4',
    });
    await povSelect(page).selectOption('0');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
    const land = page.locator('.hand-card.playable').first();
    await expect(async () => {
      if (!(await land.isVisible())) {
        await tryClick(page.getByRole('button', { name: 'Pass priority' }));
      }
      await expect(land).toBeVisible({ timeout: 1000 });
    }).toPass({ timeout: 20000 });
    await page.locator('.pass-mode').click();
    await openHand(page);
    await land.click();

    // Record each tile that slides and each copy that flies onto a pile.
    await page.evaluate(() => {
      const w = window as unknown as { moves: string[] };
      w.moves = [];
      // The original method is called with the right element below.
      // eslint-disable-next-line @typescript-eslint/unbound-method
      const animate = Element.prototype.animate;
      Element.prototype.animate = function (this: Element, frames, options) {
        const text = JSON.stringify(frames);
        if (this.classList.contains('tap-ghost') && text.includes('translate')) {
          w.moves.push(`merge ${this.textContent.includes('Ogre') ? 'Ogre' : 'other'}`);
        } else if (this.classList.contains('bf-tile') && text.includes('translate')) {
          w.moves.push(`split ${this.getAttribute('aria-label') ?? ''}`);
        }
        return animate.call(this, frames, options);
      };
    });
    const moves = () => page.evaluate(() => (window as unknown as { moves: string[] }).moves);

    // Bolt one Ogre of the pile: it takes 3 and leaves the pile for a tile of its own.
    await openHand(page);
    await page.locator('.hand-card.castable').first().click();
    await page.locator('.other-seats .bf-tile.target-legal', { hasText: 'Synthetic Ogre' }).click();
    await page.getByRole('button', { name: 'Auto pay' }).click();
    await page.mouse.move(5, 300);
    await expect(page.locator('.stack-list .stk')).toHaveCount(1);
    await page.getByRole('button', { name: 'Pass priority' }).click();
    await expect(page.locator('.other-seats .bf-tile', { hasText: 'Synthetic Ogre' })).toHaveCount(
      2,
      { timeout: 10000 },
    );
    // The hurt Ogre slides out of where the pile was, and the pile moves aside for it.
    await expect
      .poll(moves)
      .toEqual(expect.arrayContaining(['split 1 Synthetic Ogre', 'split 2 Synthetic Ogre']));

    // At cleanup the damage wears off, and the Ogre flies back onto its pile.
    await expect(async () => {
      await tryClick(page.getByRole('button', { name: 'Pass priority' }));
      await tryClick(page.getByRole('button', { name: 'No attackers' }));
      expect(await moves()).toContain('merge Ogre');
    }).toPass({ timeout: 30000 });
    await expect(page.locator('.seat .bf-tile', { hasText: 'Synthetic Ogre' })).toHaveCount(1);
    expect((await moves()).filter((m) => m.startsWith('merge'))).toEqual(['merge Ogre']);
  });

  test('The attacker divides the damage of a trampling pile among blockers from two piles', async ({
    page,
  }) => {
    test.setTimeout(90000);
    await startSandboxGame(page);
    const token = (
      name: string,
      seat: string,
      qty: string,
      power: string,
      toughness: string,
      keywords: string[] = [],
    ) => createTokens(page, { name, seat, qty, creature: true, power, toughness, keywords });
    await token('Synthetic Rhino', '0', '2', '5', '5', ['Trample']);
    await token('Synthetic Sapling', '1', '4', '0', '1');
    await token('Synthetic Wall', '1', '2', '0', '3');
    await attackAndShowBlocker(page, 'Synthetic Rhino', 2);

    // Two Saplings on each Rhino, and a Wall joins them on each.
    const mine = (name: string) =>
      page.locator('.viewer-seat-area .bf-tile:not([data-part])', { hasText: name });
    await mine('Synthetic Sapling').click();
    await page.locator('.other-seats .bf-tile.attacking').first().click();
    const block = page.getByRole('dialog', { name: 'Block Synthetic Rhino' });
    await block.getByLabel('Synthetic Sapling on each Synthetic Rhino').fill('2');
    await block.getByRole('button', { name: 'Block with 4' }).click();
    await mine('Synthetic Wall').click();
    await page.locator('.other-seats .bf-tile[data-part="blocked"]').click();
    const join = page.getByRole('dialog', { name: 'Block Synthetic Rhino' });
    await expect(join.getByLabel('Synthetic Wall on each Synthetic Rhino')).toHaveValue('1');
    await join.getByRole('button', { name: 'Block with 2' }).click();
    await page.getByRole('button', { name: 'Block (6)' }).click();

    // Seat 1 divides each Rhino's 5: one Sapling is spared, one dies, and the Wall takes 4.
    const dialog = page.getByRole('dialog', { name: 'Assign combat damage' });
    await expect(dialog).toBeVisible({ timeout: 10000 });
    await expect(dialog.getByRole('region', { name: 'Damage of Synthetic Rhino' })).toContainText(
      '2 Synthetic Rhino',
    );
    await expect(dialog.getByLabel('How many Synthetic Sapling')).toHaveValue('2');
    await expect(dialog.getByLabel('Damage to Synthetic Wall')).toHaveValue('3');
    await dialog.getByRole('button', { name: 'Split Synthetic Sapling further' }).click();
    await dialog.getByLabel('How many Synthetic Sapling, group 1').fill('1');
    await expect(dialog.getByRole('status')).toHaveText(
      'Synthetic Rhino has 1 damage left to assign.',
    );
    // With a Sapling left alive, nothing can trample over.
    await dialog.getByLabel('Damage to Seat 2').fill('1');
    await expect(dialog.getByRole('status')).toHaveText(
      'Each blocker needs lethal damage before the rest tramples over.',
    );
    await dialog.getByLabel('Damage to Seat 2').fill('0');
    await dialog.getByLabel('Damage to Synthetic Wall').fill('4');
    await expect(dialog.getByRole('status')).toHaveText('All damage is assigned.');
    await takeScreenshot(page, 'damage-dialog.png');
    // The window closes as the division goes out, before the damage plays on the board.
    await page.evaluate(() => {
      const w = window as unknown as { dialogAtSmash: boolean[] };
      w.dialogAtSmash = [];
      // The original method is called with the right element below.
      // eslint-disable-next-line @typescript-eslint/unbound-method
      const animate = Element.prototype.animate;
      Element.prototype.animate = function (this: Element, frames, options) {
        if (JSON.stringify(frames).includes('"scale":"1.08"')) {
          w.dialogAtSmash.push(document.querySelector('.damage-dialog') !== null);
        }
        return animate.call(this, frames, options);
      };
    });
    await page.keyboard.press('Space');
    await expect(dialog).toBeHidden();

    // Each Rhino killed one of its Saplings and its Wall.
    const onSeat = (seat: number, name: string) =>
      page.locator(`.seat[data-seat="${seat.toString()}"] .bf-tile`, { hasText: name });
    await expect
      .poll(() => creatureCount(onSeat(1, 'Synthetic Sapling')), { timeout: 15000 })
      .toBe(2);
    await expect(onSeat(1, 'Synthetic Wall')).toHaveCount(0);
    expect(await creatureCount(onSeat(0, 'Synthetic Rhino'))).toBe(2);
    await expect(page.locator('.seat[data-seat="1"] .who .life')).toHaveText('20');
    const atSmash = await page.evaluate(
      () => (window as unknown as { dialogAtSmash: boolean[] }).dialogAtSmash,
    );
    expect(atSmash.length).toBeGreaterThan(0);
    expect(atSmash.every((open) => !open)).toBe(true);
  });

  test('Picking and putting back attackers turns them, a single creature and part of a pile', async ({
    page,
  }) => {
    test.setTimeout(90000);
    await startSandboxGame(page);
    const token = (name: string, qty: string) =>
      createTokens(page, { name, seat: '0', qty, creature: true, power: '3', toughness: '3' });
    await token('Synthetic Ogre', '1');
    await token('Synthetic Giant', '3');
    await povSelect(page).selectOption('0');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
    const noAttackers = page.getByRole('button', { name: 'No attackers' });
    await expect(async () => {
      if (!(await noAttackers.isVisible())) {
        await tryClick(page.getByRole('button', { name: 'Pass priority' }));
      }
      await expect(noAttackers).toBeVisible({ timeout: 1000 });
    }).toPass({ timeout: 20000 });

    // The angles a tile's card shows over the next frames, and whether a copy flew back.
    const angles = (label: string) =>
      page.evaluate(async (want) => {
        const seen: number[] = [];
        for (let i = 0; i < 24; i++) {
          await new Promise((r) => requestAnimationFrame(r));
          const tile = [...document.querySelectorAll('.viewer-seat-area .bf-tile')].find((t) =>
            (t.getAttribute('aria-label') ?? '').startsWith(want),
          );
          const rotate = tile?.querySelector('.rot');
          const value = rotate ? getComputedStyle(rotate).rotate : 'none';
          seen.push(value === 'none' ? 0 : parseFloat(value));
        }
        return seen;
      }, label);
    const turnsBetween = (seen: number[]) => seen.some((a) => a > 5 && a < 85);

    const ogre = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Ogre' });
    await ogre.click();
    const picked = await angles('1 Synthetic Ogre');
    expect(turnsBetween(picked), picked.join()).toBe(true);
    expect(picked.at(-1)).toBe(90);
    await ogre.click();
    const back = await angles('1 Synthetic Ogre');
    expect(turnsBetween(back), back.join()).toBe(true);
    expect(back.at(-1)).toBe(0);

    // Two of the three Giants turn as they leave the pile.
    await page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Giant' }).click();
    const dialog = page.getByRole('dialog', { name: 'Attack with Synthetic Giant' });
    await dialog.getByLabel('How many Synthetic Giant').fill('2');
    await dialog.getByRole('button', { name: 'Attack with 2' }).click();
    const part = await angles('2 Synthetic Giant');
    expect(turnsBetween(part), part.join()).toBe(true);
    expect(part.at(-1)).toBe(90);

    // Put back, they fly onto the pile and turn upright with it.
    const ghostTurns = page.evaluate(
      () =>
        new Promise<number[]>((resolve) => {
          const seen: number[] = [];
          const tick = () => {
            const card = document.querySelector('.tap-ghost .rot');
            if (card) {
              const value = getComputedStyle(card).rotate;
              seen.push(value === 'none' ? 0 : parseFloat(value));
            }
            if (seen.length > 0 && !card) {
              resolve(seen);
              return;
            }
            requestAnimationFrame(tick);
          };
          requestAnimationFrame(tick);
        }),
    );
    await page.locator('.viewer-seat-area .bf-tile[data-part="attack"]').click();
    const returned = await ghostTurns;
    expect(turnsBetween(returned), returned.join()).toBe(true);
    await expect(
      page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Giant' }),
    ).toHaveAttribute('aria-label', '3 Synthetic Giant');
  });
});
