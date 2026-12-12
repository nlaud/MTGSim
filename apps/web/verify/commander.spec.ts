import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import type { FullView } from '../src/generated/FullView';
import { openHand } from '../e2e/hand';
import {
  currentView,
  enableFullControl,
  keepEveryHand,
  sendDecision,
  switchPov,
  syncCards,
  viewerSeat,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'commander';
const DECKS = [
  [
    'Verify Commander Solo',
    '1 Synthetic Triarch Sovereign',
    '33 Synthetic Plains\n33 Synthetic Island\n33 Synthetic Forest',
  ],
  [
    'Verify Commander Partner',
    '1 Synthetic Partner Alpha\n1 Synthetic Partner Beta',
    '49 Synthetic Mountain\n49 Synthetic Island',
  ],
  [
    'Verify Commander Bonded',
    '1 Synthetic Bonded Sol\n1 Synthetic Bonded Luna',
    '49 Synthetic Plains\n49 Synthetic Swamp',
  ],
  [
    'Verify Commander Background',
    '1 Synthetic Lantern Warden\n1 Synthetic Hearth Upbringing',
    '49 Synthetic Forest\n49 Synthetic Plains',
  ],
] as const;

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  for (const [name, commanders, deck] of DECKS) {
    await request.post('/api/decks', {
      data: { name, format: 'commander', text: `Commander\n${commanders}\nDeck\n${deck}` },
    });
  }
});

const view = async (page: Page) => (await currentView(page)) as FullView;

/** Puts every card in the hand of seat 1 onto the battlefield with the Sandbox tools. */
async function playWholeHand(page: Page) {
  for (const group of (await view(page)).players[0]?.hand ?? []) {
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
}

/** Pays and passes until the commander of seat 1 is on the battlefield. */
async function resolveCommander(page: Page) {
  await expect(async () => {
    const autoPay = page.getByRole('button', { name: 'Auto pay' });
    if (await autoPay.isVisible()) await autoPay.click({ timeout: 1000 });
    const pass = page.getByRole('button', { name: 'Pass priority' });
    if ((await view(page)).stack.length > 0 && (await pass.isEnabled()))
      await pass.click({ timeout: 1000 });
    expect((await view(page)).battlefield.some((g) => g.state.commander === 0)).toBe(true);
  }).toPass({ timeout: 20000 });
}

test('a Commander game: the form, the command zones, casting the commander, and its tax', async ({
  page,
}) => {
  test.setTimeout(150_000);
  await page.goto('/');
  await page.locator('#game-format').selectOption('commander');
  for (const [i, [name]] of DECKS.entries()) {
    await page.locator(`#seat-deck-${i.toString()}`).selectOption({ label: `${name} (100 cards)` });
  }
  const seed = page.getByLabel('Seed (optional)');
  await seed.fill('2');
  await seed.blur();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'new-game-commander',
    'The New Game form in Commander: 4 seats and 40 life by default.',
  );
  await page.getByRole('button', { name: 'Start Game' }).click();
  await expect(page.locator('.table-screen')).toBeVisible({ timeout: 15000 });
  await expect(viewerSeat(page).locator('.seat-command-zone')).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'command-zones',
    'Each seat shows its commanders in its command zone, by its life of 40.',
  );
  await hoverShot(
    page,
    FEATURE,
    'command-card-hover',
    'The hover state of a commander in the command zone: its zoom.',
    viewerSeat(page).locator('.seat-command-zone .command-card').first(),
    page.locator('.table-screen'),
  );

  await keepEveryHand(page);
  await switchPov(page, '0');
  await enableFullControl(page, 0);
  await expect.poll(async () => (await view(page)).step).toBe('preCombatMain');
  await switchPov(page, 'sandbox');
  await playWholeHand(page);
  await expect.poll(async () => (await view(page)).players[0]?.hand.length).toBe(0);
  await switchPov(page, '0');

  // The commander is cast from the second hand.
  const secondHand = page.getByRole('list', { name: 'Cards you can use from other zones' });
  const commander = secondHand.getByRole('button', {
    name: /^Synthetic Triarch Sovereign.*, in Command/,
  });
  await expect(commander).toBeVisible({ timeout: 10000 });
  await openHand(page, 'second');
  await shot(
    page,
    FEATURE,
    'cast-from-command-zone',
    'The commander in the second hand, ready to cast from the command zone.',
    page.locator('.outside-hand'),
  );
  await commander.click();
  await resolveCommander(page);
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'commander-on-battlefield', 'The commander on the battlefield.');

  // It dies: its owner may move it back to the command zone.
  await switchPov(page, 'sandbox');
  const onField = (await view(page)).battlefield.find((g) => g.state.commander === 0);
  if (!onField) throw new Error('the commander is not on the battlefield');
  await sendDecision(
    page,
    {
      action: 'moveObjects',
      fromZone: { kind: 'battlefield' },
      toZone: { kind: 'graveyard', seat: 0 },
      groupId: onField.id,
      qty: '1',
    },
    true,
  );
  await switchPov(page, '0');
  const dialog = page.locator('.command-zone-dialog');
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'command-zone-choice',
    'A commander put into a graveyard asks whether it goes back to the command zone.',
    dialog,
  );
  const move = dialog.getByRole('button', { name: 'Move to the command zone' });
  await hoverShot(
    page,
    FEATURE,
    'command-zone-choice-hover',
    'The hover state of Move to the command zone.',
    move,
    dialog,
  );
  await move.click();
  await expect(viewerSeat(page).locator('.seat-command-zone .tax-badge')).toHaveText('+2');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'commander-tax',
    'Back in the command zone, the commander shows its tax.',
    viewerSeat(page),
  );
});
