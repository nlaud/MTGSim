import fs from 'node:fs';
import path from 'node:path';
import { expect, test, type Locator, type Page } from '@playwright/test';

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
  await page.locator('#token-seat').selectOption(opts.seat);
  await page.locator('#token-qty').fill(opts.qty);
  await page.getByRole('button', { name: /create tokens/i }).click();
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

    fs.mkdirSync(SCREENSHOT_DIR, { recursive: true });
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
    await land.click();
    await expect(
      page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Mountain' }),
    ).toBeVisible();

    // 4. Seat 1 casts Synthetic Bolt by clicking it in hand
    const boltInHand = page.locator('.hand-card.castable').first();
    await expect(boltInHand).toBeVisible();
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
    await page.locator('.hand-card.playable').first().click();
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
    await expect(page.getByLabel(/Seat 1's graveyard, 1 cards/)).toBeVisible();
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
    await page
      .locator('.viewer-seat-area .bf-tile.legal-blocker', { hasText: 'Synthetic Trampler' })
      .click();
    await page.locator('.other-seats .bf-tile.attacking').first().click();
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
      const w = window as unknown as { smashes: number; lifeAtSmash: string[] };
      w.smashes = 0;
      w.lifeAtSmash = [];
      // The original method is called with the right element below.
      // eslint-disable-next-line @typescript-eslint/unbound-method
      const animate = Element.prototype.animate;
      Element.prototype.animate = function (this: Element, frames, options) {
        if (JSON.stringify(frames).includes('scale(1.08)')) {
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
    await page.getByRole('button', { name: 'Attack (3)' }).click();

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
        if (JSON.stringify(frames).includes('scale(1.08)')) {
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
});
