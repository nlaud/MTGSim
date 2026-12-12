import type { Page } from '@playwright/test';
import { expect, test } from '../e2e/fixtures';
import {
  CARD,
  clickHandCard,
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
} from '../e2e/table_helpers';
import { hoverShot, shot } from './evidence';

const FEATURE = 'table-dialogs';
const COIN_DECK = 'Verify Coin Deck';
const DIE_DECK = 'Verify Die Deck';
const ANTHEM_DECK = 'Verify Anthem Deck';
const LIBRARY_DECK = 'Verify Library Deck';
const TRIGGER_DECK = 'Verify Trigger Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, COIN_DECK, '40 Synthetic Coin Call');
  await seedDeck(request, DIE_DECK, '40 Synthetic Die Cast');
  await seedDeck(request, ANTHEM_DECK, '20 Synthetic Anthem\n20 Synthetic Plains');
  await seedDeck(
    request,
    LIBRARY_DECK,
    '10 Synthetic Squire\n5 Synthetic Spiritcaller\n10 Synthetic Reshelf\n10 Synthetic Crystal\n5 Synthetic Forest',
  );
  await seedDeck(request, TRIGGER_DECK, '20 Synthetic Raider\n20 Synthetic Vanguard');
});

async function sitDown(page: Page, seat: number) {
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, seat);
}

test('a coin to call, and the result everyone sees', async ({ page }) => {
  const { me } = await startSandboxGame(page, [COIN_DECK, COIN_DECK], { needs: [CARD.coinCall] });
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Coin Call');
  await passOnce(page);
  const call = page.getByRole('dialog', { name: 'Call the flip: Synthetic Coin Call' });
  await expect(call).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'coin-call',
    'The caster calls the flip by clicking a side of the coin.',
    call,
  );
  const heads = call.getByRole('button', { name: 'Call heads' });
  await hoverShot(
    page,
    FEATURE,
    'coin-call-hover',
    'The hover state of a side of the coin.',
    heads,
    call,
  );
  await heads.click();
  const result = page.getByRole('status', { name: 'Coin flips and die rolls' });
  await expect(result).toContainText(/flips (heads|tails)/);
  await shot(
    page,
    FEATURE,
    'coin-result',
    'The result of the flip shows on the table for every seat.',
  );
});

test('a die roll and its result', async ({ page }) => {
  const { me } = await startSandboxGame(page, [DIE_DECK, DIE_DECK], { needs: [CARD.dieCast] });
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Die Cast');
  await passOnce(page);
  const result = page.getByRole('status', { name: 'Coin flips and die rolls' });
  await expect(result).toContainText(/rolls a d20: \d+/, { timeout: 10000 });
  await shot(
    page,
    FEATURE,
    'die-result',
    'A die roll shows its result on the table and in the log.',
  );
});

test('the Why inspector of a permanent', async ({ page }) => {
  const { me } = await startSandboxGame(page, [ANTHEM_DECK, ANTHEM_DECK], { needs: [CARD.anthem] });
  await moveCard(page, CARD.anthem, 'hand', 'battlefield', me);
  await makeTokens(page, 'Synthetic Bear', me, '1');
  await switchPov(page, me.toString());
  const bear = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Bear' });
  await expect(bear).toBeVisible({ timeout: 5000 });
  await bear.click({ button: 'right' });
  const why = page.locator('.zoom-wrap').getByRole('button', { name: 'Why?' });
  await expect(why).toBeVisible();
  await shot(
    page,
    FEATURE,
    'zoom-pinned',
    'A right click pins the zoom of a permanent, with its effects and Why?.',
  );
  await hoverShot(
    page,
    FEATURE,
    'why-hover',
    'The hover state of Why?.',
    why,
    page.locator('.zoom-wrap'),
  );
  await why.click();
  const dialog = page.locator('.why-inspector-dialog');
  await expect(dialog).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'why-inspector',
    'The Why inspector: each effect on the permanent, by layer.',
    dialog,
  );
  const tab = dialog.getByRole('tab', { name: /power & toughness/i });
  await hoverShot(
    page,
    FEATURE,
    'why-tab-hover',
    'The hover state of a tab of the inspector.',
    tab,
    dialog,
  );
  // Each effect names the characteristic it changes in plain words.
  await expect(dialog.locator('.col-char').first()).not.toHaveText(/Pt7|Modify/);
  await expect(dialog).toContainText('Power and toughness');
  await tab.click();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'why-tab', 'The power and toughness tab.', dialog);
  // The arrow keys move between the tabs.
  await tab.focus();
  await page.keyboard.press('ArrowRight');
  const types = dialog.getByRole('tab', { name: 'Types' });
  await expect(types).toHaveAttribute('aria-selected', 'true');
  await expect(types).toBeFocused();
  await shot(
    page,
    FEATURE,
    'why-tab-keys',
    'ArrowRight moves to the next tab, Types, and selects it.',
    dialog,
  );
});

test('a card to pick from the graveyard, and cards to put on the library in order', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [LIBRARY_DECK, LIBRARY_DECK], {
    needs: [CARD.squire, CARD.spiritcaller, CARD.reshelf],
  });
  await moveCard(page, CARD.squire, 'hand', 'graveyard', me);
  await moveCard(page, CARD.spiritcaller, 'hand', 'graveyard', me);
  await sitDown(page, me);
  await clickHandCard(page, 'Synthetic Reshelf');
  const targets = page.locator('.card-target-dialog');
  await expect(targets).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'card-target',
    'A target in a hidden or far zone is picked from a list of cards.',
    targets,
  );
  for (const name of ['Synthetic Squire', 'Synthetic Spiritcaller']) {
    await expect(targets).toBeVisible({ timeout: 10000 });
    await targets.getByRole('radio', { name: new RegExp(name) }).click();
    await targets.getByRole('button', { name: /^Choose/ }).click();
  }
  const dialog = page.locator('.library-order-dialog');
  await passOnce(page);
  await sendDecision(page, { action: 'passPriority' }, true);
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'library-order',
    'Cards put on the library together are put in order by clicking them.',
    dialog,
  );
});

test('two triggers at once are put in order', async ({ page }) => {
  test.setTimeout(150_000);
  const { me } = await startSandboxGame(page, [TRIGGER_DECK, TRIGGER_DECK], {
    needs: [CARD.raider, CARD.vanguard],
  });
  await moveCard(page, CARD.raider, 'hand', 'battlefield', me);
  await moveCard(page, CARD.vanguard, 'hand', 'battlefield', me);
  await takeSeat(page, me);
  await passUntil(
    page,
    (view) => view.turnNumber >= 3 && view.activePlayer === me && view.step === 'preCombatMain',
  );
  await passUntil(page, (view) => view.step === 'declareAttackers');
  await switchPov(page, me.toString());
  await page.locator('.bf-tile', { hasText: 'Synthetic Raider' }).first().click();
  await page.locator('.bf-tile', { hasText: 'Synthetic Vanguard' }).first().click();
  const combat = page.locator('.pass-btn.combat-btn');
  await expect(combat).toContainText('Attack (2)');
  await combat.click();
  const dialog = page.locator('.trigger-order-dialog');
  await expect(dialog).toBeVisible({ timeout: 10000 });
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'trigger-order',
    'Two triggers at once: their controller puts them in order.',
    dialog,
  );
});
