import { expect, test } from '../e2e/fixtures';
import {
  CARD,
  clickHandCard,
  creature,
  life,
  makeTokens,
  moveCard,
  passUntil,
  passUntilRequest,
  resolveWhatWasCast,
  seatHeader,
  seatTile,
  seedDeck,
  sendDecision,
  startSandboxGame,
  switchPov,
  syncCards,
  takeSeat,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'keyword-actions-permanents';
const BADGE_DECK = 'Verify Badges Deck';
const PROLIFERATE_DECK = 'Verify Proliferate Deck';
const PROLIFERATE_PILE_DECK = 'Verify Proliferate Pile Deck';
const BOLSTER_DECK = 'Verify Bolster Deck';
const SUPPORT_DECK = 'Verify Support Deck';
const TOKEN_DECK = 'Verify Populate Amass Deck';
const CHARGER_DECK = 'Verify Exert Attack Deck';
const CONVERT_DECK = 'Verify Convert Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    BADGE_DECK,
    '10 Synthetic Hold\n10 Synthetic Colossus\n10 Synthetic Runner\n10 Synthetic Squire',
  );
  await seedDeck(
    request,
    PROLIFERATE_DECK,
    '10 Synthetic Seed\n10 Synthetic Pulse\n10 Synthetic Squire\n10 Synthetic Venom',
  );
  await seedDeck(request, PROLIFERATE_PILE_DECK, '20 Synthetic Harvest');
  await seedDeck(
    request,
    BOLSTER_DECK,
    '15 Synthetic Squire\n15 Synthetic Runner\n10 Synthetic Bolster',
  );
  await seedDeck(request, SUPPORT_DECK, '20 Synthetic Squire\n20 Synthetic Rally');
  await seedDeck(request, TOKEN_DECK, '20 Synthetic Bloom\n20 Synthetic Muster');
  await seedDeck(request, CHARGER_DECK, '40 Synthetic Charger');
  await seedDeck(request, CONVERT_DECK, '20 Synthetic Dawn\n20 Synthetic Shift');
});

test('badges: detained, monstrous, and exerted show on permanent tiles', async ({ page }) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [BADGE_DECK, BADGE_DECK], {
    needs: [
      [CARD.hold, 1],
      [CARD.colossus, 1],
      [CARD.runner, 1],
    ],
    otherNeeds: [[CARD.squire, 1]],
  });
  await moveCard(page, CARD.colossus, 'hand', 'battlefield', me);
  await moveCard(page, CARD.runner, 'hand', 'battlefield', me);
  await moveCard(page, CARD.squire, 'hand', 'battlefield', opp);
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Hold');
  await waitForRequest(page, 'chooseTargets');
  await seatTile(page, opp, 'Synthetic Squire').click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());

  await tile(page, 'viewer', 'Synthetic Colossus').click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());

  await tile(page, 'viewer', 'Synthetic Runner').click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());

  await expect(seatTile(page, opp, 'Synthetic Squire').locator('.badge-detained')).toBeVisible();
  await expect(
    tile(page, 'viewer', 'Synthetic Colossus').locator('.badge-monstrous'),
  ).toBeVisible();
  await expect(tile(page, 'viewer', 'Synthetic Runner').locator('.badge-exerted')).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'badges',
    'Detained badge on the opponent creature, and Monstrous and Exerted badges on the player permanents.',
  );
  await hoverShot(
    page,
    FEATURE,
    'badges-exerted-hover',
    'Hover on the exerted creature.',
    tile(page, 'viewer', 'Synthetic Runner'),
  );
});

