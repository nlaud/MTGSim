import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import { fillStartForm } from '../e2e/start_form';
import type { FullView } from '../src/generated/FullView';
import {
  clickHandCard,
  currentView,
  keepEveryHand,
  passOnce,
  passUntil,
  sendDecision,
  seedDeck,
  switchPov,
  syncCards,
  takeSeat,
  viewerSeat,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'seat-bar';
const DECK = 'Verify Seat Bar Deck';
const COMMANDERS = [
  [
    'Verify Seat Commander A',
    '1 Synthetic Triarch Sovereign',
    '33 Synthetic Plains\n33 Synthetic Island\n33 Synthetic Forest',
  ],
  [
    'Verify Seat Commander B',
    '1 Synthetic Partner Alpha\n1 Synthetic Partner Beta',
    '49 Synthetic Mountain\n49 Synthetic Island',
  ],
  [
    'Verify Seat Commander C',
    '1 Synthetic Bonded Sol\n1 Synthetic Bonded Luna',
    '49 Synthetic Plains\n49 Synthetic Swamp',
  ],
  [
    'Verify Seat Commander D',
    '1 Synthetic Lantern Warden\n1 Synthetic Hearth Upbringing',
    '49 Synthetic Forest\n49 Synthetic Plains',
  ],
] as const;
const SIZES = [
  { name: '1600', width: 1600, height: 900 },
  { name: '1024', width: 1024, height: 768 },
] as const;

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    `30 Synthetic Cache
10 Synthetic Plains`,
  );
  for (const [name, commanders, deck] of COMMANDERS) {
    await request.post('/api/decks', {
      data: { name, format: 'commander', text: `Commander\n${commanders}\nDeck\n${deck}` },
    });
  }
});

const view = async (page: Page) => (await currentView(page)) as FullView;

async function handSize(page: Page, seat: number): Promise<number> {
  const hand = (await view(page)).players[seat]?.hand ?? [];
  return hand.reduce((total, group) => total + Number(group.qty), 0);
}

async function setHand(page: Page, seat: number, size: number) {
  for (let guard = 0; guard < 40; guard++) {
    const have = await handSize(page, seat);
    if (have === size) return;
    const now = await view(page);
    const out = have > size;
    const group = out ? now.players[seat]?.hand[0] : now.exile.find((g) => g.state.owner === seat);
    if (!group) throw new Error(`seat ${seat.toString()} has no card to move`);
    await sendDecision(
      page,
      {
        action: 'moveObjects',
        fromZone: out ? { kind: 'hand', seat } : { kind: 'exile' },
        toZone: out ? { kind: 'exile' } : { kind: 'hand', seat },
        groupId: group.id,
        qty: '1',
      },
      true,
    );
    await expect.poll(() => handSize(page, seat)).toBe(out ? have - 1 : have + 1);
  }
  throw new Error(`seat ${seat.toString()} never reached a hand of ${size.toString()}`);
}

async function noWrapOrOverflow(page: Page): Promise<number[]> {
  return page.evaluate(() =>
    [...document.querySelectorAll<HTMLElement>('.seat-header')]
      .map((el) => {
        if (el.scrollWidth > el.clientWidth) throw new Error('a seat bar overflows');
        const main = el.querySelector<HTMLElement>('.seat-header-main');
        if (main && main.scrollWidth > main.clientWidth + 1) {
          const w = (sel: string) =>
            el.querySelector<HTMLElement>(sel)?.getBoundingClientRect().width;
          throw new Error(
            `the name and life of a seat bar overflow: main ${main.scrollWidth.toString()} of ${main.clientWidth.toString()}, header ${el.clientWidth.toString()}, identity ${String(w('.seat-identity'))}, stats ${String(w('.seat-stats'))}, backs ${String(w('.hand-count'))}, command ${String(w('.seat-command-zone'))}, right ${String(w('.seat-header-right'))}`,
          );
        }
        return el.closest('.other-seats') ? el.offsetHeight : 0;
      })
      .filter((height) => height > 0),
  );
}

interface HandSet {
  pov: 'first' | 'second';
  hands: number[];
}

const HAND_SETS: Record<2 | 3 | 4, HandSet[]> = {
  2: [
    { pov: 'second', hands: [] },
    { pov: 'first', hands: [0] },
    { pov: 'first', hands: [4] },
    { pov: 'first', hands: [7] },
  ],
  3: [
    { pov: 'second', hands: [7] },
    { pov: 'first', hands: [0, 4] },
  ],
  4: [
    { pov: 'second', hands: [4, 0] },
    { pov: 'first', hands: [0, 4, 7] },
  ],
};

