import { expect, test } from '../e2e/fixtures';
import {
  CARD,
  clickHandCard,
  countCard,
  currentView,
  findGroup,
  life,
  makeTokens,
  moveCard,
  passOnce,
  passUntil,
  seedDeck,
  sendDecision,
  startSandboxGame,
  switchPov,
  syncCards,
  takeSeat,
  tile,
} from '../e2e/table_helpers';
import { clip, hoverShot, shot } from './evidence';

const FEATURE = 'permanents';
const ATTACH_DECK = 'Verify Attach Deck';
const VEHICLE_DECK = 'Verify Vehicle Deck';
const ATTACK_DECK = 'Verify Walker Deck';
const CLASS_DECK = 'Verify Class Deck';
const EPIC_DECK = 'Verify Epic Deck';
const UNTAP_DECK = 'Verify Untap Deck';
const ATTRACTION_DECK = 'Verify Attraction Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    ATTACH_DECK,
    '14 Synthetic Squire\n13 Synthetic Rampart\n13 Synthetic Blade',
  );
  await seedDeck(
    request,
    VEHICLE_DECK,
    '14 Synthetic Plains\n13 Synthetic Skiff\n13 Synthetic Chronicle',
  );
  await seedDeck(
    request,
    ATTACK_DECK,
    '14 Synthetic Squire\n13 Synthetic Sage\n13 Synthetic Bastion',
  );
  await seedDeck(request, CLASS_DECK, '32 Synthetic Forest\n8 Synthetic Pennant');
  await seedDeck(request, EPIC_DECK, '30 Synthetic Forest\n10 Synthetic Epic');
  await seedDeck(request, UNTAP_DECK, '20 Synthetic Forest\n20 Synthetic Squire');
  await seedDeck(
    request,
    ATTRACTION_DECK,
    [
      '1 Synthetic Carousel',
      '1 Synthetic Coaster',
      '10 Synthetic Midway',
      '10 Synthetic Roll Booster',
      '10 Synthetic Chime',
      '10 Synthetic Forest',
    ].join('\n'),
  );
});

async function sitDown(page: import('@playwright/test').Page, seat: number) {
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, seat);
}

test('tokens in a pile, an Aura and an Equipment tucked under their creature', async ({ page }) => {
  const { me } = await startSandboxGame(page, [ATTACH_DECK, ATTACH_DECK], {
    needs: [CARD.squire, CARD.rampart, CARD.blade],
  });
  await moveCard(page, CARD.squire, 'hand', 'battlefield', me);
  await makeTokens(page, 'Verify Soldier', me, '5');
  await sitDown(page, me);

  const pile = tile(page, 'viewer', 'Verify Soldier');
  await expect(pile).toHaveAttribute('data-qty', '5');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'token-pile',
    'Five tokens of one kind share a tile, with a count in its corner.',
    page.locator('.viewer-seat-area'),
  );
  await hoverShot(
    page,
    FEATURE,
    'pile-hover',
    'The hover state of a pile: it lifts and its zoom opens.',
    pile,
    page.locator('.table-screen'),
  );

  await clickHandCard(page, 'Synthetic Rampart');
  await expect(page.locator('.pass-status')).toHaveText(/Choose target: a creature/);
  const squire = tile(page, 'viewer', 'Synthetic Squire');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'aura-targets',
    'Casting an Aura: the creatures it can enchant glow, and the prompt says what to pick.',
  );
  const pass = page.locator('.pass');
  await shot(
    page,
    FEATURE,
    'target-cancel',
    'While a target is picked, Cancel says that Escape cancels too.',
    pass,
  );
  await hoverShot(
    page,
    FEATURE,
    'target-cancel-hover',
    'The hover state of Cancel.',
    pass.getByRole('button', { name: 'Cancel' }),
    pass,
  );
  await page.keyboard.press('Escape');
  await expect(page.locator('.pass-status')).not.toHaveText(/Choose target/);
  await clickHandCard(page, 'Synthetic Rampart');
  await expect(page.locator('.pass-status')).toHaveText(/Choose target: a creature/);
  await squire.click();
  await passOnce(page);
  const rampart = squire.locator('.bf-attach', { hasText: 'Synthetic Rampart' });
  await expect(rampart).toBeVisible({ timeout: 10000 });

  await clickHandCard(page, 'Synthetic Blade');
  await passOnce(page);
  const blade = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Blade' });
  await expect(blade).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'equipment-unattached',
    'An Equipment on its own glows: its equip ability can be used.',
    page.locator('.viewer-seat-area'),
  );
  await blade.click();
  await squire.click();
  await passOnce(page);
  await expect(squire.locator('.bf-attach')).toHaveCount(2, { timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'attached',
    'The Aura and the Equipment tucked under their creature, which shows its new power.',
    page.locator('.viewer-seat-area'),
  );
  await hoverShot(
    page,
    FEATURE,
    'attachment-hover',
    'The hover state of an attachment: its host is outlined.',
    rampart,
    page.locator('.viewer-seat-area'),
  );
});

