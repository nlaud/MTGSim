import type { APIRequestContext, Page } from '@playwright/test';
import { expect, test } from './fixtures';
import type { FullView } from '../src/generated/FullView';
import { openHand } from './hand';
import {
  currentView,
  enableFullControl,
  keepEveryHand,
  opponentSeats,
  seatHeader,
  seeDecidingSeat,
  sendDecision,
  switchPov,
  takeTargetScreenshot,
  viewerSeat,
} from './table_helpers';

const DECKS = {
  solo: {
    name: 'Commander Solo',
    text: [
      'Commander',
      '1 Synthetic Triarch Sovereign',
      'Deck',
      '33 Synthetic Plains',
      '33 Synthetic Island',
      '33 Synthetic Forest',
    ].join('\n'),
  },
  partner: {
    name: 'Commander Partner',
    text: [
      'Commander',
      '1 Synthetic Partner Alpha',
      '1 Synthetic Partner Beta',
      'Deck',
      '49 Synthetic Mountain',
      '49 Synthetic Island',
    ].join('\n'),
  },
  partnerWith: {
    name: 'Commander Partner With',
    text: [
      'Commander',
      '1 Synthetic Bonded Sol',
      '1 Synthetic Bonded Luna',
      'Deck',
      '49 Synthetic Plains',
      '49 Synthetic Swamp',
    ].join('\n'),
  },
  background: {
    name: 'Commander Background',
    text: [
      'Commander',
      '1 Synthetic Lantern Warden',
      '1 Synthetic Hearth Upbringing',
      'Deck',
      '49 Synthetic Forest',
      '49 Synthetic Plains',
    ].join('\n'),
  },
} as const;

const VIEWPORTS = [
  { name: '1280x800', width: 1280, height: 800 },
  { name: '1920x1080', width: 1920, height: 1080 },
] as const;

async function seedCommanderDeck(request: APIRequestContext, name: string, text: string) {
  await request.post('/api/decks', { data: { name, format: 'commander', text } });
}

async function assertFoldedHandNoOverlap(page: Page) {
  // Move mouse away to ensure no hover unfolding
  await page.mouse.move(0, 0);
  await page.waitForTimeout(250);

  const overlap = await page.evaluate(() => {
    const outside = document.querySelector('.outside-hand')?.getBoundingClientRect();
    if (!outside) return { hasOverlap: false, reason: 'no outside hand' };

    // Check overlap with seat header
    const header = document
      .querySelector('.viewer-seat-area .seat-header')
      ?.getBoundingClientRect();
    if (header) {
      const headerIntersects = !(
        outside.right <= header.left ||
        outside.left >= header.right ||
        outside.bottom <= header.top ||
        outside.top >= header.bottom
      );
      if (headerIntersects) {
        return {
          hasOverlap: true,
          reason: `outside hand [top:${outside.top.toString()}, bot:${outside.bottom.toString()}] overlaps viewer seat header [top:${header.top.toString()}, bot:${header.bottom.toString()}]`,
        };
      }
    }

    // Check overlap with any battlefield tile in viewer seat
    const tiles = document.querySelectorAll('.viewer-seat-area .bf-tile');
    for (const tile of tiles) {
      const tileRect = tile.getBoundingClientRect();
      const tileIntersects = !(
        outside.right <= tileRect.left ||
        outside.left >= tileRect.right ||
        outside.bottom <= tileRect.top ||
        outside.top >= tileRect.bottom
      );
      if (tileIntersects) {
        const text = tile.textContent.slice(0, 20);
        return {
          hasOverlap: true,
          reason: `outside hand [top:${outside.top.toString()}, bot:${outside.bottom.toString()}] overlaps battlefield tile (${text}) [top:${tileRect.top.toString()}, bot:${tileRect.bottom.toString()}]`,
        };
      }
    }

    return { hasOverlap: false };
  });

  expect(overlap.hasOverlap, overlap.reason).toBe(false);
}

