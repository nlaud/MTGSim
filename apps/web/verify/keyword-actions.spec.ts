import { expect, test } from '../e2e/fixtures';
import {
  CARD,
  clickHandCard,
  currentView,
  handCount,
  life,
  moveCard,
  resolveWhatWasCast,
  seatHeader,
  seatTile,
  seedDeck,
  startSandboxGame,
  switchPov,
  syncCards,
  takeSeat,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'keyword-actions';
const BEHOLD_DECK = 'Verify Behold Deck';
const GOAD_DECK = 'Verify Goad Deck';
const REGEN_DECK = 'Verify Regen Deck';
const CLUE_DECK = 'Verify Clue Deck';
const FIGHT_DECK = 'Verify Fight Deck';
const SWAP_DECK = 'Verify Swap Deck';
const BULK_DECK = 'Verify Bulk Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    BEHOLD_DECK,
    '12 Synthetic Wyrm\n10 Synthetic Glimpse\n8 Synthetic Hatchling\n10 Synthetic Forest',
  );
  await seedDeck(request, GOAD_DECK, '20 Synthetic Squire\n20 Synthetic Taunt');
  await seedDeck(request, REGEN_DECK, '20 Synthetic Troll\n20 Synthetic Squire');
  await seedDeck(request, CLUE_DECK, '20 Synthetic Sleuth\n20 Synthetic Forest');
  await seedDeck(request, FIGHT_DECK, '20 Synthetic Squire\n20 Synthetic Brawl');
  await seedDeck(request, SWAP_DECK, '20 Synthetic Squire\n20 Synthetic Swap');
  await seedDeck(request, BULK_DECK, '20 Synthetic Squire\n20 Synthetic Bulk');
});

test('behold: the matching cards glow on the table and in the hand', async ({ page }) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [BEHOLD_DECK, BEHOLD_DECK], {
    needs: [
      [CARD.wyrm, 2],
      [CARD.glimpse, 1],
    ],
  });
  await moveCard(page, CARD.wyrm, 'hand', 'battlefield', me);
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Glimpse');
  await waitForRequest(page, 'chooseTargets');
  await seatHeader(page, opp).first().click();
  await waitForRequest(page, 'chooseBehold');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'behold-pick',
    'Behold a Wyrm: the Wyrm on the table and the Wyrm card in the hand glow, and the pass panel says what to click, with a button to cast without beholding.',
  );
  const wyrm = tile(page, 'viewer', 'Synthetic Wyrm');
  await hoverShot(page, FEATURE, 'behold-tile-hover', 'Hover on the Wyrm on the table.', wyrm);
  await hoverShot(
    page,
    FEATURE,
    'behold-hand-hover',
    'Hover on the Wyrm card in the hand, which can be revealed.',
    page.locator('.hand .hand-card.target-legal').first(),
  );
  const decline = page.getByRole('button', { name: "Don't behold" });
  await hoverShot(page, FEATURE, 'behold-decline-hover', "Hover on Don't behold.", decline);
  const lifeBefore = Number(await life(page, me));
  await wyrm.click();
  await resolveWhatWasCast(page);
  await expect.poll(async () => Number(await life(page, me))).toBe(lifeBefore + 3);
  await switchPov(page, me.toString());
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'behold-resolved',
    'The spell resolved with a Wyrm beheld: its controller gained 3 life, and the Wyrm stays on the table.',
  );
});

test('behold or pay: the pass panel offers to pay the extra mana instead', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [BEHOLD_DECK, BEHOLD_DECK], {
    needs: [
      [CARD.wyrm, 1],
      [CARD.hatchling, 1],
      [CARD.forest, 3],
    ],
  });
  for (let i = 0; i < 3; i++) await moveCard(page, CARD.forest, 'hand', 'battlefield', me);
  await moveCard(page, CARD.wyrm, 'hand', 'battlefield', me);
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Hatchling');
  await waitForRequest(page, 'chooseBehold');
  await page.mouse.move(5, 5);
  const pay = page.getByRole('button', { name: 'Pay {2} instead' });
  await expect(pay).toBeVisible();
  await shot(
    page,
    FEATURE,
    'behold-or-pay',
    'Behold a Dragon or pay {2}: the Dragon glows, and the pass panel offers Pay {2} instead.',
  );
  await hoverShot(page, FEATURE, 'behold-or-pay-hover', 'Hover on Pay {2} instead.', pay);
});

test('goad: a goaded creature shows who goaded it', async ({ page }) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [GOAD_DECK, GOAD_DECK], {
    needs: [CARD.taunt],
    otherNeeds: [CARD.squire],
  });
  await moveCard(page, CARD.squire, 'hand', 'battlefield', opp);
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Taunt');
  await waitForRequest(page, 'chooseTargets');
  await seatTile(page, opp, 'Synthetic Squire').click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  const badge = seatTile(page, opp, 'Synthetic Squire').locator('.badge-goaded');
  await expect(badge).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'goaded-badge',
    `The creature of Seat ${(opp + 1).toString()} shows a Goaded badge after Seat ${(me + 1).toString()} goads it.`,
  );
  await hoverShot(
    page,
    FEATURE,
    'goaded-badge-hover',
    'Hover on the goaded creature: its zoom and the badge name who goaded it.',
    seatTile(page, opp, 'Synthetic Squire'),
  );
});

