import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  clickHandCard,
  creature,
  life,
  passUntil,
  passUntilRequest,
  resolveWhatWasCast,
  seedDeck,
  sendDecision,
  switchPov,
  syncCards,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import type { KeywordId } from '../src/generated/KeywordId';
import { clip, hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'table-wording';
const DECK = 'Verify Wording Deck';
const FACE_DOWN_DECK = 'Verify Face-down Deck';
const PAY_DECK = 'Verify Life Payment Deck';

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    DECK,
    [
      '10 Synthetic Maskling',
      '10 Synthetic Counter',
      '10 Synthetic Shuffler',
      '10 Synthetic Shambler',
      '10 Synthetic Reed Kami',
      '5 Synthetic Smother',
      '10 Synthetic Island',
      '10 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    FACE_DOWN_DECK,
    ['20 Synthetic Maskling', '40 Synthetic Forest'].join('\n'),
  );
  await seedDeck(
    request,
    PAY_DECK,
    ['15 Synthetic Grafter', '15 Synthetic Paring', '30 Synthetic Forest'].join('\n'),
  );
});

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

const attackArrows = (page: Page) => page.locator('.combat-arrow.attack');

async function attackWith(page: Page, me: number, names: string[]) {
  await passUntil(page, (view) => view.activePlayer === me && view.step === 'declareAttackers');
  await switchPov(page, me.toString());
  for (const name of names) await tile(page, 'viewer', name).click();
  await page.locator('.pass-btn.combat-btn').click();
}

async function addCreature(
  page: Page,
  seat: number,
  name: string,
  power: number,
  keywords: KeywordId[],
) {
  await sendDecision(
    page,
    { action: 'createTokens', seat, definition: creature(name, power, keywords), qty: '1' },
    true,
  );
}

test('triggers of keywords say what they do', async ({ page }) => {
  const { me } = await startScene(page, DECK, { battlefield: ['shambler'] });
  await addCreature(page, me, 'Verify Marshal', 4, ['haste', 'battleCry', 'melee', 'mentor']);
  await addCreature(page, me, 'Verify Recruit', 2, ['haste', 'training', 'dethrone', 'myriad']);
  await attackWith(page, me, ['Verify Marshal', 'Verify Recruit']);
  await waitForRequest(page, 'orderTriggers');
  await pointerAway(page);
  await shot(page, FEATURE, 'trigger-order', 'The triggers to order say what they do.');
  await page
    .getByRole('dialog')
    .getByRole('button', { name: /confirm/i })
    .click();
  await expect(page.locator('.stk').first()).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'trigger-stack', 'The same triggers on the stack.');
});

test('a creature that was blocked shows no arrow to the player after its blocker died', async ({
  page,
}) => {
  const { me, opp } = await startScene(page, DECK, {});
  await addCreature(page, me, 'Verify Lancer', 3, ['haste', 'firstStrike']);
  await addCreature(page, opp, 'Verify Wall', 3, []);
  await attackWith(page, me, ['Verify Lancer']);
  await passUntil(page, (view) => view.step === 'declareBlockers');
  await switchPov(page, opp.toString());
  await tile(page, 'viewer', 'Verify Wall').click();
  await tile(page, 'other', 'Verify Lancer').click();
  await page.locator('.pass-btn.combat-btn').click();
  await pointerAway(page);
  await shot(page, FEATURE, 'blocked', 'The attacker is blocked.');
  await passUntil(page, (view) => view.step === 'combatDamage');
  await switchPov(page, me.toString());
  await expect(tile(page, 'other', 'Verify Wall')).toHaveCount(0);
  await expect(attackArrows(page)).toHaveCount(0);
  await pointerAway(page);
  await shot(page, FEATURE, 'blocker-died', 'The blocker died and no arrow goes to the player.');
  expect(await life(page, opp)).toContain('20');
});

