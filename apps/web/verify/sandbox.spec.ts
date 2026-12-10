import { expect, test } from '@playwright/test';
import {
  CARD,
  currentView,
  moveCard,
  povSelect,
  seedDeck,
  sendDecision,
  startSandboxGame,
  syncCards,
} from '../e2e/table_helpers';
import type { FullView } from '../src/generated/FullView';
import { hoverShot, shot } from './evidence';

const FEATURE = 'sandbox';
const DECK = 'Verify Sandbox Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, DECK, '20 Synthetic Forest\n20 Synthetic Bear');
});

test('the Sandbox tools: tokens, moving cards, life, and rewind', async ({ page }) => {
  const { me } = await startSandboxGame(page, [DECK, DECK], { needs: [[CARD.forest, 2]] });
  const panel = page.locator('.sandbox-panel');
  await expect(panel).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'sandbox-view',
    'The Sandbox point of view: every hand face up, and the Sandbox tools.',
  );
  await shot(
    page,
    FEATURE,
    'sandbox-panel',
    'The Sandbox tools: tokens, and the rewind slider.',
    panel,
  );

  // A huge pile of tokens.
  await page.locator('#token-name').fill('Synthetic Insect');
  const creature = page.getByRole('checkbox', { name: 'Creature' });
  if (!(await creature.isChecked())) await creature.click();
  await page.locator('#token-seat').selectOption(me.toString());
  const create = page.getByRole('button', { name: 'Create tokens' });

  // A count that is not a whole number of 1 or more says what is wrong, and makes nothing.
  const qty = page.locator('#token-qty');
  await qty.fill('1.5');
  await create.click();
  await expect(page.locator('#token-qty-error')).toHaveText('Enter a whole number, such as 3.');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'token-qty-error',
    'A token count of 1.5 says what is wrong under the field, and makes no tokens.',
    qty.locator('xpath=..'),
  );
  await qty.fill('1000000000000');
  await expect(page.locator('#token-qty-error')).toHaveCount(0);
  await hoverShot(
    page,
    FEATURE,
    'create-tokens-hover',
    'The hover state of Create tokens.',
    create,
    panel,
  );
  await create.click();
  const count = page.locator('.bf-tile .count', { hasText: 'x1T' });
  await expect(count).toBeVisible();
  await expect(count).toHaveAttribute('title', '1,000,000,000,000 copies');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'token-pile',
    'A trillion tokens share one tile. The count is short, x1T, and its tooltip has the full number.',
  );

  // A click on a permanent opens the move form.
  await moveCard(page, CARD.forest, 'hand', 'battlefield', me, '2');
  await page.locator('.bf-tile', { hasText: 'Synthetic Forest' }).first().click();
  const popover = page.locator('.move-popover');
  await expect(popover).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'move-popover',
    'A click on a card in the Sandbox view moves it to another zone.',
    popover,
  );
  // More cards than the pile has keeps the form open and says how many there are.
  await popover.locator('#move-qty').fill('99');
  await popover.getByRole('button', { name: 'Move' }).click();
  await expect(popover.locator('#move-qty-error')).toHaveText('There are only 2.');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'move-qty-error',
    'Moving 99 of a pile of 2 keeps the form open and says there are only 2.',
    popover,
  );
  await page.keyboard.press('Escape');

  // A click on a life total edits it in place.
  const header = page.getByLabel('Seat 1 information', { exact: true });
  const lifeTotal = header.getByLabel(/^Life:/);
  await hoverShot(
    page,
    FEATURE,
    'life-hover',
    'The hover state of a life total in the Sandbox view.',
    lifeTotal,
    header,
  );
  await lifeTotal.click();
  const input = page.getByRole('textbox', { name: /set life/i });
  await expect(input).toBeVisible();
  await input.fill('7');
  await shot(page, FEATURE, 'set-life', 'The life total as a field, with Set.', header);
  await page.getByRole('button', { name: 'Set', exact: true }).click();
  await expect(header.getByLabel('Life: 7')).toBeVisible();

  const slider = page.getByRole('slider', { name: /rewind/i });
  await hoverShot(
    page,
    FEATURE,
    'rewind-hover',
    'The hover state of the rewind slider.',
    slider,
    panel,
  );

  // A rewind opens the earlier copy of the game in the Sandbox view again.
  const rewindTitle = page.locator('.sandbox-rewind .sandbox-section-title');
  const decisions = Number(/\/ (\d+)\)/.exec(await rewindTitle.innerText())?.[1]);
  expect(decisions).toBeGreaterThan(1);
  await slider.focus();
  await page.keyboard.press('ArrowLeft');
  const earlier = (decisions - 1).toString();
  await expect(rewindTitle).toHaveText(`Rewind (${earlier} / ${earlier})`, { timeout: 10000 });
  await expect(page.locator('.sandbox-panel')).toBeVisible();
  await expect(povSelect(page)).toHaveValue('sandbox');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'after-rewind',
    'After a rewind the game is one decision earlier, still in the Sandbox view.',
  );
});

const SIZES: [number, number][] = [
  [1280, 720],
  [1600, 900],
];

for (const [width, height] of SIZES) {
  test(`4 seats in the Sandbox view at ${width.toString()} by ${height.toString()}: the hands of the opponents fit`, async ({
    page,
  }) => {
    await page.setViewportSize({ width, height });
    await startSandboxGame(page, [DECK, DECK, DECK, DECK]);
    // Every seat puts the first pile of its hand on the battlefield: creatures in the lanes,
    // under the row of hand cards that the Sandbox view shows for every opponent.
    for (let seat = 0; seat < 4; seat++) {
      const view = (await currentView(page)) as FullView;
      const group = view.players[seat]?.hand[0];
      if (!group) continue;
      await sendDecision(
        page,
        {
          action: 'moveObjects',
          fromZone: { kind: 'hand', seat },
          toZone: { kind: 'battlefield' },
          groupId: group.id,
          qty: group.qty,
        },
        true,
      );
    }
    const lanes = page.locator('.other-seats .bf-tile');
    await expect(lanes.first()).toBeVisible();
    // Each tile of an opponent fits in its lane: nothing of it is cut off.
    for (const tileBox of await lanes.all()) {
      const fits = await tileBox.evaluate((el) => {
        const row = el.closest('.row');
        if (!row) return false;
        const a = el.getBoundingClientRect();
        const b = row.getBoundingClientRect();
        return a.top >= b.top - 1 && a.bottom <= b.bottom + 1;
      });
      expect(fits).toBe(true);
    }
    await page.mouse.move(5, 5);
    await shot(
      page,
      FEATURE,
      `four-seats-${width.toString()}`,
      `4 seats in the Sandbox view at ${width.toString()} by ${height.toString()}: the cards of each opponent fit their lanes under the row of hand cards.`,
    );
  });
}
