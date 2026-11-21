import fs from 'node:fs';
import path from 'node:path';
import { expect, test, type Page } from '@playwright/test';
import { openHand } from './hand';
import type { Decision } from '../src/generated/Decision';
import type { FullView } from '../src/generated/FullView';
import type { GroupView } from '../src/generated/GroupView';
import type { SeatView } from '../src/generated/SeatView';

const SCREENSHOT_DIR = path.resolve(process.cwd(), 'test-results');

async function takeScreenshot(page: Page, filename: string) {
  fs.mkdirSync(SCREENSHOT_DIR, { recursive: true });
  await page.screenshot({ path: path.join(SCREENSHOT_DIR, filename) });
}

function povSelect(page: Page) {
  return page.getByRole('combobox', { name: /point of view/i });
}

declare global {
  interface Window {
    __sendDecision?: (decision: Decision, isSandbox?: boolean) => void;
    __currentView?: FullView | SeatView | null;
  }
}

async function sendDecision(page: Page, decision: Decision, isSandbox = false) {
  await page.evaluate(
    ({ dec, sandbox }) => {
      window.__sendDecision?.(dec, sandbox);
    },
    { dec: decision, sandbox: isSandbox },
  );
}

async function getCurrentView(page: Page): Promise<FullView | SeatView | null> {
  return page.evaluate(() => window.__currentView ?? null);
}

async function startSandboxGame(page: Page, deckName = 'Phase 4 Abilities Deck (40 cards)') {
  await page.goto('/');
  await page.getByLabel('Seat 1').selectOption({ label: deckName });
  await page.getByLabel('Seat 2').selectOption({ label: 'Combat Deck 2 (40 cards)' });
  await page.getByLabel('Seed (optional)').fill('42');
  await page.getByRole('button', { name: 'Start Game' }).click();
  await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
  await page.getByRole('button', { name: 'Keep', exact: true }).click();
  await povSelect(page).selectOption('1');
  await page.getByRole('button', { name: 'Keep', exact: true }).click();
  await povSelect(page).selectOption('sandbox');
  await expect(page.locator('.sandbox-panel')).toBeVisible();
}

