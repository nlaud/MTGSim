import { expect, test } from '@playwright/test';
import type { Locator, Page } from '@playwright/test';
import type { SeatView } from '../src/generated/SeatView';
import {
  CARD,
  clickHandCard,
  countCard,
  currentView,
  moveCard,
  passButton,
  passOnce,
  seedDeck,
  startSandboxGame,
  switchPov,
  syncCards,
  takeScreenshot,
  takeSeat,
} from './table_helpers';

const PILES_DECK = 'M1 Piles Deck';
const PARTY_DECK = 'M1 Party Deck';
const MODES_DECK = 'M1 Modes Deck';
const SECTOR_DECK = 'M1 Sector Deck';

async function sitDown(page: Page, seat: number) {
  await expect(page.locator('.second-bar .phase > .on').first()).toContainText('Main 1', {
    timeout: 10000,
  });
  await takeSeat(page, seat);
}

/**
 * Passes priority for the caster, then looks at the table as the opponent and passes there too
 * if the opponent is asked to, until the opponent's dialog shows.
 */
async function passUntilOpponentChoice(page: Page, opp: number, dialog: Locator) {
  await passOnce(page);
  await switchPov(page, opp.toString());
  await expect(async () => {
    if (!(await dialog.isVisible()) && (await passButton(page).isEnabled())) {
      await passButton(page).click();
    }
    await expect(dialog).toBeVisible({ timeout: 1000 });
  }).toPass({ timeout: 15000 });
}

async function life(page: Page, seat: number): Promise<string | undefined> {
  const view = (await currentView(page)) as SeatView | null;
  return view?.players[seat]?.life;
}