test('the note about the cost goes away as the card under the pointer turns face up', async ({
  page,
}) => {
  await startScene(page, FACE_DOWN_DECK, {
    hand: ['maskling'],
    battlefield: ['forest', 'forest', 'forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Maskling');
  const face = page.getByRole('dialog', { name: /Choose face/ });
  await face.getByRole('radio', { name: /Face down/ }).click();
  await face
    .getByRole('button', { name: /confirm|choose|cast/i })
    .first()
    .click();
  await autoPay(page);
  await resolveWhatWasCast(page);
  const faceDown = page.locator('.viewer-seat-area .bf-tile.face-down');
  await faceDown.hover();
  await shot(page, FEATURE, 'face-down-hover', 'Hover on the face-down creature.');
  await faceDown.click();
  const maskling = tile(page, 'viewer', 'Synthetic Maskling');
  await expect(maskling).toBeVisible();
  await maskling.hover();
  await shot(page, FEATURE, 'face-up-hover', 'Hover on the same creature, now face up.');
});

test('the log says which spell is countered', async ({ page }) => {
  await startScene(page, DECK, {
    hand: ['counter', 'shuffler'],
    battlefield: ['island', 'island'],
  });
  await clickHandCard(page, 'Synthetic Shuffler');
  await clickHandCard(page, 'Synthetic Counter');
  await waitForRequest(page, 'chooseTargets');
  await pointerAway(page);
  await shot(page, FEATURE, 'counter-target', 'The question asks for a spell.');
  await page.locator('.stk').first().click();
  await autoPay(page);
  await passUntil(page, (view) => view.stack.length === 0);
  await expect(page.getByText('Synthetic Shuffler is countered')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'countered-log', 'The log names the countered spell.');
});

test('a shuffle shows on the table and in the log', async ({ page }) => {
  await startScene(page, DECK, { hand: ['shuffler'] });
  await clickHandCard(page, 'Synthetic Shuffler');
  await passUntilRequest(page, 'arrangeLibraryTop');
  await page.getByRole('dialog').getByRole('button', { name: 'Confirm' }).click();
  await waitForRequest(page, 'chooseOptional');
  await clip(
    page,
    FEATURE,
    'shuffle',
    'The library shuffles.',
    async () => {
      await page.getByRole('dialog').getByRole('button', { name: 'Yes' }).click();
    },
    1200,
    page.locator('.viewer-seat-area .library-zone'),
  );
  await expect(page.getByText('Seat 1 shuffles their library')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'shuffle-log', 'The log says who shuffled.');
});

test('a Phyrexian symbol is paid with life when the player says so', async ({ page }) => {
  const { me } = await startScene(page, PAY_DECK, {
    hand: ['grafter'],
    battlefield: ['forest', 'forest'],
  });
  await clickHandCard(page, 'Synthetic Grafter');
  await waitForRequest(page, 'payMana');
  await pointerAway(page);
  const panel = page.locator('.pass');
  await expect(panel).toContainText('{G/P}{U/P}');
  await shot(page, FEATURE, 'pay-life', 'Each symbol can be paid with life.');
  const green = page.getByRole('button', { name: 'Pay 2 life for {G/P}' });
  await hoverShot(page, FEATURE, 'pay-life-hover', 'Hover on the life payment.', green, panel);
  await green.click();
  await expect(green).toHaveCount(0);
  expect(await life(page, me)).toContain('18');
  await pointerAway(page);
  await shot(page, FEATURE, 'pay-life-paid', 'The symbol is off the cost, for 2 life.');
  await autoPay(page);
  await resolveWhatWasCast(page);
  expect(await life(page, me)).toContain('16');
});

test('a cleaved spell asks without the words in brackets', async ({ page }) => {
  await startScene(page, PAY_DECK, {
    hand: ['paring'],
    battlefield: ['forest', 'forest', 'grafter'],
  });
  await clickHandCard(page, 'Synthetic Paring');
  const ways = page.getByRole('dialog', { name: /Cast Synthetic Paring/ });
  await ways.getByRole('radio', { name: /Cleave/ }).click();
  await ways
    .getByRole('button', { name: /confirm|choose|cast/i })
    .first()
    .click();
  await waitForRequest(page, 'chooseTargets');
  await expect(page.getByLabel('Rules text')).toContainText('Tap target creature.');
  await pointerAway(page);
  await shot(page, FEATURE, 'cleave-target', 'The prompt has only the words of the cleaved spell.');
});

test('a target in the graveyard is named in the order a player reads it', async ({ page }) => {
  const { me } = await startScene(page, DECK, {
    hand: ['smother'],
    battlefield: ['kami'],
    graveyard: ['kami'],
  });
  await clickHandCard(page, 'Synthetic Smother');
  await tile(page, 'viewer', 'Synthetic Reed Kami').click();
  await waitForRequest(page, 'priority');
  await passUntilRequest(page, 'chooseTargets');
  await switchPov(page, me.toString());
  await expect(
    page.getByText(/Spirit card with mana value 3 or less in your graveyard/).first(),
  ).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'soulshift-target', 'The question of soulshift.');
});
