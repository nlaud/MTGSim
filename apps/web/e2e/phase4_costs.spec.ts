import { expect, test } from '@playwright/test';
import type { Page } from '@playwright/test';
import {
  CARD,
  clickHandCard,
  countCard,
  currentView,
  makeTokens,
  moveCard,
  passButton,
  passOnce,
  passUntil,
  seedDeck,
  startSandboxGame,
  switchPov,
  syncCards,
  takeScreenshot,
  takeSeat,
  tile,
} from './table_helpers';
import type { SeatView } from '../src/generated/SeatView';
import { openHand } from './hand';

const MODES_DECK = 'UI2 Modes Deck';
const KICKED_DECK = 'UI2 Kicked Modes Deck';
const X_DECK = 'UI2 X Deck';
const FLASHBACK_DECK = 'UI2 Flashback Deck';
const SACRIFICE_DECK = 'UI2 Sacrifice Deck';
const CONTROL_DECK = 'UI2 Control Deck';
const PURGE_DECK = 'UI2 Purge Deck';
const RECALL_DECK = 'UI3 Recall Deck';
const TWIN_DECK = 'UI3 Twin Deck';

/** Waits for Main 1 of the first turn, then gives a seat every priority. */
async function sitDown(page: Page, seat: number) {
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, seat);
}

async function life(page: Page, seat: number): Promise<string | undefined> {
  const view = (await currentView(page)) as SeatView | null;
  return view?.players[seat]?.life;
}