test('a planeswalker and a battle, and attackers that pick them', async ({ page }) => {
  test.setTimeout(120_000);
  const { me, opp, third } = await startSandboxGame(page, [ATTACK_DECK, ATTACK_DECK, ATTACK_DECK], {
    needs: [CARD.sage, CARD.bastion],
  });
  await makeTokens(page, 'Synthetic Squire', third, '1');
  await makeTokens(page, 'Synthetic Raider', third, '3');
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Sage');
  await passOnce(page);
  await clickHandCard(page, 'Synthetic Bastion');
  await passOnce(page);

  const protector = page.locator('.named-choice-dialog');
  await expect(protector).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'battle-protector',
    'A Siege asks which opponent protects it.',
    protector,
  );
  await protector.getByRole('button', { name: `Seat ${(opp + 1).toString()}` }).click();
  await expect(protector).toBeHidden();

  const sage = tile(page, 'viewer', 'Synthetic Sage');
  await expect(sage.locator('.badge-loyalty')).toHaveText('Loyalty 3', { timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'walker-and-battle',
    'A planeswalker with its loyalty, and a battle with its defense and protector.',
    page.locator('.viewer-seat-area'),
  );
  await hoverShot(
    page,
    FEATURE,
    'loyalty-hover',
    'The hover state of the loyalty badge.',
    sage.locator('.badge-loyalty'),
    sage,
  );

  await sage.click();
  const menu = page.getByRole('dialog', { name: 'Abilities: Synthetic Sage' });
  await expect(menu).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'walker-abilities',
    'A click on a planeswalker lists its loyalty abilities.',
    menu,
  );
  await hoverShot(
    page,
    FEATURE,
    'walker-ability-hover',
    'The hover state of a loyalty ability.',
    menu.locator('.ability-item', { hasText: '[+1]' }),
    menu,
  );
  await page.keyboard.press('Escape');

  await passUntil(page, (view) => view.activePlayer === third && view.step === 'declareAttackers');
  await switchPov(page, third.toString());
  const attacker = tile(page, 'viewer', 'Synthetic Squire');
  await attacker.click();
  const target = page.locator('.other-seats .bf-tile.attack-target', { hasText: 'Synthetic Sage' });
  await expect(target).toBeVisible();
  const from = await attacker.boundingBox();
  if (!from) throw new Error('The attacker has no box.');
  await page.mouse.move(from.x + from.width / 2, from.y - 120);
  await shot(
    page,
    FEATURE,
    'attack-targets',
    'An attacker picks what it attacks: the planeswalker and the battle light up.',
  );
  await hoverShot(
    page,
    FEATURE,
    'attack-target-hover',
    'The hover state of a planeswalker to attack.',
    target,
    page.locator('.other-seats'),
  );
});

test('a Saga and its chapter, and a Vehicle crewed by part of a pile', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [VEHICLE_DECK, VEHICLE_DECK], {
    needs: [CARD.skiff, CARD.chronicle],
  });
  await makeTokens(page, 'Synthetic Squire', me, '5');
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Skiff');
  await passOnce(page);
  await clickHandCard(page, 'Synthetic Chronicle');
  await passOnce(page);
  const saga = tile(page, 'viewer', 'Synthetic Chronicle');
  await expect(saga.locator('.badge-lore')).toHaveText('Lore 1/3', { timeout: 10000 });

  await passUntil(
    page,
    (view) => view.turnNumber >= 3 && view.activePlayer === me && view.step === 'preCombatMain',
  );
  await expect(saga.locator('.badge-lore')).toHaveText('Lore 2/3', { timeout: 10000 });
  const skiff = tile(page, 'viewer', 'Synthetic Skiff');
  await expect(skiff).toHaveClass(/can-activate/);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'saga-and-vehicle',
    'A Saga on chapter 2, and a Vehicle that glows because it can be crewed.',
    page.locator('.viewer-seat-area'),
  );
  await hoverShot(
    page,
    FEATURE,
    'vehicle-hover',
    'The hover state of a Vehicle that can be crewed.',
    skiff,
    page.locator('.viewer-seat-area'),
  );

  await skiff.click();
  await tile(page, 'viewer', 'Synthetic Squire').click();
  const howMany = page.getByRole('dialog', { name: 'Crew with Synthetic Squire' });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'crew-how-many',
    'Crewing with a pile asks how many of it tap.',
    howMany,
  );
  await howMany.getByRole('button', { name: 'Crew with 1' }).click();
  await page.getByRole('button', { name: 'Crew', exact: true }).click();
  await passOnce(page);
  const crewed = page.locator('.viewer-seat-area .creature-lane .bf-tile', {
    hasText: 'Synthetic Skiff',
  });
  await expect(crewed).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'crewed',
    'The crewed Vehicle joins the creatures, and the pile splits into tapped and untapped.',
    page.locator('.viewer-seat-area'),
  );
});