async function assertTaxBadgeNoIntersection(page: Page) {
  const result = await page.evaluate(() => {
    const badges = document.querySelectorAll('.seat-command-zone .tax-badge');
    for (const badge of badges) {
      const badgeRect = badge.getBoundingClientRect();
      const seat = badge.closest('.seat-header, .who');
      const libZone = seat?.querySelector('.seat-header-right .zone');
      if (libZone) {
        const libRect = libZone.getBoundingClientRect();
        const intersects = !(
          badgeRect.right <= libRect.left ||
          badgeRect.left >= libRect.right ||
          badgeRect.bottom <= libRect.top ||
          badgeRect.top >= libRect.bottom
        );
        if (intersects) {
          return {
            hasIntersection: true,
            reason: `tax badge [${badgeRect.left.toString()}, ${badgeRect.right.toString()}] intersects library pile [${libRect.left.toString()}, ${libRect.right.toString()}]`,
          };
        }
      }
    }
    return { hasIntersection: false };
  });
  expect(result.hasIntersection, result.reason).toBe(false);
}

async function resolveSpell(page: Page, checkResolved: () => Promise<boolean>) {
  let passedForSpell = false;
  for (let i = 0; i < 40; i++) {
    const resolved = await checkResolved();
    if (resolved) return;
    const autoPay = page.getByRole('button', { name: 'Auto pay' });
    const autoPayCount = await autoPay.count();
    if (autoPayCount > 0 && (await autoPay.first().isVisible())) {
      await autoPay
        .first()
        .click({ timeout: 1000 })
        .catch(() => undefined);
      await page.waitForTimeout(150);
      continue;
    }
    const v = (await currentView(page)) as FullView | null;
    const stackLen = (v?.stack ?? []).length;
    if (stackLen > 0 && !passedForSpell) {
      const pass = page.getByRole('button', { name: 'Pass priority' });
      if ((await pass.count()) > 0 && (await pass.first().isVisible())) {
        await pass
          .first()
          .click({ timeout: 1000 })
          .catch(() => undefined);
        passedForSpell = true;
      }
    }
    await page.waitForTimeout(150);
  }
}