test('proliferate: permanents and players with counters are picked on the table', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [PROLIFERATE_DECK, PROLIFERATE_DECK], {
    needs: [
      [CARD.seed, 1],
      [CARD.pulse, 1],
      [CARD.squire, 1],
      [CARD.venom, 1],
    ],
  });
  await moveCard(page, CARD.squire, 'hand', 'battlefield', me);
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Venom');
  await waitForRequest(page, 'chooseTargets');
  await seatHeader(page, opp).first().click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());

  await clickHandCard(page, 'Synthetic Seed');
  await waitForRequest(page, 'chooseTargets');
  await tile(page, 'viewer', 'Synthetic Squire').click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());

  await clickHandCard(page, 'Synthetic Pulse');
  await passUntilRequest(page, 'chooseProliferate');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'proliferate-pick',
    'Proliferate: the permanents and the players with counters glow, and the pass panel says what to click.',
  );
  await hoverShot(
    page,
    FEATURE,
    'proliferate-player-hover',
    'Hover on a player with poison counters while proliferating.',
    seatHeader(page, opp).first(),
  );
  await seatHeader(page, opp).first().click();
  await tile(page, 'viewer', 'Synthetic Squire').click();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'proliferate-picked',
    'Proliferate: the opponent and the creature are both picked.',
  );
  const confirm = page.getByRole('button', { name: /^Proliferate/ });
  await hoverShot(
    page,
    FEATURE,
    'proliferate-confirm-hover',
    'Hover on the Proliferate button.',
    confirm,
  );
  await confirm.click();
  await expect(tile(page, 'viewer', 'Synthetic Squire')).toContainText('4/4');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'proliferate-done',
    'After the proliferate the creature has two counters and the opponent six poison counters.',
  );
});

test('proliferate: a part of a pile can be picked', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [PROLIFERATE_PILE_DECK, PROLIFERATE_PILE_DECK], {
    needs: [[CARD.harvest, 1]],
  });
  await makeTokens(page, 'Synthetic Squire', me, '5');
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Harvest');
  await passUntilRequest(page, 'chooseProliferate');
  const pile = tile(page, 'viewer', 'Synthetic Squire');
  await pile.click();
  const howMany = page.getByRole('dialog', { name: 'Proliferate Synthetic Squire' });
  await expect(howMany.getByRole('button', { name: 'Proliferate 5' })).toBeEnabled();
  await howMany.getByRole('textbox').fill('2');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'proliferate-how-many',
    'A pile with counters asks how many of it to proliferate.',
    howMany,
  );
  const some = howMany.getByRole('button', { name: 'Proliferate 2' });
  await hoverShot(
    page,
    FEATURE,
    'proliferate-how-many-hover',
    'Hover on the button of the pile dialog.',
    some,
  );
  await some.click();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'proliferate-pile-picked', 'Two of the five in the pile are picked.');
  await page.getByRole('button', { name: /^Proliferate/ }).click();
  await expect(
    page.locator('.viewer-seat-area .bf-tile').filter({ hasText: 'Synthetic Squire' }),
  ).toHaveCount(2);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'proliferate-pile-done',
    'After the proliferate the pile is two piles: two with ten counters and three with nine.',
  );
});

test('bolster: tied creatures glow on the table for a single click', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [BOLSTER_DECK, BOLSTER_DECK], {
    needs: [
      [CARD.bolster, 1],
      [CARD.squire, 1],
      [CARD.runner, 1],
    ],
  });
  await moveCard(page, CARD.squire, 'hand', 'battlefield', me);
  await moveCard(page, CARD.runner, 'hand', 'battlefield', me);
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Bolster');
  await passUntilRequest(page, 'choosePermanent');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'bolster-pick',
    'Bolster 2 with tied creatures: click a creature with the least toughness on the table.',
  );
  await tile(page, 'viewer', 'Synthetic Squire').first().click();
  await expect(tile(page, 'viewer', 'Synthetic Squire')).toContainText('4/4');
});

test('support: up to two creatures are targeted on the table', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [SUPPORT_DECK, SUPPORT_DECK], {
    needs: [
      [CARD.rally, 1],
      [CARD.squire, 2],
    ],
  });
  await moveCard(page, CARD.squire, 'hand', 'battlefield', me);
  await sendDecision(
    page,
    { action: 'createTokens', seat: me, definition: creature('Verify Raider', 2), qty: '1' },
    true,
  );
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Rally');
  await waitForRequest(page, 'chooseTargets');
  await tile(page, 'viewer', 'Synthetic Squire').click();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'support-pick',
    'Support 2: one creature is a target and the other can still be added.',
  );
  await tile(page, 'viewer', 'Verify Raider').click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await expect(tile(page, 'viewer', 'Synthetic Squire')).toContainText('3/3');
  await expect(tile(page, 'viewer', 'Verify Raider')).toContainText('3/4');
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'support-done', 'Each supported creature has one +1/+1 counter.');
});