test('regenerate: a regeneration shield shows on its permanent', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [REGEN_DECK, REGEN_DECK], {
    needs: [CARD.troll],
  });
  await moveCard(page, CARD.troll, 'hand', 'battlefield', me);
  await takeSeat(page, me);
  const troll = tile(page, 'viewer', 'Synthetic Troll');
  await troll.click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await expect(troll.locator('.badge-regen')).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'regen-badge',
    'After its ability resolves, the creature shows a Regen badge for its regeneration shield.',
  );
  await hoverShot(page, FEATURE, 'regen-badge-hover', 'Hover on the shielded creature.', troll);
});

test('investigate: the Clue token can be activated to draw a card', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [CLUE_DECK, CLUE_DECK], {
    needs: [
      [CARD.sleuth, 1],
      [CARD.forest, 2],
    ],
  });
  for (let i = 0; i < 2; i++) await moveCard(page, CARD.forest, 'hand', 'battlefield', me);
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Sleuth');
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  const clue = tile(page, 'viewer', 'Clue');
  await expect(clue).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'clue-token', 'Investigate made a Clue token on the table.');
  await hoverShot(
    page,
    FEATURE,
    'clue-token-hover',
    'Hover on the Clue: it can be activated.',
    clue,
  );
  const handBefore = await handCount(page, me);
  await clue.click();
  const autoPay = page.getByRole('button', { name: 'Auto pay' });
  await expect(autoPay).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'clue-pay',
    'A click on the Clue activates its ability, and the pass panel asks for its {2}.',
  );
  await autoPay.click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await expect.poll(() => handCount(page, me)).toBe(handBefore + 1);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'clue-drawn',
    'The Clue was sacrificed for its ability, and its controller drew a card.',
  );
});

test('fight: both creatures are picked on the table', async ({ page }) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [FIGHT_DECK, FIGHT_DECK], {
    needs: [CARD.brawl, CARD.squire],
    otherNeeds: [CARD.squire],
  });
  await moveCard(page, CARD.squire, 'hand', 'battlefield', opp);
  await moveCard(page, CARD.squire, 'hand', 'battlefield', me);
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Brawl');
  await waitForRequest(page, 'chooseTargets');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'fight-first-target',
    'The first target of the fight: only the creature its caster controls glows.',
  );
  await tile(page, 'viewer', 'Synthetic Squire').click();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'fight-second-target',
    'The second target: the first shows as chosen, and only the creature of the opponent glows.',
  );
  await hoverShot(
    page,
    FEATURE,
    'fight-second-target-hover',
    'Hover on the creature the fight can target.',
    seatTile(page, opp, 'Synthetic Squire'),
  );
  await seatTile(page, opp, 'Synthetic Squire').click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await expect
    .poll(async () => ((await currentView(page))?.log ?? []).join(' | '), { timeout: 10000 })
    .toContain('Synthetic Brawl');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'fight-resolved',
    'Each 2/2 dealt 2 damage to the other, so both died.',
  );
});

test('exchange: two creatures are picked on the table and swap controllers', async ({ page }) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [SWAP_DECK, SWAP_DECK], {
    needs: [CARD.swap, CARD.squire],
    otherNeeds: [CARD.squire],
  });
  await moveCard(page, CARD.squire, 'hand', 'battlefield', opp);
  await moveCard(page, CARD.squire, 'hand', 'battlefield', me);
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Swap');
  await waitForRequest(page, 'chooseTargets');
  await tile(page, 'viewer', 'Synthetic Squire').click();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'exchange-second-target',
    'Exchange control of two target creatures: the first is picked, and the other creatures glow for the second.',
  );
  await seatTile(page, opp, 'Synthetic Squire').click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  const mine = seatTile(page, me, 'Synthetic Squire');
  await expect(mine.locator('.badge-control')).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'exchange-resolved',
    'Each player now controls the creature of the other, and each tile says who owns it.',
  );
});

test('double: the doubled power and toughness show on the creature', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [BULK_DECK, BULK_DECK], {
    needs: [CARD.bulk, CARD.squire],
  });
  await moveCard(page, CARD.squire, 'hand', 'battlefield', me);
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Bulk');
  await waitForRequest(page, 'chooseTargets');
  await tile(page, 'viewer', 'Synthetic Squire').click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  const squire = tile(page, 'viewer', 'Synthetic Squire');
  await expect(squire).toContainText('4/4', { timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'double-resolved',
    'The 2/2 shows 4/4 after its power and toughness are doubled.',
  );
  await hoverShot(page, FEATURE, 'double-hover', 'Hover on the doubled creature.', squire);
});