test.describe('M1 table UI: piles, party, modes, and sectors', () => {
  test.beforeAll(async ({ request }) => {
    await syncCards(request);
    await seedDeck(
      request,
      PILES_DECK,
      ['20 Synthetic Fork Rite', '20 Synthetic Cleric'].join('\n'),
    );
    await seedDeck(
      request,
      PARTY_DECK,
      [
        '10 Synthetic Roll Call',
        '10 Synthetic Cleric',
        '10 Synthetic Rogue',
        '10 Synthetic Bard',
      ].join('\n'),
    );
    await seedDeck(
      request,
      MODES_DECK,
      ['20 Synthetic Season', '20 Synthetic Verdict Lamp'].join('\n'),
    );
    await seedDeck(
      request,
      SECTOR_DECK,
      ['20 Synthetic Surveyor', '20 Synthetic Cleric'].join('\n'),
    );
  });

  test('an opponent separates revealed cards into two piles and the caster clicks a pile', async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const { me, opp } = await startSandboxGame(page, [PILES_DECK, PILES_DECK], {
      needs: [CARD.forkRite],
    });
    await sitDown(page, me);

    await clickHandCard(page, 'Synthetic Fork Rite');
    // Opponent separates the three revealed cards by clicking one into Pile 2.
    const separateDialog = page.getByRole('dialog', { name: 'Separate into two piles' });
    await passUntilOpponentChoice(page, opp, separateDialog);
    await separateDialog
      .getByRole('button', { name: /^Move .* to Pile 2$/ })
      .first()
      .click();
    await expect(separateDialog.getByRole('status')).toHaveText('Pile 1: 2, Pile 2: 1');
    await takeScreenshot(page, 'm1-separate-piles.png');
    await separateDialog.getByRole('button', { name: /Confirm piles/ }).click();

    // Caster chooses Pile 2 by clicking it.
    await switchPov(page, me.toString());
    const chooseDialog = page.getByRole('dialog', { name: 'Choose a pile' });
    await expect(chooseDialog).toBeVisible();
    await takeScreenshot(page, 'm1-choose-pile.png');
    const handBefore = await page.locator('.hand .hand-card').count();
    await chooseDialog.getByRole('button', { name: 'Choose Pile 2' }).click();

    await expect(chooseDialog).not.toBeVisible();
    await expect.poll(() => page.locator('.hand .hand-card').count()).toBe(handBefore + 1);
  });

  test('choosing a party clicks creatures on the table and sacrifices the rest', async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [PARTY_DECK, PARTY_DECK], {
      needs: [CARD.rollCall, CARD.cleric, CARD.rogue, CARD.bard],
    });
    await moveCard(page, CARD.cleric, 'hand', 'battlefield', me);
    await moveCard(page, CARD.rogue, 'hand', 'battlefield', me);
    await moveCard(page, CARD.bard, 'hand', 'battlefield', me);
    await sitDown(page, me);

    await clickHandCard(page, 'Synthetic Roll Call');
    await passOnce(page);

    const status = page.locator('.pass-status');
    await expect(status).toHaveText('Choose your party: click creatures to keep (0/4 chosen)', {
      timeout: 10000,
    });

    const clericTile = page.locator('.viewer-seat-area .bf-tile.target-legal', {
      hasText: 'Synthetic Cleric',
    });
    const rogueTile = page.locator('.viewer-seat-area .bf-tile.target-legal', {
      hasText: 'Synthetic Rogue',
    });
    await clericTile.click();
    await rogueTile.click();
    await expect(status).toHaveText('Choose your party: click creatures to keep (2/4 chosen)');
    await expect(clericTile.locator('.badge-picked')).toHaveText('In party');
    await takeScreenshot(page, 'm1-choose-party.png');

    await page.getByRole('button', { name: 'Confirm party' }).click();
    await switchPov(page, 'sandbox');
    await expect.poll(() => countCard(page, 'battlefield', me, CARD.cleric)).toBe(1);
    await expect.poll(() => countCard(page, 'battlefield', me, CARD.rogue)).toBe(1);
    await expect.poll(() => countCard(page, 'graveyard', me, CARD.bard)).toBe(1);
  });

  test('pawprint modes repeat up to budget and an opponent chooses modes for a trigger', async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const { me, opp } = await startSandboxGame(page, [MODES_DECK, MODES_DECK], {
      needs: [CARD.season, CARD.verdictLamp],
    });
    await sitDown(page, me);

    // Repeat a {P} mode twice (2 of 3 pawprints used).
    await clickHandCard(page, 'Synthetic Season');
    const seasonDialog = page.getByRole('dialog', { name: 'Modes: Synthetic Season' });
    await expect(seasonDialog).toBeVisible();
    const gainMode = seasonDialog.getByRole('checkbox', { name: /You gain 2 life/ });
    await gainMode.click();
    await gainMode.click();
    await expect(seasonDialog.getByRole('status')).toHaveText('2 of 3 pawprints used');
    await takeScreenshot(page, 'm1-pawprint-modes.png');
    await seasonDialog.getByRole('button', { name: 'Confirm' }).click();
    await passOnce(page);
    await expect.poll(() => life(page, me), { timeout: 10000 }).toBe('24');

    // Cast Synthetic Verdict Lamp so the opponent chooses the mode of its enters trigger.
    await clickHandCard(page, 'Synthetic Verdict Lamp');
    const oppDialog = page.getByRole('dialog', { name: 'Modes: Synthetic Verdict Lamp' });
    await passUntilOpponentChoice(page, opp, oppDialog);
    await expect(oppDialog.getByText(/Choosing modes for .*'s ability/)).toBeVisible();
    await takeScreenshot(page, 'm1-opponent-modes.png');
    await oppDialog.getByRole('radio', { name: /You gain 3 life/ }).click();
    await oppDialog.getByRole('button', { name: 'Confirm' }).click();

    await switchPov(page, me.toString());
    await passOnce(page);
    await expect.poll(() => life(page, me), { timeout: 10000 }).toBe('27');
  });

  test('space sculptor assigns sector designations by clicking creatures on the table', async ({
    page,
  }) => {
    test.setTimeout(120_000);
    const { me } = await startSandboxGame(page, [SECTOR_DECK, SECTOR_DECK], {
      needs: [CARD.surveyor, CARD.cleric],
    });
    await moveCard(page, CARD.cleric, 'hand', 'battlefield', me);
    await sitDown(page, me);

    await clickHandCard(page, 'Synthetic Surveyor');
    await passOnce(page);

    const status = page.locator('.pass-status');
    await expect(status).toHaveText(
      'Choose sectors: click each creature for Alpha, Beta, or Gamma (0/2 set)',
      { timeout: 10000 },
    );

    const clericTile = page.locator('.viewer-seat-area .bf-tile.target-legal', {
      hasText: 'Synthetic Cleric',
    });
    const surveyorTile = page.locator('.viewer-seat-area .bf-tile.target-legal', {
      hasText: 'Synthetic Surveyor',
    });
    await clericTile.click();
    await surveyorTile.click();
    await surveyorTile.click();
    await expect(clericTile.locator('.badge-picked')).toHaveText('Alpha');
    await expect(surveyorTile.locator('.badge-picked')).toHaveText('Beta');
    await takeScreenshot(page, 'm1-choose-sector.png');

    await page.getByRole('button', { name: 'Confirm sectors' }).click();
    await expect(
      page
        .locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Cleric' })
        .locator('.badge-sector'),
    ).toHaveText('Alpha');
    await expect(
      page
        .locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Surveyor' })
        .locator('.badge-sector'),
    ).toHaveText('Beta');
  });
});