test.describe('4-seat Commander game full flow', () => {
  test.beforeAll(async ({ request }) => {
    await request.post('/api/cards/update');
    for (let i = 0; i < 100; i++) {
      await new Promise((r) => setTimeout(r, 500));
      const res = await request.get('/api/cards/status');
      const s = (await res.json()) as { state: string };
      if (s.state === 'ready') break;
    }
    for (const d of Object.values(DECKS)) {
      await seedCommanderDeck(request, d.name, d.text);
    }
  });

  for (const vp of VIEWPORTS) {
    test(`full Commander flow at ${vp.name}`, async ({ page }) => {
      test.setTimeout(120_000);
      await page.setViewportSize({ width: vp.width, height: vp.height });

      // 1. Start a 4-seat Commander game from the new game form
      await page.goto('/');
      await expect(page.getByRole('heading', { name: 'Start a New Game' })).toBeVisible();

      // Choose Commander format
      await page.locator('#game-format').selectOption('commander');
      // Format hints and 4 seats default
      await expect(page.locator('.form-hint')).toContainText('40 life');
      await expect(page.getByRole('button', { name: '4 seats' })).toHaveClass(/active/);

      // Select the 4 invented Commander decks
      await page.locator('#seat-deck-0').selectOption({ label: `${DECKS.solo.name} (100 cards)` });
      await page
        .locator('#seat-deck-1')
        .selectOption({ label: `${DECKS.partner.name} (100 cards)` });
      await page
        .locator('#seat-deck-2')
        .selectOption({ label: `${DECKS.partnerWith.name} (100 cards)` });
      await page
        .locator('#seat-deck-3')
        .selectOption({ label: `${DECKS.background.name} (100 cards)` });

      await page.getByLabel('Seed (optional)').fill('2');
      await page.getByRole('button', { name: 'Start Game' }).click();
      await expect(page.locator('.table-screen')).toBeVisible({ timeout: 15000 });

      // Verify all 4 seats show 40 starting life
      await expect(viewerSeat(page).locator('.life')).toHaveText('40');
      await expect(opponentSeats(page).nth(0).locator('.life')).toHaveText('40');
      await expect(opponentSeats(page).nth(1).locator('.life')).toHaveText('40');
      await expect(opponentSeats(page).nth(2).locator('.life')).toHaveText('40');

      // Verify command zones show commanders
      await expect(viewerSeat(page).locator('.seat-command-zone')).toBeVisible();
      await expect(
        viewerSeat(page).locator('.seat-command-zone .command-card[data-commander="0"]'),
      ).toHaveAttribute('aria-label', /Synthetic Triarch Sovereign/);
      await expect(opponentSeats(page).nth(0).locator('.seat-command-zone')).toBeVisible();
      await expect(opponentSeats(page).nth(1).locator('.seat-command-zone')).toBeVisible();
      await expect(opponentSeats(page).nth(2).locator('.seat-command-zone')).toBeVisible();

      // Assert full hand has 1 hand-wrapper and 1 outside-hand, and folded hand does not overlap
      await expect(page.locator('.hand-wrapper:not(.outside-hand)')).toHaveCount(1);
      await expect(page.locator('.outside-hand')).toHaveCount(1);
      await assertFoldedHandNoOverlap(page);

      await takeTargetScreenshot(page, `commander-01-start-${vp.name}.png`);

      // 2. Mulligans: keep every hand (switches POV per priority pass)
      await keepEveryHand(page);
      await seeDecidingSeat(page);
      await switchPov(page, '0');
      await enableFullControl(page, 0);
      await expect
        .poll(async () => ((await currentView(page)) as FullView | null)?.step)
        .toBe('preCombatMain');

      // 3. Move all lands from hand to battlefield for Seat 1 using sandbox
      await switchPov(page, 'sandbox');
      let view = (await currentView(page)) as FullView;
      const initialHand = view.players[0]?.hand ?? [];
      for (const group of initialHand) {
        await sendDecision(
          page,
          {
            action: 'moveObjects',
            fromZone: { kind: 'hand', seat: 0 },
            toZone: { kind: 'battlefield' },
            groupId: group.id,
            qty: group.qty,
          },
          true,
        );
      }
      await expect
        .poll(async () => ((await currentView(page)) as FullView | null)?.players[0]?.hand.length)
        .toBe(0);

      // Switch back to Seat 1
      await switchPov(page, '0');

      // When the main hand is empty, no empty hand frame shows next to the second hand
      await expect(page.locator('.hand-wrapper:not(.outside-hand)')).toHaveCount(0);
      await expect(page.locator('.empty-hand')).toHaveCount(0);

      // Verify the folded second hand does not overlap any battlefield tile or seat header
      await assertFoldedHandNoOverlap(page);

      await takeTargetScreenshot(page, `commander-02-cast-${vp.name}.png`);

      // 4. Cast the commander from the command zone
      const secondHand = page.getByRole('list', { name: 'Cards you can use from other zones' });
      const commanderCard = secondHand.getByRole('button', {
        name: /^Synthetic Triarch Sovereign.*, in Command \(click to cast spell\)$/,
      });
      await expect(commanderCard).toBeVisible({ timeout: 10000 });
      await expect(commanderCard).toContainText('Command');
      await openHand(page, 'second');
      await commanderCard.click();

      // Resolve the commander spell
      await resolveSpell(
        page,
        async () =>
          ((await currentView(page)) as FullView | null)?.battlefield.some(
            (g) => g.state.commander === 0,
          ) ?? false,
      );

      // Confirm commander is on battlefield
      const triarchTile = page
        .locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Triarch Sovereign' })
        .first();
      await expect(triarchTile).toBeVisible({ timeout: 10000 });

      // 5. Send commander to graveyard via sandbox -> trigger 903.9a command zone choice
      await switchPov(page, 'sandbox');
      view = (await currentView(page)) as FullView;
      const cmdBfGroup = view.battlefield.find((g) => g.state.commander === 0);
      if (!cmdBfGroup) throw new Error('Triarch Sovereign not found on battlefield');

      await sendDecision(
        page,
        {
          action: 'moveObjects',
          fromZone: { kind: 'battlefield' },
          toZone: { kind: 'graveyard', seat: 0 },
          groupId: cmdBfGroup.id,
          qty: '1',
        },
        true,
      );

      // Untap tapped battlefield lands so Seat 1 can afford recast after zone change
      view = (await currentView(page)) as FullView;
      const tappedLands = view.battlefield.filter(
        (g) => g.state.controller === 0 && g.state.commander === null && g.state.tapped,
      );

      for (const land of tappedLands) {
        await sendDecision(
          page,
          {
            action: 'moveObjects',
            fromZone: { kind: 'battlefield' },
            toZone: { kind: 'hand', seat: 0 },
            groupId: land.id,
            qty: land.qty,
          },
          true,
        );
      }
      await expect
        .poll(
          async () =>
            ((await currentView(page)) as FullView | null)?.battlefield.filter(
              (g) => g.state.controller === 0 && g.state.tapped,
            ).length,
        )
        .toBe(0);
      await expect
        .poll(async () => ((await currentView(page)) as FullView | null)?.players[0]?.hand.length)
        .toBeGreaterThan(0);

      view = (await currentView(page)) as FullView;
      for (const land of view.players[0]?.hand ?? []) {
        await sendDecision(
          page,
          {
            action: 'moveObjects',
            fromZone: { kind: 'hand', seat: 0 },
            toZone: { kind: 'battlefield' },
            groupId: land.id,
            qty: land.qty,
          },
          true,
        );
      }
      await expect
        .poll(async () => ((await currentView(page)) as FullView | null)?.players[0]?.hand.length)
        .toBe(0);

      // Switch back to Seat 1: CommandZoneDialog must appear!
      await switchPov(page, '0');
      const cmdDialog = page.locator('.command-zone-dialog');
      await expect(cmdDialog).toBeVisible({ timeout: 10000 });
      await expect(cmdDialog).toContainText('Synthetic Triarch Sovereign');
      await expect(cmdDialog).toContainText('is in your graveyard');
      await expect(cmdDialog.locator('.table-dialog-note')).toContainText(
        'Casting it from the command zone later costs more for each earlier cast.',
      );
      await expect(cmdDialog.locator('.modal-foot .table-dialog-buttons button')).toHaveCount(2);
      await expect(cmdDialog.locator('.command-zone-always')).toBeVisible();

      await takeTargetScreenshot(page, `commander-03-zone-dialog-${vp.name}.png`);

      // Click "Move to the command zone"
      await cmdDialog.getByRole('button', { name: 'Move to the command zone' }).click();
      await expect(cmdDialog).not.toBeVisible();

      // Commander is back in command zone with +2 tax
      await expect(viewerSeat(page).locator('.seat-command-zone .tax-badge')).toHaveText('+2');

      // Verify tax badge box does not intersect library pile box
      await assertTaxBadgeNoIntersection(page);

      // When main hand is empty, no empty hand frame shows
      await expect(page.locator('.hand-wrapper:not(.outside-hand)')).toHaveCount(0);
      await expect(page.locator('.empty-hand')).toHaveCount(0);

      // Verify folded second hand does not overlap battlefield tile or seat header
      await assertFoldedHandNoOverlap(page);

      await takeTargetScreenshot(page, `commander-04-recast-tax-${vp.name}.png`);

      // 6. Recast with {2} tax
      const taxedCommanderCard = secondHand.getByRole('button', {
        name: /^Synthetic Triarch Sovereign.*, in Command, costs 2 more with commander tax.*\(click to cast spell\)$/,
      });
      await expect(taxedCommanderCard).toBeVisible({ timeout: 10000 });
      await expect(taxedCommanderCard.locator('.tax-badge')).toHaveText('+2');

      // Click to recast
      await openHand(page, 'second');
      await taxedCommanderCard.click();

      // Resolve the recast commander spell
      await resolveSpell(
        page,
        async () =>
          ((await currentView(page)) as FullView | null)?.battlefield.some(
            (g) => g.state.commander === 0,
          ) ?? false,
      );

      await expect(triarchTile).toBeVisible({ timeout: 10000 });

      // 7. Make Seat 2 lose to 21 commander damage
      // Advance to Declare Attackers
      for (let i = 0; i < 40; i++) {
        const noAttackers = page.getByRole('button', { name: 'No attackers' });
        if (await noAttackers.isVisible()) break;
        const viewSeat = page.locator('.pass-switch');
        if ((await viewSeat.count()) > 0 && (await viewSeat.isVisible())) {
          await viewSeat.click({ timeout: 1500 }).catch(() => undefined);
          await page.waitForTimeout(100);
          continue;
        }
        const pass = page.getByRole('button', { name: 'Pass priority' });
        if ((await pass.count()) > 0 && (await pass.isVisible())) {
          await pass.click({ timeout: 1500 }).catch(() => undefined);
          await page.waitForTimeout(100);
          continue;
        }
        await page.waitForTimeout(150);
      }

      const noAttackersBtn = page.getByRole('button', { name: 'No attackers' });
      await expect(noAttackersBtn).toBeVisible({ timeout: 10000 });

      // Click Triarch Sovereign to aim attack
      await triarchTile.click();

      // Seat 2 (index 1) is opponent seat 0 in the top row
      const seat2Header = seatHeader(page, 1);
      await expect(seat2Header).toHaveClass(/target-legal.*attack-target/);
      await seat2Header.click();

      // Confirm attack: button text becomes "Attack (1)"
      const attackConfirm = page.getByRole('button', { name: 'Attack (1)' });
      await expect(attackConfirm).toBeVisible({ timeout: 10000 });
      await attackConfirm.click();

      // Seat 2 declares no blockers and passes
      for (let i = 0; i < 40; i++) {
        const v = (await currentView(page)) as FullView | null;
        if (v?.players[1]?.hasLeft) {
          break;
        }
        const noBlockers = page.getByRole('button', { name: 'No blockers' });
        if ((await noBlockers.count()) > 0 && (await noBlockers.isVisible())) {
          await noBlockers.click().catch(() => undefined);
          await page.waitForTimeout(100);
          continue;
        }
        const viewSeat = page.locator('.pass-switch');
        if ((await viewSeat.count()) > 0 && (await viewSeat.isVisible())) {
          await viewSeat.click({ timeout: 1500 }).catch(() => undefined);
          await page.waitForTimeout(100);
          continue;
        }
        const pass = page.getByRole('button', { name: 'Pass priority' });
        if ((await pass.count()) > 0 && (await pass.isVisible())) {
          await pass.click({ timeout: 1500 }).catch(() => undefined);
          await page.waitForTimeout(100);
          continue;
        }
        await page.waitForTimeout(150);
      }

      // Switch POV back to Seat 1 (POV '0')
      await switchPov(page, '0');

      // Assert Seat 2 has lost and left the game (rule 903.10a and rule 800.4a)
      const seat2 = opponentSeats(page).nth(0);
      await expect(seat2).toHaveClass(/left/);
      await expect(seat2.locator('.left-badge')).toHaveText('Left the game');

      // Assert Seat 2 commander damage chip shows lethal (21)
      const lethalChip = seat2.locator('.damage-chip.lethal');
      await expect(lethalChip).toBeVisible();
      await expect(lethalChip.locator('.damage-num')).toContainText('21');

      // Seat 2's board is empty
      await expect(seat2.locator('.bf-tile')).toHaveCount(0);

      await takeTargetScreenshot(page, `commander-05-lethal-damage-${vp.name}.png`);
    });
  }
});