for (const seats of [2, 3, 4] as const) {
  test(`${seats.toString()} seats: the bars with hands of 0, 4, 7 and 9 or more cards`, async ({
    page,
  }) => {
    test.setTimeout(240_000);
    await page.goto('/');
    await fillStartForm(page, Array<string>(seats).fill(DECK), { seed: 42 });
    await page.getByRole('button', { name: 'Start Game' }).click();
    await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
    await keepEveryHand(page);
    await switchPov(page, 'sandbox');
    const first = (await view(page)).activePlayer;
    await takeSeat(page, first);
    await passUntil(page, (v) => v.activePlayer === first && v.step === 'preCombatMain');
    await clickHandCard(page, 'Synthetic Cache');
    await passOnce(page);
    await switchPov(page, 'sandbox');
    await expect.poll(() => handSize(page, first)).toBeGreaterThanOrEqual(9);

    const heights = new Map<string, number[]>();
    for (const [number, set] of HAND_SETS[seats].entries()) {
      const watcher = set.pov === 'first' ? first : (first + 1) % seats;
      if (set.pov === 'first') await setHand(page, first, 7);
      const bar = Array.from({ length: seats - 1 }, (_, i) => (watcher + 1 + i) % seats);
      let next = 0;
      for (const seat of bar) {
        if (seat === first) continue;
        await setHand(page, seat, set.hands[next++] ?? 7);
      }
      await switchPov(page, watcher.toString());
      const sizes = await page
        .locator('.other-seats .hand-count')
        .evaluateAll((els) => els.map((el) => el.getAttribute('aria-label')));
      expect(sizes).toHaveLength(seats - 1);
      const label = number.toString();
      for (const size of SIZES) {
        await page.setViewportSize({ width: size.width, height: size.height });
        await page.mouse.move(5, 5);
        heights.set(`${size.name}-${label}`, await noWrapOrOverflow(page));
        await shot(
          page,
          FEATURE,
          `seats-${seats.toString()}-set-${label}-${size.name}`,
          `${seats.toString()} seats, the bars above the viewer hold: ${sizes.join('; ')}. At ${size.width.toString()} by ${size.height.toString()}.`,
        );
      }
      await page.setViewportSize({ width: 1600, height: 900 });
      await switchPov(page, 'sandbox');
    }
    for (const size of SIZES) {
      const all = [...heights.entries()].filter(([key]) => key.startsWith(size.name));
      const reference = all[0]?.[1][0];
      for (const [, list] of all) for (const h of list) expect(h).toBe(reference);
    }
  });
}

test('a 4 seat Commander game: the commander next to the name, the hand backs, and both hovers', async ({
  page,
}) => {
  test.setTimeout(150_000);
  await page.goto('/');
  await fillStartForm(
    page,
    COMMANDERS.map(([name]) => name),
    { seed: 2, format: 'commander' },
  );
  await page.getByRole('button', { name: 'Start Game' }).click();
  await expect(page.locator('.table-screen')).toBeVisible({ timeout: 15000 });
  await keepEveryHand(page);
  await switchPov(page, '0');
  await expect(viewerSeat(page).locator('.seat-command-zone')).toBeVisible();
  for (const size of SIZES) {
    await page.setViewportSize({ width: size.width, height: size.height });
    await page.mouse.move(5, 5);
    const heights = await noWrapOrOverflow(page);
    for (const height of heights) expect(height).toBe(49);
    await shot(
      page,
      FEATURE,
      `commander-4-seats-${size.name}`,
      `A 4 seat Commander game at ${size.width.toString()} by ${size.height.toString()}: every seat shows its commander first, then its name and life, then its hand.`,
    );
  }
  await page.setViewportSize({ width: 1600, height: 900 });
  const commander = page.locator('.other-seats .seat-command-zone .command-card').first();
  await hoverShot(
    page,
    FEATURE,
    'commander-hover',
    'The hover state of a commander in a seat bar: its zoom.',
    commander,
    page.locator('.table-screen'),
  );
  await expect(page.locator('img.zoom')).toBeVisible();
  const backs = page.locator('.other-seats .hand-count').first();
  await hoverShot(
    page,
    FEATURE,
    'hand-backs-hover',
    'The hover state of the hand backs: the tooltip names the count.',
    backs,
    page.locator('.other-seats .seat').first(),
  );
  await expect(backs).toHaveAttribute('title', /cards? in hand/);
});
