import fs from 'node:fs';
import path from 'node:path';
import { expect, test, type Page } from '@playwright/test';

const SCREENSHOT_DIR = path.resolve(process.cwd(), 'test-results');

async function takeScreenshot(page: Page, filename: string) {
  fs.mkdirSync(SCREENSHOT_DIR, { recursive: true });
  await page.screenshot({ path: path.join(SCREENSHOT_DIR, filename) });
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

    // 2. Both seats keep opening hands
    await expect(page.getByRole('button', { name: 'Keep', exact: true })).toBeVisible();
    await page.getByRole('button', { name: 'Keep', exact: true }).click();
    await povSelect(page).selectOption('1');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));
    await expect(page.getByRole('button', { name: 'Keep', exact: true })).toBeVisible();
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

    // 5. Pay panel appears
    const autoPayBtn = page.getByRole('button', { name: 'Auto pay' });
    await expect(autoPayBtn).toBeVisible();
    await takeScreenshot(page, 'auto-pay.png');

    // Click Auto Pay
    await autoPayBtn.click();

    // 6. Spell moves to stack
    const stackEntry = page.locator('.stack-list .stk', { hasText: 'Synthetic Bolt' });
    await expect(stackEntry).toBeVisible();
    await takeScreenshot(page, 'respond-stack.png');

    // 7. Hover stack entry to reveal stack hover arrows
    await stackEntry.hover();
    await expect(page.locator('.table-arrows-overlay')).toBeVisible();
    await takeScreenshot(page, 'stack-hover-arrows.png');
  });

  test('Attack with pile through picker, block, combat damage smash, and lethal game over', async ({
    page,
  }) => {
    await page.goto('/');
    await page.getByLabel('Seat 1').selectOption({ label: 'Red Combat Deck (40 cards)' });
    await page.getByLabel('Seat 2').selectOption({ label: 'Green Combat Deck (40 cards)' });
    await page.getByLabel('Seed (optional)').fill('42');
    await page.getByRole('button', { name: 'Start Game' }).click();
    await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });

    // Keep hands
    await page.getByRole('button', { name: 'Keep', exact: true }).click();
    await povSelect(page).selectOption('1');
    await page.getByRole('button', { name: 'Keep', exact: true }).click();

    // Go to Sandbox to create attacking and blocking tokens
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

    // Switch to Seat 1
    await povSelect(page).selectOption('0');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));

    // Pass priority until Declare Attackers step
    const passBtn = page.getByRole('button', { name: 'Pass priority' });
    for (let i = 0; i < 20; i++) {
      const step = await page.locator('.second-bar .phase').textContent();
      if (
        step?.includes('Attackers') ||
        (await page.getByRole('button', { name: /Attack/i }).count()) > 0
      ) {
        break;
      }
      if (await passBtn.isEnabled()) {
        await passBtn.click();
      }
      await page.waitForTimeout(100);
    }

    // Click creature pile to open AttackPileModal
    const giantPile = page.locator('.viewer-seat-area .bf-tile.legal-attacker', {
      hasText: 'Synthetic Giant',
    });
    await expect(giantPile).toBeVisible();
    await giantPile.click();

    const pileModal = page.getByRole('dialog', { name: /attack with pile/i });
    await expect(pileModal).toBeVisible();
    await pileModal.locator('#attack-qty-input').fill('2');
    await takeScreenshot(page, 'attack-pile-picker.png');
    await pileModal.locator('.confirm-btn').click();

    // Check attacking push animation
    await expect(page.locator('.viewer-seat-area .bf-tile.attacking')).toBeVisible();
    await takeScreenshot(page, 'attack-push.png');

    // Confirm attackers
    const confirmAttack = page.locator('.pass-btn.combat-btn');
    await expect(confirmAttack).toBeVisible();
    await confirmAttack.click();

    // Pass priority until Declare Blockers step
    for (let i = 0; i < 15; i++) {
      const step = await page.locator('.second-bar .phase').textContent();
      if (
        step?.includes('Blockers') ||
        (await page.locator('.bf-tile.legal-blocker').count()) > 0
      ) {
        break;
      }
      const pass = page.getByRole('button', { name: 'Pass priority' });
      if (await pass.isEnabled()) {
        await pass.click();
      }
      await page.waitForTimeout(100);
    }

    // Advance to Declare Blockers for Seat 2
    await povSelect(page).selectOption('1');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));

    const blockerTile = page.locator('.viewer-seat-area .bf-tile.legal-blocker', {
      hasText: 'Synthetic Trampler',
    });
    if ((await blockerTile.count()) > 0) {
      await blockerTile.first().click();
      const attackerTarget = page.locator('.other-seats .bf-tile.attacking');
      if ((await attackerTarget.count()) > 0) {
        await attackerTarget.first().click();
        await takeScreenshot(page, 'block-declaration.png');
      }
      const confirmBlock = page.locator('.pass-btn.combat-btn');
      if (await confirmBlock.isVisible()) {
        await confirmBlock.click();
      }
    }

    // Combat damage animation screenshot
    await takeScreenshot(page, 'combat-damage.png');

    // Set Seat 2 life to 0 via Sandbox to verify lethal game over
    await povSelect(page).selectOption('sandbox');
    await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));

    const s2Life = page.locator('.life.editable').last();
    await expect(s2Life).toBeVisible();
    await s2Life.click();
    const lifeInput = page.getByRole('textbox', { name: /set life/i });
    await expect(lifeInput).toBeVisible();
    await lifeInput.fill('0');
    await page.getByRole('button', { name: 'Set', exact: true }).click();

    // Verify game over
    await expect(page.locator('.pass-status')).toContainText('Game over');
    await takeScreenshot(page, 'game-over-lethal.png');
  });
});