test('populate: the token to copy is a click on the table', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [TOKEN_DECK, TOKEN_DECK], {
    needs: [[CARD.bloom, 1]],
  });
  for (const name of ['Verify Elf', 'Verify Ogre']) {
    await sendDecision(
      page,
      { action: 'createTokens', seat: me, definition: creature(name, 2), qty: '1' },
      true,
    );
  }
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Bloom');
  await passUntilRequest(page, 'choosePermanent');
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'populate-pick', 'Populate: both creature tokens glow.');
  await hoverShot(
    page,
    FEATURE,
    'populate-hover',
    'Hover on a token that can be copied.',
    tile(page, 'viewer', 'Verify Ogre'),
  );
  await tile(page, 'viewer', 'Verify Ogre').click();
  await expect(page.locator('.viewer-seat-area .bf-tile', { hasText: 'Verify Ogre' })).toHaveCount(
    2,
  );
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'populate-done', 'The chosen token has a copy.');
});

test('amass: a new Army without one, and a click between two Armies', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [TOKEN_DECK, TOKEN_DECK], {
    needs: [[CARD.muster, 2]],
  });
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Muster');
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await expect(tile(page, 'viewer', 'Orc Army')).toContainText('2/2');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'amass-new-army',
    'Amass without an Army makes an Orc Army token with two +1/+1 counters.',
  );
  await sendDecision(
    page,
    {
      action: 'createTokens',
      seat: me,
      definition: creature('Verify Guard', 2, [], ['Skeleton', 'Army']),
      qty: '1',
    },
    true,
  );
  await expect(tile(page, 'viewer', 'Verify Guard')).toBeVisible();
  await clickHandCard(page, 'Synthetic Muster');
  await passUntilRequest(page, 'choosePermanent');
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'amass-pick', 'Amass with two Armies: both glow for one click.');
  await tile(page, 'viewer', 'Verify Guard').click();
  await expect(tile(page, 'viewer', 'Verify Guard')).toContainText('4/5');
  await expect(tile(page, 'viewer', 'Orc Army')).toContainText('2/2');
});

test('exert: an attacker is exerted with a click after the attack', async ({ page }) => {
  test.setTimeout(180_000);
  const { me } = await startSandboxGame(page, [CHARGER_DECK, CHARGER_DECK], {
    needs: [[CARD.charger, 1]],
  });
  await moveCard(page, CARD.charger, 'hand', 'battlefield', me);
  await takeSeat(page, me);
  await passUntil(page, (view) => view.step === 'declareAttackers' && view.activePlayer === me);
  await switchPov(page, me.toString());
  const charger = tile(page, 'viewer', 'Synthetic Charger');
  await charger.click();
  await page.getByRole('button', { name: /^Attack \(/ }).click();
  await waitForRequest(page, 'chooseExert');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'exert-attack-ask',
    'The attacker that can be exerted glows, and the pass panel offers to exert it or not.',
  );
  await hoverShot(
    page,
    FEATURE,
    'exert-attack-decline-hover',
    "Hover on Don't exert.",
    page.getByRole('button', { name: "Don't exert" }),
  );
  await charger.click();
  const exert = page.getByRole('button', { name: /^Exert/ });
  await hoverShot(page, FEATURE, 'exert-attack-confirm-hover', 'Hover on Exert.', exert);
  await exert.click();
  await expect(charger.locator('.badge-exerted')).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'exert-attack-done',
    'The exerted attacker has the Exerted badge and its ability is on the stack.',
  );
  await resolveWhatWasCast(page);
  await expect.poll(() => life(page, me)).toBe('24');
});

test('convert: the permanent turns to its other face', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [CONVERT_DECK, CONVERT_DECK], {
    needs: [[CARD.shift, 1]],
  });
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Dawn');
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await clickHandCard(page, 'Synthetic Shift');
  await waitForRequest(page, 'chooseTargets');
  await tile(page, 'viewer', 'Synthetic Dawn').click();
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await expect(tile(page, 'viewer', 'Synthetic Dusk')).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'convert-done', 'The converted creature shows its back face.');
});