test('a Class levels up with a click', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [CLASS_DECK, CLASS_DECK], {
    needs: [CARD.pennant, CARD.forest],
  });
  for (let i = 0; i < 3; i++) await moveCard(page, CARD.forest, 'hand', 'battlefield', me);
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Pennant');
  await passOnce(page);
  const pennant = tile(page, 'viewer', 'Synthetic Pennant');
  await expect(pennant.locator('.badge-class')).toContainText('Level 1/3', { timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'class-level-1',
    'A Class on level 1, with its level badge.',
    page.locator('.viewer-seat-area'),
  );
  await pennant.click();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'class-level-up-cost',
    'A click on the Class asks for the cost of the next level.',
  );
  await page
    .getByRole('button', { name: /auto.?pay|pay/i })
    .first()
    .click();
  await passOnce(page);
  await expect(pennant.locator('.badge-class')).toContainText('Level 2/3', { timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'class-level-2',
    'The Class on level 2.',
    page.locator('.viewer-seat-area'),
  );
});

test('a Saga with read ahead starts on the chapter its player picks, and skips the others', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [EPIC_DECK, EPIC_DECK], { needs: [CARD.epic] });
  await sitDown(page, me);
  const lifeBefore = Number(await life(page, me));
  await clickHandCard(page, 'Synthetic Epic');
  await passOnce(page);
  const dialog = page.getByRole('dialog', { name: /Choose chapter/ });
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await expect(page.locator('.pass-status')).toHaveText(/chooses the chapter to start on/);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'read-ahead-choice',
    'A Saga with read ahead asks which chapter it starts on, and the pass panel says so.',
  );
  await dialog.getByRole('radio', { name: 'III', exact: true }).click();
  await dialog.getByRole('button', { name: /confirm/i }).click();
  const epic = tile(page, 'viewer', 'Synthetic Epic');
  await expect(epic.locator('.badge-lore')).toContainText('Lore 3/3', { timeout: 10000 });
  await passOnce(page);
  await expect
    .poll(async () => Number(await life(page, me)), { timeout: 10000 })
    .toBe(lifeBefore + 100);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'read-ahead-chapter-3',
    'Starting on chapter III triggers only chapter III: 100 life, not 111.',
  );
});

async function watchScrollBars(page: import('@playwright/test').Page) {
  await page.evaluate(() => {
    const w = window as unknown as { __scrollBarFrames: number; __watchRows: boolean };
    w.__scrollBarFrames = 0;
    w.__watchRows = true;
    const watch = () => {
      if (!w.__watchRows) return;
      const rows = document.querySelectorAll<HTMLElement>('.viewer-seat-area .row');
      // A horizontal scroll bar takes height from the row, so its client box is shorter.
      if (Array.from(rows).some((row) => row.offsetHeight > row.clientHeight)) {
        w.__scrollBarFrames++;
      }
      requestAnimationFrame(watch);
    };
    requestAnimationFrame(watch);
  });
}

async function scrollBarFrames(page: import('@playwright/test').Page): Promise<number> {
  return page.evaluate(() => {
    const w = window as unknown as { __scrollBarFrames: number; __watchRows: boolean };
    w.__watchRows = false;
    return w.__scrollBarFrames;
  });
}

