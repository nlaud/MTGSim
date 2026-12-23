import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  CARD,
  clickHandCard,
  keepEveryHand,
  passToOwnMain,
  resolveStack,
  seedDeck,
  sendDecision,
  startSandboxGame,
  switchPov,
  syncCards,
  takeSeat,
} from '../e2e/table_helpers';
import { fillStartForm } from '../e2e/start_form';
import { hoverShot, shot } from './evidence';

const FEATURE = 'exile-pile';
const DECK = 'Verify Exile Pile Deck';
const COMMANDER_DECKS = [
  [
    'Verify Exile Commander 1',
    '1 Synthetic Triarch Sovereign',
    '33 Synthetic Plains\n33 Synthetic Island\n33 Synthetic Forest',
  ],
  [
    'Verify Exile Commander 2',
    '1 Synthetic Partner Alpha\n1 Synthetic Partner Beta',
    '49 Synthetic Mountain\n49 Synthetic Island',
  ],
  [
    'Verify Exile Commander 3',
    '1 Synthetic Bonded Sol\n1 Synthetic Bonded Luna',
    '49 Synthetic Plains\n49 Synthetic Swamp',
  ],
  [
    'Verify Exile Commander 4',
    '1 Synthetic Lantern Warden\n1 Synthetic Hearth Upbringing',
    '49 Synthetic Forest\n49 Synthetic Plains',
  ],
] as const;

async function waitForStack(page: Page) {
  await expect
    .poll(() => page.evaluate(() => window.__currentView?.stack.length ?? 0))
    .toBeGreaterThan(0);
}

async function exileFirstHandCard(page: Page, seat: number) {
  const card = await page.evaluate((s) => {
    const view = window.__currentView;
    const p = view?.players[s];
    if (!p || !('hand' in p) || !Array.isArray(p.hand) || p.hand.length === 0) return null;
    const g = p.hand[0];
    return g ? { id: g.id, qty: g.qty } : null;
  }, seat);
  expect(card).not.toBeNull();
  if (!card) return;
  await sendDecision(
    page,
    {
      action: 'moveObjects',
      groupId: card.id,
      fromZone: { kind: 'hand', seat },
      toZone: { kind: 'exile' },
      qty: '1',
    },
    true,
  );
}

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    ['20 Synthetic Spyglass', '10 Synthetic Strongbox', '30 Synthetic Forest'].join('\n'),
  );
  for (const [name, commanders, deck] of COMMANDER_DECKS) {
    await request.post('/api/decks', {
      data: { name, format: 'commander', text: `Commander\n${commanders}\nDeck\n${deck}` },
    });
  }
});

test('2-seat exile pile: closed, hover, open list, and face-down visibility', async ({ page }) => {
  test.setTimeout(90_000);
  const { me } = await startSandboxGame(page, [DECK, DECK], {
    needs: [[CARD.spyglass, 2]],
  });
  await exileFirstHandCard(page, me);
  await takeSeat(page, me);
  await passToOwnMain(page, me);

  const zones = page.locator('.viewer-seat .zones');
  const exilePile = zones.locator('.exile-zone .pile');
  await expect(exilePile).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'two-seat-closed',
    'Exile pile next to the graveyard in a 2-seat game with a face-up card.',
  );
  await hoverShot(
    page,
    FEATURE,
    'two-seat-pile-hover',
    'Hover state on the exile pile showing the top card highlight and zoom.',
    exilePile,
  );

  await exilePile.click();
  const list = page.getByRole('dialog', { name: /exile list/i });
  await expect(list).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'two-seat-open', 'Opened exile list showing the exiled card.');
  const firstItem = list.locator('.gy-item').first();
  await hoverShot(
    page,
    FEATURE,
    'two-seat-item-hover',
    'Hover state on an entry in the opened exile list.',
    firstItem,
  );
  await list.getByRole('button', { name: 'Close exile list' }).click();
  await expect(list).toBeHidden();

  await clickHandCard(page, 'Synthetic Spyglass');
  await waitForStack(page);
  await resolveStack(page);
  const spyglassTile = page
    .locator('.viewer-seat-area .bf-tile')
    .filter({ hasText: 'Synthetic Spyglass' })
    .first();
  await spyglassTile.click();
  await waitForStack(page);
  await resolveStack(page);

  await page.mouse.move(5, 5);
  await exilePile.click();
  await expect(list).toBeVisible();
  await expect(list).toContainText('face down)');
  await shot(
    page,
    FEATURE,
    'two-seat-facedown-viewer',
    'The player allowed to look sees the face-down exiled card face up with a face down note.',
  );
  await list.getByRole('button', { name: 'Close exile list' }).click();

  const other = me === 0 ? 1 : 0;
  await switchPov(page, other.toString());
  const oppExilePile = page.locator('.opponent-seat .exile-zone .pile');
  await expect(oppExilePile.locator('.back')).toBeVisible();
  await oppExilePile.click();
  const oppList = page.getByRole('dialog', { name: /exile list/i });
  await expect(oppList).toContainText('Face-down card');
  await shot(
    page,
    FEATURE,
    'two-seat-facedown-opponent',
    'An opponent sees a face-down exiled card as a card back and Face-down card in the list.',
  );
});

test('3-seat exile pile layout and open list', async ({ page }) => {
  test.setTimeout(90_000);
  const { me } = await startSandboxGame(page, [DECK, DECK, DECK]);
  await exileFirstHandCard(page, 0);
  await exileFirstHandCard(page, 1);
  await exileFirstHandCard(page, 2);
  await takeSeat(page, me);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'three-seat',
    'Exile piles appear next to every graveyard in a 3-seat game.',
  );
  const oppPile = page.locator('.opponent-seat .exile-zone .pile').first();
  await oppPile.click();
  const list = page.getByRole('dialog', { name: /exile list/i });
  await expect(list).toBeVisible();
  await shot(
    page,
    FEATURE,
    'three-seat-open',
    'Opened exile list from an opponent seat bar in a 3-seat game.',
  );
});

test('4-seat exile pile layout at 1600x900 and 1024x768', async ({ page }) => {
  test.setTimeout(90_000);
  const { me } = await startSandboxGame(page, [DECK, DECK, DECK, DECK]);
  for (let s = 0; s < 4; s++) {
    await exileFirstHandCard(page, s);
  }
  await takeSeat(page, me);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'four-seat-1600',
    'Exile piles appear next to every graveyard in a 4-seat game at 1600x900.',
  );

  await page.setViewportSize({ width: 1024, height: 768 });
  await page.mouse.move(5, 5);
  const heights = await page.evaluate(() =>
    Array.from(document.querySelectorAll('.opponent-seat .seat-header')).map((el) =>
      Math.round(el.getBoundingClientRect().height),
    ),
  );
  await shot(
    page,
    FEATURE,
    'four-seat-1024',
    '4-seat game at 1024x768 with exile piles beside every graveyard.',
  );
  for (const h of heights) {
    expect(h).toBeLessThanOrEqual(52);
  }
});

test('commander 4-seat exile pile layout', async ({ page }) => {
  test.setTimeout(90_000);
  await page.goto('/');
  await fillStartForm(
    page,
    COMMANDER_DECKS.map(([name]) => name),
    { format: 'commander', seed: 11 },
  );
  await page.getByRole('button', { name: 'Start Game' }).click();
  await keepEveryHand(page);
  await switchPov(page, 'sandbox');
  await exileFirstHandCard(page, 0);
  await exileFirstHandCard(page, 1);
  await takeSeat(page, 0);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'commander-four-seat',
    'Exile piles appear next to every graveyard in a 4-seat Commander game.',
  );
});