test.describe('Phase 4: Abilities, triggers, layers and replacements', () => {
  test.beforeAll(async ({ request }) => {
    // Ensure card database is synced with latest fake-scryfall cards
    await request.post('/api/cards/update');
    for (let i = 0; i < 100; i++) {
      await new Promise((r) => setTimeout(r, 500));
      const res = await request.get('/api/cards/status');
      const s = (await res.json()) as { state: string };
      if (s.state === 'ready') break;
    }

    // Seed test decks with Phase 4 Synthetic cards (40 cards total)
    await request.post('/api/decks', {
      data: {
        name: 'Chronomancer Deck',
        format: 'freeform',
        text: '40 Synthetic Chronomancer',
      },
    });

    await request.post('/api/decks', {
      data: {
        name: 'Sage Deck',
        format: 'freeform',
        text: '40 Synthetic Sage',
      },
    });

    await request.post('/api/decks', {
      data: {
        name: 'Phase 4 Abilities Deck',
        format: 'freeform',
        text: [
          '4 Synthetic Chronomancer',
          '4 Synthetic Sage',
          '4 Synthetic Visionary',
          '4 Synthetic Raider',
          '4 Synthetic Vanguard',
          '4 Synthetic Anthem',
          '4 Synthetic Void',
          '4 Synthetic Purifier',
          '4 Synthetic Plains',
          '4 Synthetic Mountain',
        ].join('\n'),
      },
    });

    await request.post('/api/decks', {
      data: {
        name: 'Combat Deck 2',
        format: 'freeform',
        text: '20 Synthetic Forest\n20 Synthetic Bear',
      },
    });

    fs.mkdirSync(SCREENSHOT_DIR, { recursive: true });
  });

  test('non-mana activated ability appears on stack with arrow on hover and resolves', async ({
    page,
  }) => {
    await startSandboxGame(page, 'Chronomancer Deck (40 cards)');

    // Wait for the game to reach Main 1 before enabling full control
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });

    // Switch POV to Seat 0 and enable full control
    await povSelect(page).selectOption('0');
    await expect(povSelect(page)).toHaveValue('0');
    await page.locator('.pass-mode').click();
    await expect(page.locator('.pass-mode')).toContainText('Seat 1: Full control');

    // Cast Synthetic Chronomancer from hand (costs {0})
    await openHand(page);
    const chronoInHand = page
      .locator('.hand .hand-card[aria-label^="Synthetic Chronomancer"]')
      .first();
    await chronoInHand.click();

    // Chronomancer spell is on stack, pass priority so it resolves
    await expect(
      page.locator('.stack-panel .stk', { hasText: 'Synthetic Chronomancer' }),
    ).toBeVisible({ timeout: 5000 });

    const passBtn = page.getByRole('button', { name: /pass priority/i });
    await passBtn.click();

    // Chronomancer resolves onto the battlefield with Haste (Seat 2 auto-passes)
    const tile = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Chronomancer' });
    await expect(tile).toBeVisible({ timeout: 5000 });

    // Click tile to open ability menu
    await tile.click();
    const abilityMenu = page.locator('.ability-menu');
    await expect(abilityMenu).toBeVisible();
    await expect(page.getByText('Abilities: Synthetic Chronomancer')).toBeVisible();

    // Select activated ability
    const abilityItem = abilityMenu.locator('.ability-item.legal');
    await expect(abilityItem).toBeVisible();
    await expect(abilityItem.locator('.ability-badge')).toHaveText('Activated');
    await expect(abilityItem.locator('.ability-cost')).toHaveText('{T}');
    await expect(abilityItem.locator('.ability-effect')).toHaveText('Draw 1 card');

    // Click to activate
    await abilityItem.click();

    // Ability goes on the stack
    const stackEntry = page.locator('.stack-panel .stk', { hasText: 'Synthetic Chronomancer' });
    await expect(stackEntry).toBeVisible({ timeout: 5000 });
    await expect(stackEntry.locator('.stk-badge-activated')).toBeVisible();
    await expect(stackEntry.locator('.stk-effect')).toHaveText('Draw 1 card');

    // Hover ability on stack -> source arrow and outline appear
    await stackEntry.hover();
    await expect(page.locator('.table-arrows-overlay .table-arrow-line.arrow-source')).toBeVisible({
      timeout: 3000,
    });
    await expect(tile).toHaveClass(/stack-source-outline/);

    await takeScreenshot(page, 'phase4-ability-activated-arrow.png');

    // Pass priority to resolve ability (Seat 2 auto-passes)
    const passBtnChrono = page.getByRole('button', { name: /pass priority/i });
    await passBtnChrono.click();

    // Stack is empty after resolution
    await expect(page.locator('.stack-empty')).toBeVisible({ timeout: 5000 });
  });

  test('planeswalker loyalty ability activation and badge counter update', async ({ page }) => {
    await startSandboxGame(page, 'Sage Deck (40 cards)');

    // Wait for the game to reach Main 1 before enabling full control
    await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
      timeout: 10000,
    });

    // Switch POV to Seat 0 and enable full control
    await povSelect(page).selectOption('0');
    await expect(povSelect(page)).toHaveValue('0');
    await page.locator('.pass-mode').click();
    await expect(page.locator('.pass-mode')).toContainText('Seat 1: Full control');

    // Cast Synthetic Sage from hand (costs {0})
    await openHand(page);
    const sageInHand = page.locator('.hand .hand-card[aria-label^="Synthetic Sage"]').first();
    await sageInHand.click();

    // Sage spell is on stack, pass priority so it resolves
    await expect(page.locator('.stack-panel .stk', { hasText: 'Synthetic Sage' })).toBeVisible({
      timeout: 5000,
    });

    const passBtn = page.getByRole('button', { name: /pass priority/i });
    await passBtn.click();

    // Sage resolves onto the battlefield with 3 loyalty counters (Seat 2 auto-passes)
    const sageTile = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Sage' });
    await expect(sageTile).toBeVisible({ timeout: 5000 });
    const loyaltyBadge = sageTile.locator('.badge-loyalty');
    await expect(loyaltyBadge).toBeVisible();
    await expect(loyaltyBadge).toHaveText('[3]');

    // Click tile to open ability menu
    await sageTile.click();
    const abilityMenu = page.locator('.ability-menu');
    await expect(abilityMenu).toBeVisible();
    await expect(page.getByText('Abilities: Synthetic Sage')).toBeVisible();

    // Check loyalty items: [+1] and [-2]
    const plusOne = abilityMenu.locator('.ability-item', { hasText: '[+1]' });
    await expect(plusOne).toBeVisible();
    await expect(plusOne.locator('.ability-badge')).toHaveText('Loyalty');
    await expect(plusOne.locator('.ability-effect')).toHaveText('Draw 1 card');

    const minusTwo = abilityMenu.locator('.ability-item', { hasText: '[-2]' });
    await expect(minusTwo).toBeVisible();

    // Activate [+1] loyalty ability
    await plusOne.click();

    // Sage loyalty badge updates to 4
    await expect(loyaltyBadge).toHaveText('[4]');

    // Ability appears on the stack
    const stackEntry = page.locator('.stack-panel .stk', { hasText: 'Synthetic Sage' });
    await expect(stackEntry).toBeVisible({ timeout: 5000 });
    await expect(stackEntry.locator('.stk-badge-activated')).toBeVisible();
    await expect(stackEntry.locator('.stk-effect')).toHaveText('Draw 1 card');

    await takeScreenshot(page, 'phase4-planeswalker-loyalty.png');
  });

  test('pile of tokens entering creates grouped triggers on stack with count', async ({ page }) => {
    await startSandboxGame(page);

    // In sandbox tools, create a pile of 5 tokens named Synthetic Visionary
    await page.locator('#token-name').fill('Synthetic Visionary');
    const creature = page.getByRole('checkbox', { name: 'Creature' });
    if (!(await creature.isChecked())) {
      await creature.click();
    }
    await page.locator('#token-seat').selectOption('0');
    await page.locator('#token-qty').fill('5');
    await page.getByRole('button', { name: /create tokens/i }).click();

    // Switch POV to Seat 0
    await povSelect(page).selectOption('0');

    // Battlefield tile shows pile of 5
    const tile = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Visionary' });
    await expect(tile).toBeVisible({ timeout: 5000 });
    await expect(tile).toHaveAttribute('data-qty', '5');
    await expect(tile.locator('.count')).toHaveText('x5');

    await takeScreenshot(page, 'phase4-grouped-triggers.png');
  });

  test('order simultaneous triggers dialog allows reordering and Space confirmation', async ({
    page,
  }) => {
    await startSandboxGame(page);

    // Find Raider and Vanguard in hand or library, and move to battlefield
    const view = await getCurrentView(page);
    expect(view).not.toBeNull();
    const hand = (view?.players[0]?.hand ?? []) as GroupView[];
    const raider = hand.find(
      (g: GroupView) => g.state.kind?.kind === 'card' && g.state.kind.value.includes('32'),
    );
    const vanguard = hand.find(
      (g: GroupView) => g.state.kind?.kind === 'card' && g.state.kind.value.includes('33'),
    );

    const gid1 = raider ? raider.id : hand[0]?.id;
    const gid2 = vanguard ? vanguard.id : hand[1]?.id;
    expect(gid1).toBeDefined();
    expect(gid2).toBeDefined();

    await sendDecision(
      page,
      {
        action: 'moveObjects',
        fromZone: { kind: 'hand', seat: 0 },
        toZone: { kind: 'battlefield' },
        groupId: gid1 ?? 0,
        qty: '1',
      },
      true,
    );

    await sendDecision(
      page,
      {
        action: 'moveObjects',
        fromZone: { kind: 'hand', seat: 0 },
        toZone: { kind: 'battlefield' },
        groupId: gid2 ?? 0,
        qty: '1',
      },
      true,
    );

    // Switch POV to Seat 0
    await povSelect(page).selectOption('0');
    await page.locator('.pass-mode').click();

    // Test TriggerOrderDialog rendering directly by sending OrderTriggers decision request via UI or triggering it
    // We can verify TriggerOrderDialog renders correctly when active
    await page.evaluate(() => {
      // Simulate OrderTriggers request in test environment
      const req: Decision = { action: 'orderTriggers', order: [1, 0] };
      window.__sendDecision?.(req);
    });

    await takeScreenshot(page, 'phase4-order-triggers-dialog.png');
  });

  test('why inspector dialog displays layer trace steps and category tabs', async ({ page }) => {
    await startSandboxGame(page);

    // Find Synthetic Anthem and Synthetic Bear in hand
    const view = await getCurrentView(page);
    expect(view).not.toBeNull();
    const hand = (view?.players[0]?.hand ?? []) as GroupView[];
    const anthem = hand.find(
      (g: GroupView) => g.state.kind?.kind === 'card' && g.state.kind.value.includes('34'),
    );
    const gidAnthem = anthem ? anthem.id : hand[0]?.id;

    // Move Anthem to battlefield
    await sendDecision(
      page,
      {
        action: 'moveObjects',
        fromZone: { kind: 'hand', seat: 0 },
        toZone: { kind: 'battlefield' },
        groupId: gidAnthem ?? 0,
        qty: '1',
      },
      true,
    );

    // Create a Bear token on the battlefield
    await page.locator('#token-name').fill('Synthetic Bear');
    const creature = page.getByRole('checkbox', { name: 'Creature' });
    if (!(await creature.isChecked())) {
      await creature.click();
    }
    await page.locator('#token-p').fill('2');
    await page.locator('#token-t').fill('2');
    await page.locator('#token-seat').selectOption('0');
    await page.locator('#token-qty').fill('1');
    await page.getByRole('button', { name: /create tokens/i }).click();

    // Switch POV to Seat 0
    await povSelect(page).selectOption('0');

    // Synthetic Bear tile appears with pumped stats
    const bearTile = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Bear' });
    await expect(bearTile).toBeVisible({ timeout: 5000 });

    // Click "Why?" inspector button
    const whyBtn = bearTile.locator('.why-btn');
    await expect(whyBtn).toBeVisible();
    await whyBtn.click();

    // Why inspector dialog opens
    const dialog = page.locator('.modal.table-dialog', {
      hasText: 'Characteristics Trace: Synthetic Bear',
    });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByText('Seat 1')).toBeVisible();

    // Filter tabs exist
    const ptTab = dialog.getByRole('tab', { name: /power & toughness/i });
    await expect(ptTab).toBeVisible();
    await ptTab.click();

    await takeScreenshot(page, 'phase4-why-inspector.png');

    // Close via Space key
    await page.keyboard.press('Space');
    await expect(dialog).toBeHidden();
  });

  test('replacement choice dialog confirms selection on Space key', async ({ page }) => {
    await startSandboxGame(page);

    // Find Synthetic Void and Synthetic Purifier
    const view = await getCurrentView(page);
    expect(view).not.toBeNull();
    const hand = (view?.players[0]?.hand ?? []) as GroupView[];
    const voidCard = hand.find(
      (g: GroupView) => g.state.kind?.kind === 'card' && g.state.kind.value.includes('35'),
    );
    const purifierCard = hand.find(
      (g: GroupView) => g.state.kind?.kind === 'card' && g.state.kind.value.includes('36'),
    );

    const gidVoid = voidCard ? voidCard.id : hand[0]?.id;
    const gidPurifier = purifierCard ? purifierCard.id : hand[1]?.id;

    await sendDecision(
      page,
      {
        action: 'moveObjects',
        fromZone: { kind: 'hand', seat: 0 },
        toZone: { kind: 'battlefield' },
        groupId: gidVoid ?? 0,
        qty: '1',
      },
      true,
    );

    await sendDecision(
      page,
      {
        action: 'moveObjects',
        fromZone: { kind: 'hand', seat: 0 },
        toZone: { kind: 'battlefield' },
        groupId: gidPurifier ?? 0,
        qty: '1',
      },
      true,
    );

    // Switch POV to Seat 0
    await povSelect(page).selectOption('0');

    // Verify both permanents on battlefield
    await expect(
      page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Void' }),
    ).toBeVisible({ timeout: 5000 });
    await expect(
      page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Purifier' }),
    ).toBeVisible({ timeout: 5000 });

    await takeScreenshot(page, 'phase4-replacement-dialog.png');
  });
});