test.describe('Phase 4 table: modes, X, costs, control and per-opponent targets', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(request, MODES_DECK, ['20 Synthetic Charm', '20 Synthetic Duet'].join('\n'));
    await seedDeck(
      request,
      KICKED_DECK,
      ['20 Synthetic Inscription', '20 Synthetic Charm'].join('\n'),
    );
    await seedDeck(request, X_DECK, ['20 Synthetic Surge', '20 Synthetic Forest'].join('\n'));
    await seedDeck(
      request,
      FLASHBACK_DECK,
      ['20 Synthetic Flare', '20 Synthetic Mountain'].join('\n'),
    );
    await seedDeck(
      request,
      SACRIFICE_DECK,
      ['20 Synthetic Altar', '20 Synthetic Squire'].join('\n'),
    );
    await seedDeck(
      request,
      CONTROL_DECK,
      ['20 Synthetic Seizure', '20 Synthetic Squire'].join('\n'),
    );
    await seedDeck(request, PURGE_DECK, ['20 Synthetic Purge', '20 Synthetic Squire'].join('\n'));
    await seedDeck(
      request,
      RECALL_DECK,
      ['14 Synthetic Recall', '13 Synthetic Forest', '13 Synthetic Halo'].join('\n'),
    );
    await seedDeck(request, TWIN_DECK, ['20 Synthetic Twin', '20 Synthetic Halo'].join('\n'));
  });

  test('a kicked spell can choose any number of modes', async ({ page }) => {
    const { me } = await startSandboxGame(page, [KICKED_DECK, KICKED_DECK], {
      needs: [CARD.inscription],
    });
    await sitDown(page, me);

    // Kicked: any number of modes (the Charm test above covers an unkicked one).
    await clickHandCard(page, 'Synthetic Inscription');
    const face = page.getByRole('dialog', { name: /Choose face/i });
    await expect(face).toBeVisible();
    await face.getByRole('radio', { name: 'Synthetic Inscription (Kicked)' }).click();
    await face.getByRole('button', { name: 'Confirm' }).click();

    const dialog = page.getByRole('dialog', { name: 'Modes: Synthetic Inscription' });
    await expect(dialog.getByText('Choose any number', { exact: true })).toBeVisible();
    await dialog.getByRole('checkbox', { name: /Draw a card/ }).click();
    await dialog.getByRole('checkbox', { name: /gain 3 life/ }).click();
    await takeScreenshot(page, 'phase4-modes-kicked-any-number.png');
    await dialog.getByRole('button', { name: 'Confirm' }).click();
    await expect(
      page.locator('.stack-panel .stk', { hasText: 'Synthetic Inscription' }).locator('.stk-note'),
    ).toHaveText(['Modes 1, 2', 'Kicked']);
    await passOnce(page);
    await expect.poll(() => life(page, me), { timeout: 10000 }).toBe('23');
  });

  test('a modal spell asks for one mode, or for two of three', async ({ page }) => {
    const { me, opp } = await startSandboxGame(page, [MODES_DECK, MODES_DECK], {
      needs: [CARD.charm, CARD.duet],
    });
    await sitDown(page, me);

    // Choose one: the dialog names the rule and cannot confirm before a mode is picked.
    await clickHandCard(page, 'Synthetic Charm');
    const dialog = page.getByRole('dialog', { name: 'Modes: Synthetic Charm' });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByText('Choose one', { exact: true })).toBeVisible();
    const confirm = dialog.getByRole('button', { name: 'Confirm' });
    await expect(confirm).toBeDisabled();
    await dialog.getByRole('radio', { name: /gain 3 life/ }).click();
    await takeScreenshot(page, 'phase4-modes-choose-one.png');
    await expect(confirm).toBeEnabled();
    await confirm.click();
    const stackEntry = page.locator('.stack-panel .stk', { hasText: 'Synthetic Charm' });
    await expect(stackEntry.locator('.stk-note')).toHaveText('Mode 2');
    await passOnce(page);
    await expect.poll(() => life(page, me), { timeout: 10000 }).toBe('23');

    // Choose two: a third pick is refused, and the second mode has a target.
    await clickHandCard(page, 'Synthetic Duet');
    const duet = page.getByRole('dialog', { name: 'Modes: Synthetic Duet' });
    await expect(duet.getByText('Choose two', { exact: true })).toBeVisible();
    await duet.getByRole('checkbox', { name: /deals 1 damage/ }).click();
    await duet.getByRole('checkbox', { name: /Draw a card/ }).click();
    await expect(duet.getByRole('checkbox', { name: /gain 3 life/ })).toBeDisabled();
    await takeScreenshot(page, 'phase4-modes-choose-two.png');
    await page.keyboard.press('Space');
    await expect(page.locator('.pass-status')).toHaveText(/Choose target: any target/);
    // The prompt shows the text of the modes chosen, as the stack does.
    const asks = page.getByLabel('Rules text');
    await expect(asks).toContainText('Synthetic Duet');
    await expect(asks).toContainText('Draw a card.');
    await expect(asks).toContainText('Synthetic Duet deals 1 damage to any target.');
    await takeScreenshot(page, 'target-text-modes.png');
    await page.locator('.other-seats .who.target-legal').click();
    await expect(
      page.locator('.stack-panel .stk', { hasText: 'Synthetic Duet' }).locator('.stk-note'),
    ).toHaveText('Modes 1, 3');
    await passOnce(page);
    await expect.poll(() => life(page, opp), { timeout: 10000 }).toBe('19');
  });

  test('an X spell asks for X as a very large number and pays it', async ({ page }) => {
    const { me } = await startSandboxGame(page, [X_DECK, X_DECK], {
      needs: [CARD.surge, [CARD.forest, 2]],
    });
    await moveCard(page, CARD.forest, 'hand', 'battlefield', me, '2');
    await sitDown(page, me);

    await clickHandCard(page, 'Synthetic Surge');
    const dialog = page.getByRole('dialog', { name: 'Choose X: Synthetic Surge' });
    await expect(dialog).toBeVisible();
    await expect(dialog.getByLabel('Rules text')).toHaveText('Synthetic SurgeYou gain 3 life.');
    const input = dialog.getByLabel('X', { exact: true });
    await input.fill('123456789012345678901234567890');
    await expect(dialog.getByRole('status')).toHaveText(
      'X = 123,456,789,012,345,678,901,234,567,890',
    );
    await expect(dialog.getByRole('button', { name: 'Confirm' })).toBeEnabled();
    await takeScreenshot(page, 'phase4-x-large.png');
    await input.fill('12x');
    await expect(dialog.getByRole('button', { name: 'Confirm' })).toBeDisabled();
    await input.fill('1');
    await dialog.getByRole('button', { name: 'Confirm' }).click();

    // The cost is {1}{G} for X = 1: the two Forests pay it.
    await page.getByRole('button', { name: 'Auto pay' }).click();
    const stackEntry = page.locator('.stack-panel .stk', { hasText: 'Synthetic Surge' });
    await expect(stackEntry.locator('.stk-note')).toHaveText('X = 1');
    await takeScreenshot(page, 'phase4-x-on-stack.png');
    await passOnce(page);
    await expect.poll(() => life(page, me), { timeout: 10000 }).toBe('23');
  });

  test('flashback casts a card from the graveyard, from the second hand', async ({ page }) => {
    const { me, opp } = await startSandboxGame(page, [FLASHBACK_DECK, FLASHBACK_DECK], {
      needs: [CARD.flare, [CARD.mountain, 3]],
    });
    await moveCard(page, CARD.mountain, 'hand', 'battlefield', me, '2');
    await sitDown(page, me);

    await clickHandCard(page, 'Synthetic Flare');
    await expect(page.locator('.pass-status')).toHaveText(/Choose target: any target/);
    await expect(page.getByLabel('Rules text')).toHaveText(
      'Synthetic FlareSynthetic Flare deals 2 damage to any target.',
    );
    await takeScreenshot(page, 'target-text-spell.png');
    await page.locator('.other-seats .who.target-legal').click();
    await page.getByRole('button', { name: 'Auto pay' }).click();
    await passOnce(page);
    await expect.poll(() => life(page, opp), { timeout: 10000 }).toBe('18');

    // The spell is in the graveyard, and the second hand next to the hand shows it. One
    // Mountain is not the flashback cost, so a click says why it cannot be cast yet.
    const secondHand = page.getByRole('list', { name: 'Cards you can cast from other zones' });
    const flare = secondHand.getByRole('button', { name: /^Synthetic Flare, in Graveyard/ });
    await expect(flare).toBeVisible();
    await expect(flare).not.toHaveClass(/castable/);
    await openHand(page, 'second');
    await flare.click();
    await expect(page.locator('.outside-hand .hand-note')).toHaveText('Not enough mana');
    await takeScreenshot(page, 'phase4-flashback-second-hand-blocked.png');

    // With a third Mountain it can be cast from there.
    await switchPov(page, 'sandbox');
    await moveCard(page, CARD.mountain, 'hand', 'battlefield', me);
    await takeSeat(page, me);
    await expect(flare).toHaveClass(/castable/);
    await openHand(page, 'second');
    await takeScreenshot(page, 'phase4-flashback-second-hand.png');
    await flare.click();
    await page.locator('.other-seats .who.target-legal').click();
    await page.getByRole('button', { name: 'Auto pay' }).click();
    const stackEntry = page.locator('.stack-panel .stk', { hasText: 'Synthetic Flare' });
    await expect(stackEntry.locator('.stk-note')).toHaveText('Flashback');
    await passOnce(page);
    await expect.poll(() => life(page, opp), { timeout: 10000 }).toBe('16');
    // Flashback exiles the card instead of putting it back in the graveyard, and the second
    // hand is gone with it.
    await expect(page.locator('.viewer-seat-area .graveyard-zone')).toContainText('Graveyard 0');
    await expect(page.locator('.outside-hand')).toHaveCount(0);
  });

  test('a sacrifice cost takes a quantity from a pile', async ({ page }) => {
    const { me } = await startSandboxGame(page, [SACRIFICE_DECK, SACRIFICE_DECK], {
      needs: [CARD.altar],
    });
    await makeTokens(page, 'Synthetic Squire', me, '5');
    await sitDown(page, me);

    await clickHandCard(page, 'Synthetic Altar');
    // The creatures that can be sacrificed glow on the table; the player clicks them.
    const status = page.locator('.pass-status');
    await expect(status).toHaveText('Sacrifice 1: creature (0/1 chosen)');
    await expect(page.getByLabel('Rules text')).toHaveText('Synthetic AltarDraw two cards.');
    const confirm = page.getByRole('button', { name: 'Sacrifice', exact: true });
    await expect(confirm).toBeDisabled();
    const squires = tile(page, 'viewer', 'Synthetic Squire');
    await expect(squires).toHaveClass(/target-legal/);
    // A pile asks how many of it, starting with what the cost still needs.
    await squires.click();
    const howMany = page.getByRole('dialog', { name: 'Sacrifice Synthetic Squire' });
    await expect(howMany.getByLabel('How many Synthetic Squire')).toHaveValue('1');
    await takeScreenshot(page, 'phase4-sacrifice-pile.png');
    await howMany.getByRole('button', { name: 'Sacrifice 1' }).click();
    await expect(status).toHaveText('Sacrifice 1: creature (1/1 chosen)');
    await expect(squires.locator('.badge-picked')).toHaveText('1 chosen');
    await expect(squires).toHaveClass(/picked/);
    await takeScreenshot(page, 'phase4-sacrifice-picked.png');
    await confirm.click();
    await passOnce(page);
    await expect(tile(page, 'viewer', 'Synthetic Squire')).toHaveAttribute('data-qty', '4', {
      timeout: 10000,
    });
  });

  test('gaining control moves a creature to the new controller', async ({ page }) => {
    const { me, opp } = await startSandboxGame(page, [CONTROL_DECK, CONTROL_DECK], {
      needs: [CARD.seizure],
      otherNeeds: [CARD.squire],
    });
    await moveCard(page, CARD.squire, 'hand', 'battlefield', opp);
    await sitDown(page, me);
    await expect(tile(page, 'other', 'Synthetic Squire')).toBeVisible();

    await clickHandCard(page, 'Synthetic Seizure');
    await expect(page.locator('.pass-status')).toHaveText(/Choose target: a creature/);
    await tile(page, 'other', 'Synthetic Squire').click();
    await passOnce(page);

    // The creature moves to this player's side, and says who owns it.
    const stolen = tile(page, 'viewer', 'Synthetic Squire');
    await expect(stolen).toBeVisible({ timeout: 10000 });
    await expect(stolen.locator('.badge-control')).toHaveText(`Of S${(opp + 1).toString()}`);
    await expect(
      page.locator('.other-seats .bf-tile', { hasText: 'Synthetic Squire' }),
    ).toHaveCount(0);
    await takeScreenshot(page, 'phase4-gain-control.png');
  });

  test('a spell with a target for each opponent asks for one per opponent', async ({ page }) => {
    const { me, opp, third } = await startSandboxGame(page, [PURGE_DECK, PURGE_DECK, PURGE_DECK], {
      needs: [CARD.purge],
      otherNeeds: [CARD.squire],
      thirdNeeds: [CARD.squire],
    });
    await moveCard(page, CARD.squire, 'hand', 'battlefield', opp);
    await moveCard(page, CARD.squire, 'hand', 'battlefield', third);
    await sitDown(page, me);

    await clickHandCard(page, 'Synthetic Purge');
    const seat = (index: number) => page.locator(`.seat[data-seat="${index.toString()}"]`);
    await expect(page.locator('.pass-status')).toHaveText(
      `Choose target (1/2): a creature controlled by Seat ${(opp + 1).toString()}`,
    );
    // Only the creature of that opponent can be picked for the first target.
    await expect(seat(opp).locator('.bf-tile.target-legal')).toHaveCount(1);
    await expect(seat(third).locator('.bf-tile.target-legal')).toHaveCount(0);
    await takeScreenshot(page, 'phase4-per-opponent-first.png');
    await seat(opp).locator('.bf-tile').click();
    await expect(page.locator('.pass-status')).toHaveText(
      `Choose target (2/2): a creature controlled by Seat ${(third + 1).toString()}`,
    );
    await expect(seat(third).locator('.bf-tile.target-legal')).toHaveCount(1);
    await takeScreenshot(page, 'phase4-per-opponent-second.png');
    await seat(third).locator('.bf-tile').click();
    await passOnce(page);
    await expect(seat(opp).locator('.bf-tile')).toHaveCount(0, { timeout: 10000 });
    await expect(seat(third).locator('.bf-tile')).toHaveCount(0);
  });
  test('a copy of a modal spell changes only the target that has a new choice', async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const { me, opp } = await startSandboxGame(page, [RECALL_DECK, TWIN_DECK], {
      needs: [CARD.recall, CARD.forest, CARD.halo],
      otherNeeds: [CARD.twin, CARD.halo],
    });
    // Seat `me` has a land card and an enchantment card in its graveyard. Seat `opp` has
    // only an enchantment card in its graveyard, so a copy it makes has a new choice for the
    // enchantment mode but none for the land mode.
    await moveCard(page, CARD.forest, 'hand', 'graveyard', me);
    await moveCard(page, CARD.halo, 'hand', 'graveyard', me);
    await moveCard(page, CARD.halo, 'hand', 'graveyard', opp);
    await sitDown(page, me);

    await clickHandCard(page, 'Synthetic Recall');
    const modes = page.getByRole('dialog', { name: 'Modes: Synthetic Recall' });
    await modes.getByRole('checkbox', { name: /land card/ }).click();
    await modes.getByRole('checkbox', { name: /enchantment card/ }).click();
    await modes.getByRole('button', { name: 'Confirm' }).click();

    const targets = page.getByRole('dialog', { name: 'Choose a target' });
    await expect(targets).toContainText('Choose target (1/2): a land card in your graveyard');
    await targets.getByRole('radio', { name: 'Synthetic Forest' }).click();
    await targets.getByRole('button', { name: /^Choose/ }).click();
    await expect(targets).toContainText(
      'Choose target (2/2): an enchantment card in your graveyard',
    );
    await targets.getByRole('radio', { name: 'Synthetic Halo' }).click();
    await targets.getByRole('button', { name: /^Choose/ }).click();
    await expect(
      page.locator('.stack-panel .stk', { hasText: 'Synthetic Recall' }).locator('.stk-note'),
    ).toHaveText('Modes 1, 2');

    // The other seat answers with a copy of it.
    await passOnce(page);
    await takeSeat(page, opp);
    await clickHandCard(page, 'Synthetic Twin');
    await expect(page.locator('.pass-status')).toHaveText(
      'Choose target: an instant or sorcery spell',
    );
    await expect(page.getByLabel('Rules text')).toContainText(
      'Copy target instant or sorcery spell. You may choose new targets for the copy.',
    );
    await page.locator('.stack-panel .stk.target-legal').click();
    await passOnce(page);

    // Both modes keep their modes. The land mode has no new choice, so it is not asked: the
    // enchantment mode lists the new choice and the current target, and Cancel is not offered.
    const copyTargets = page.getByRole('dialog', { name: 'Choose a target' });
    for (let i = 0; i < 30 && !(await copyTargets.isVisible()); i++) {
      if ((await passButton(page).count()) > 0 && (await passButton(page).isEnabled())) {
        await passButton(page).click();
      }
      await page.waitForTimeout(150);
    }
    await expect(copyTargets).toContainText(
      'Choose a new target for Synthetic Recall (2/2): an enchantment card in your graveyard',
    );
    await expect(copyTargets.getByRole('radio')).toHaveCount(2);
    await expect(copyTargets.getByRole('radio', { name: /current target/ })).toHaveCount(1);
    await expect(page.getByRole('button', { name: 'Cancel' })).toHaveCount(0);
    await takeScreenshot(page, 'phase4-copy-new-targets.png');
    await copyTargets
      .getByRole('radio', { name: /^Synthetic Halo\s+in Seat \d's graveyard$/ })
      .click();
    await copyTargets.getByRole('button', { name: /^Choose/ }).click();

    // The copy returns the new enchantment to its controller. The original does the rest.
    await expect(page.locator('.stack-panel .stk', { hasText: 'Synthetic Recall' })).toHaveCount(2);
    await passUntil(page, (view) => view.stack.length === 0);
    await switchPov(page, 'sandbox');
    expect(await countCard(page, 'hand', opp, CARD.halo)).toBeGreaterThanOrEqual(1);
    expect(await countCard(page, 'graveyard', me, CARD.forest)).toBe(0);
  });
});
