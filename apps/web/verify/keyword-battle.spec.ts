import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import type { TokenDef } from '../src/generated/TokenDef';
import {
  clickHandCard,
  creature,
  keepEveryHand,
  life,
  passToOwnMain,
  passUntil,
  passUntilRequest,
  resolveStack,
  resolveWhatWasCast,
  seedDeck,
  sendDecision,
  startSeatsGame,
  switchPov,
  syncCards,
  takeSeat,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';
import { pointerAway, startScene } from './scene';

const FEATURE = 'keyword-battle';
const BATTLE_DECK = 'Verify Exploit Deck';
const CIPHER_DECK = 'Verify Cipher Deck';

const ICONS: [string, TokenDef['keywords']][] = [
  ['Verify Growth', ['evolve', 'extort', 'dethrone', 'prowess']],
  ['Verify Host', ['ingest', 'myriad', 'skulk', 'melee', 'menace']],
];

test.describe.configure({ timeout: 180_000 });

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(
    request,
    BATTLE_DECK,
    [
      '10 Synthetic Gravehand',
      '10 Synthetic Tributary',
      '10 Synthetic Upstart',
      '10 Synthetic Veteran',
      '20 Synthetic Forest',
    ].join('\n'),
  );
  await seedDeck(
    request,
    CIPHER_DECK,
    [
      '10 Synthetic Whisper',
      '10 Synthetic Levier',
      '10 Synthetic Legion',
      '15 Synthetic Forest',
      '15 Synthetic Swamp',
    ].join('\n'),
  );
});

const autoPay = (page: Page) => page.getByRole('button', { name: 'Auto pay' }).click();

const status = (page: Page) => page.locator('.pass-status');

async function token(page: Page, seat: number, definition: TokenDef) {
  await sendDecision(page, { action: 'createTokens', seat, definition, qty: '1' }, true);
}

async function attackWith(page: Page, name: string) {
  await passUntil(page, (view) => view.step === 'declareAttackers');
  await waitForRequest(page, 'declareAttackers');
  await tile(page, 'viewer', name).click();
  await page.getByRole('button', { name: 'Attack (1)' }).click();
}

test('the icons of the keywords', async ({ page }) => {
  const { me } = await startScene(page, BATTLE_DECK, {});
  for (const [name, keywords] of ICONS) await token(page, me, creature(name, 2, keywords));
  await expect(tile(page, 'viewer', 'Verify Host')).toBeVisible();
  await pointerAway(page);
  await shot(page, FEATURE, 'icons', 'Each keyword of a permanent has its icon.');
  for (const keyword of ['evolve', 'extort', 'dethrone', 'prowess']) {
    const icon = tile(page, 'viewer', 'Verify Growth').locator(
      `.kw-icon[data-keyword="${keyword}"]`,
    );
    await hoverShot(page, FEATURE, `icon-${keyword}-hover`, `Hover on the ${keyword} icon.`, icon);
  }
});

test('exploit sacrifices a creature that is clicked on the table', async ({ page }) => {
  await startScene(page, BATTLE_DECK, {
    hand: ['gravehand'],
    battlefield: ['forest'],
    creatures: ['Verify Runt'],
  });
  await clickHandCard(page, 'Synthetic Gravehand');
  await autoPay(page);
  await passUntilRequest(page, 'choosePermanent');
  await expect(status(page)).toHaveText(/Exploit: click a creature you control to sacrifice/);
  await pointerAway(page);
  await shot(page, FEATURE, 'exploit', 'Exploit: a creature on the table, or none.');
  const decline = page.getByRole('button', { name: "Don't exploit" });
  await hoverShot(page, FEATURE, 'exploit-decline-hover', 'Hover on declining it.', decline);
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'exploit-hover', 'Hover on the creature.', runt);
  await runt.click();
  await expect(runt).toHaveCount(0);
});

test('tribute asks an opponent, and the creature says what followed', async ({ page }) => {
  const { me, opp } = await startScene(page, BATTLE_DECK, {
    hand: ['tributary'],
    battlefield: ['forest'],
  });
  await clickHandCard(page, 'Synthetic Tributary');
  await autoPay(page);
  await passUntilRequest(page, 'chooseOptional');
  await switchPov(page, opp.toString());
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText(/Tribute/i);
  await pointerAway(page);
  await shot(page, FEATURE, 'tribute', 'The opponent may put the counters on the creature.');
  const no = dialog.getByRole('button', { name: 'No' });
  await hoverShot(page, FEATURE, 'tribute-hover', 'Hover on refusing it.', no);
  await no.click();
  await switchPov(page, me.toString());
  await resolveWhatWasCast(page);
  expect(await life(page, me)).toContain('32');
});

test('renown marks the creature after its first hit', async ({ page }) => {
  const { me } = await startScene(page, BATTLE_DECK, {
    hand: ['upstart'],
    battlefield: ['forest'],
  });
  await clickHandCard(page, 'Synthetic Upstart');
  await autoPay(page);
  await resolveWhatWasCast(page);
  await attackWith(page, 'Synthetic Upstart');
  await passUntil(page, (view) => view.step === 'postCombatMain');
  await switchPov(page, me.toString());
  const upstart = tile(page, 'viewer', 'Synthetic Upstart');
  await expect(upstart).toContainText('4/4');
  await expect(upstart).toContainText('Renowned');
  await pointerAway(page);
  await shot(page, FEATURE, 'renown', 'The renowned creature has its badge and counters.');
  await hoverShot(page, FEATURE, 'renown-hover', 'Hover on the badge.', upstart);
});