test('a pile turns without a scroll bar when it taps and untaps', async ({ page }) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [UNTAP_DECK, UNTAP_DECK], {
    needs: [[CARD.forest, 4]],
  });
  for (let i = 0; i < 4; i++) await moveCard(page, CARD.forest, 'hand', 'battlefield', me);
  const oppCard = (await countCard(page, 'hand', opp, CARD.forest)) > 0 ? CARD.forest : CARD.squire;
  await moveCard(page, oppCard, 'hand', 'battlefield', opp);
  await sitDown(page, me);
  const forests = tile(page, 'viewer', 'Synthetic Forest');
  const lane = page.locator('.viewer-seat-area .edge-lane');

  await watchScrollBars(page);
  await sendDecision(page, {
    action: 'activateAbility',
    groupId: await findGroup(page, 'battlefield', me, CARD.forest),
    abilityIndex: 0,
    qty: '4',
    colorChoices: null,
  });
  await expect(forests).toHaveClass(/tapped/, { timeout: 10000 });
  await page.waitForTimeout(500);
  expect(await scrollBarFrames(page), 'frames with a scroll bar while the pile taps').toBe(0);

  await passUntil(page, (view) => view.activePlayer !== me && view.step === 'endStep');
  await expect(page.locator('.pass-switch')).toHaveCount(0);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'untap-before',
    'Four tapped Forests in one pile, before the untap step.',
    lane,
  );

  await watchScrollBars(page);
  await clip(
    page,
    FEATURE,
    'untap-step',
    'The untap step: the pile turns upright, and no scroll bar shows under its row while it turns.',
    async () => {
      await page.keyboard.press('Space');
      await expect(forests).not.toHaveClass(/tapped/, { timeout: 10000 });
    },
    600,
    lane,
  );
  expect(await scrollBarFrames(page), 'frames with a scroll bar while the pile untaps').toBe(0);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'untap-after',
    'The Forests upright after the untap step, with no scroll bar under their row.',
    lane,
  );
});

test('rolling to visit Attractions uses lit numbers and the die roll UI', async ({ page }) => {
  test.setTimeout(150_000);
  const { me } = await startSandboxGame(page, [ATTRACTION_DECK, ATTRACTION_DECK], {
    needs: [[CARD.midway, 2], CARD.rollBooster, CARD.chime, CARD.forest],
  });
  await moveCard(page, CARD.rollBooster, 'hand', 'battlefield', me);
  await moveCard(page, CARD.chime, 'hand', 'battlefield', me);
  await moveCard(page, CARD.forest, 'hand', 'battlefield', me);
  await sitDown(page, me);

  await clickHandCard(page, 'Synthetic Midway');
  await passOnce(page);
  await clickHandCard(page, 'Synthetic Midway');
  await passOnce(page);

  await expect(tile(page, 'viewer', 'Synthetic Carousel')).toBeVisible({ timeout: 10000 });
  await expect(tile(page, 'viewer', 'Synthetic Coaster')).toBeVisible({ timeout: 10000 });

  await passUntil(
    page,
    (view) => view.turnNumber >= 3 && view.activePlayer === me && view.step === 'preCombatMain',
  );
  await switchPov(page, me.toString());

  const dialog = page.getByRole('dialog', { name: /Modify the roll/ });
  await expect(dialog).toBeVisible({ timeout: 10000 });
  const keep = dialog.getByRole('button', { name: /Keep the roll/i });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'attraction-modify-roll',
    'At the beginning of the main phase, a die-roll modifier asks whether to change the roll to visit Attractions.',
    dialog,
  );
  await hoverShot(
    page,
    FEATURE,
    'attraction-modify-roll-hover',
    'The hover state of Keep the roll on the visit roll dialog.',
    keep,
    dialog,
  );
  await hoverShot(
    page,
    FEATURE,
    'attraction-modify-option-hover',
    'The hover state of the die-roll modifier option on the visit roll dialog.',
    dialog.getByRole('button', { name: /Add 3 to the result/i }),
    dialog,
  );

  const resultOverlay = page.getByRole('status', { name: 'Coin flips and die rolls' });
  await clip(
    page,
    FEATURE,
    'attraction-visit-roll',
    'Keeping the roll shows the d6 result on the table as a die roll.',
    async () => {
      await keep.click();
      await expect(resultOverlay).toContainText(/rolls a d6: \d+/, { timeout: 10000 });
    },
    600,
  );

  await expect(page.getByLabel('Game log')).toContainText(/rolls a d6: 3/);
  const orderDialog = page.getByRole('dialog', { name: 'Order Simultaneous Triggers' });
  await expect(orderDialog).toBeVisible({ timeout: 10000 });
  await expect(orderDialog).toContainText('Synthetic Coaster');
  await expect(orderDialog).toContainText('Synthetic Chime');
  await expect(orderDialog).not.toContainText('Synthetic Carousel');
  await orderDialog.getByRole('button', { name: 'Confirm trigger order' }).click();
  await passUntil(page, (view) => view.players[me]?.life === '26');
  await expect.poll(async () => (await currentView(page))?.stack.length ?? -1).toBe(0);
  expect(await life(page, me)).toBe('26');

  const carousel = tile(page, 'viewer', 'Synthetic Carousel');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'attractions-lit',
    'Two Attractions on the battlefield with their lit number badges after rolling 3: Coaster (3, 5) visited and Carousel (2, 6) did not.',
    page.locator('.viewer-seat-area'),
  );
  await hoverShot(
    page,
    FEATURE,
    'attraction-hover',
    'The hover state of an Attraction tile, with its zoom and lit numbers.',
    carousel,
    page.locator('.table-screen'),
  );
});