test('outlast is a click on the creature', async ({ page }) => {
  const { me } = await startScene(page, BATTLE_DECK, {
    battlefield: ['veteran', 'forest'],
  });
  await passUntil(page, (view) => view.turnNumber === 3 && view.step === 'preCombatMain');
  await switchPov(page, me.toString());
  const veteran = tile(page, 'viewer', 'Synthetic Veteran');
  await veteran.click();
  await autoPay(page);
  await pointerAway(page);
  await shot(page, FEATURE, 'outlast-stack', 'The ability on the stack, the creature is tapped.');
  await resolveStack(page);
  await expect(veteran).toContainText('2/2');
});

test('extort asks for its payment with each spell', async ({ page }) => {
  await startScene(page, CIPHER_DECK, {
    hand: ['whisper'],
    battlefield: ['levier', 'forest', 'swamp'],
  });
  await clickHandCard(page, 'Synthetic Whisper');
  await autoPay(page);
  await passUntilRequest(page, 'payUnless');
  await pointerAway(page);
  await shot(page, FEATURE, 'extort', 'Extort asks for its cost as the trigger resolves.');
  const pay = page.getByRole('button', { name: /^(Yes|Pay)/ });
  await hoverShot(page, FEATURE, 'extort-hover', 'Hover on paying.', pay);
});

test('cipher encodes the card on a creature that casts its copy', async ({ page }) => {
  const { me } = await startScene(page, CIPHER_DECK, {
    hand: ['whisper'],
    battlefield: ['forest'],
    creatures: ['Verify Runt', 'Verify Whelp'],
  });
  await clickHandCard(page, 'Synthetic Whisper');
  await autoPay(page);
  await passUntilRequest(page, 'choosePermanent');
  await expect(status(page)).toHaveText(/click the creature to encode it on, or decline/);
  await pointerAway(page);
  await shot(page, FEATURE, 'cipher', 'The creature to encode on is a click on the table.');
  const decline = page.getByRole('button', { name: "Don't encode" });
  await hoverShot(page, FEATURE, 'cipher-decline-hover', 'Hover on declining it.', decline);
  const runt = tile(page, 'viewer', 'Verify Runt');
  await hoverShot(page, FEATURE, 'cipher-hover', 'Hover on the creature.', runt);
  await runt.click();
  await expect(runt).toContainText('Encoded');
  await pointerAway(page);
  await shot(page, FEATURE, 'cipher-encoded', 'The creature has the badge of the encoded card.');
  await hoverShot(page, FEATURE, 'cipher-encoded-hover', 'Hover on the creature.', runt);
  await attackWith(page, 'Verify Runt');
  await passUntil(page, (view) => view.stack.length > 0);
  await passUntilRequest(page, 'chooseOptional');
  await switchPov(page, me.toString());
  await pointerAway(page);
  await shot(page, FEATURE, 'cipher-copy', 'The combat damage offers a free copy.');
  const cast = page.getByRole('button', { name: /^(Yes|Cast)/ });
  await hoverShot(page, FEATURE, 'cipher-copy-hover', 'Hover on casting it.', cast);
  await cast.click();
  await expect(page.locator('.stack-panel')).toContainText('Synthetic Whisper');
  await pointerAway(page);
  await shot(page, FEATURE, 'cipher-stack', 'The copy is on the stack.');
  await resolveStack(page);
  expect(await life(page, me)).toContain('26');
});

test('myriad attacks the other opponents with copies', async ({ page }) => {
  await startSeatsGame(page, 3, CIPHER_DECK);
  await keepEveryHand(page);
  const me = await page.evaluate(() => window.__currentView?.activePlayer ?? 0);
  await token(page, me, {
    ...creature('Verify Legion', 3),
    abilities: [{ keywordWith: { kind: 'myriad', quality: null, value: null, cost: [] } }],
  });
  await takeSeat(page, me);
  await passToOwnMain(page, me);
  await passUntil(page, (view) => view.step === 'declareAttackers');
  await waitForRequest(page, 'declareAttackers');
  await tile(page, 'viewer', 'Verify Legion').click();
  const defender = page.getByRole('button', { name: /^Seat \d information$/ }).first();
  await pointerAway(page);
  await shot(page, FEATURE, 'myriad-defender', 'The attacker waits for a click on an opponent.');
  await defender.click();
  await page.getByRole('button', { name: 'Attack (1)' }).click();
  await pointerAway(page);
  await shot(page, FEATURE, 'myriad-trigger', 'The attack with a creature that has myriad.');
  await passUntilRequest(page, 'chooseOptional');
  await pointerAway(page);
  await shot(page, FEATURE, 'myriad-ask', 'Myriad asks for the copy at each other opponent.');
  const yes = page.getByRole('button', { name: /^(Yes|Create)/ });
  await hoverShot(page, FEATURE, 'myriad-ask-hover', 'Hover on creating it.', yes);
  await yes.click();
  await expect(page.getByRole('button', { name: /Verify Legion, tapped, attacking/ })).toHaveCount(
    2,
  );
  await pointerAway(page);
  await shot(page, FEATURE, 'myriad-copies', 'The copy attacks the other opponent.');
});
