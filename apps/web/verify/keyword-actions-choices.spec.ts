import { expect, test } from '../e2e/fixtures';
import {
  CARD,
  clickHandCard,
  life,
  moveCard,
  passUntilRequest,
  resolveWhatWasCast,
  seatHeader,
  seedDeck,
  startSandboxGame,
  switchPov,
  syncCards,
  takeSeat,
  tile,
  waitForRequest,
} from '../e2e/table_helpers';
import { clip, hoverShot, shot } from './evidence';

const FEATURE = 'keyword-actions-choices';
const VOTE_DECK = 'Verify Vote Deck';
const MANIFEST_DECK = 'Verify Manifest Deck';
const EXPLORE_DECK = 'Verify Explore Deck';
const EXPLORE_LAND_DECK = 'Verify Explore Land Deck';
const CLASH_DECK = 'Verify Clash Deck';
const LEARN_DECK = 'Verify Learn Deck';

test.beforeAll(async ({ request }) => {
  await syncCards(request);
  await seedDeck(request, VOTE_DECK, '20 Synthetic Council\n20 Synthetic Broker');
  await seedDeck(request, MANIFEST_DECK, '20 Synthetic Manifest\n20 Synthetic Squire');
  await seedDeck(request, EXPLORE_DECK, '40 Synthetic Wayfinder');
  await seedDeck(request, EXPLORE_LAND_DECK, '4 Synthetic Wayfinder\n36 Synthetic Forest');
  await seedDeck(request, CLASH_DECK, '10 Synthetic Duel\n30 Synthetic Ogre');
  await seedDeck(
    request,
    LEARN_DECK,
    ['40 Synthetic Seminar', '', 'Sideboard', '1 Synthetic Primer'].join('\n'),
  );
});

test('vote: each player votes in turn, and a player with more votes may stop', async ({ page }) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [VOTE_DECK, VOTE_DECK], {
    needs: [
      [CARD.council, 1],
      [CARD.broker, 1],
    ],
  });
  await moveCard(page, CARD.broker, 'hand', 'battlefield', me);
  await takeSeat(page, me);

  await clickHandCard(page, 'Synthetic Council');
  await passUntilRequest(page, 'chooseVote');
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'vote-first', 'The first voter gets a button for each option.');
  const grace = page.getByRole('button', { name: 'grace' });
  await hoverShot(page, FEATURE, 'vote-option-hover', 'Hover on the grace vote option.', grace);
  await grace.click();

  const again = page.getByRole('button', { name: "Don't vote again" });
  await expect(again).toBeVisible();
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'vote-again', 'The same voter may vote one more time, or stop.');
  await hoverShot(page, FEATURE, 'vote-stop-hover', "Hover on Don't vote again.", again);
  await grace.click();
  await expect(page.getByRole('list', { name: 'Votes cast so far' })).toContainText(
    /grace[\s\S]*grace/,
  );
  await again.click();

  await expect.poll(() => page.evaluate(() => window.__activeRequest?.seat ?? null)).toBe(opp);
  await waitForRequest(page, 'chooseVote');
  await switchPov(page, opp.toString());
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'vote-second', 'The second voter sees the votes cast so far.');
  await page.getByRole('button', { name: 'wrath' }).click();
  await expect(page.getByRole('dialog', { name: /Vote/ })).toBeHidden();
});

test('explore: a nonland card is revealed and stays or goes to the graveyard', async ({ page }) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [EXPLORE_DECK, EXPLORE_DECK]);
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Wayfinder');
  await passUntilRequest(page, 'arrangeLibraryTop');
  const reveal = page.getByRole('status', { name: 'Revealed cards' });
  await expect(reveal).toContainText(`Seat ${(me + 1).toString()} reveals Synthetic Wayfinder`);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'explore-reveal',
    'Explore: the revealed card shows to every player, and its controller chooses where it goes.',
  );
  await switchPov(page, opp.toString());
  await expect(reveal).toBeVisible();
  await shot(
    page,
    FEATURE,
    'explore-reveal-opponent',
    'The opponent sees the revealed card and no dialog.',
  );
  await switchPov(page, me.toString());
  const dialog = page.getByRole('dialog');
  const graveyard = dialog.getByRole('button', { name: /on graveyard|graveyard/i }).first();
  await expect(reveal).toBeHidden({ timeout: 10_000 });
  await hoverShot(
    page,
    FEATURE,
    'explore-graveyard-hover',
    'Hover on the Graveyard button.',
    graveyard,
    dialog,
  );
  await graveyard.click();
  await dialog.getByRole('button', { name: 'Confirm' }).click();
  await expect(tile(page, 'viewer', 'Synthetic Wayfinder')).toContainText('2/3');
});

test('explore: a land goes to the hand with no question', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [EXPLORE_LAND_DECK, EXPLORE_LAND_DECK], {
    needs: [[CARD.wayfinder, 1]],
  });
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Wayfinder');
  await clip(
    page,
    FEATURE,
    'explore-land',
    'Explore reveals a land, the land goes to the hand, and the card fades from the table.',
    async () => {
      await resolveWhatWasCast(page);
      await page.waitForTimeout(4500);
    },
  );
  await expect(tile(page, 'viewer', 'Synthetic Wayfinder')).toContainText('1/2');
});

test('clash: both revealed cards show, and each player keeps or bottoms their own', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [CLASH_DECK, CLASH_DECK], {
    needs: [[CARD.duel, 1]],
  });
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Duel');
  await passUntilRequest(page, 'arrangeLibraryTop');
  const reveal = page.getByRole('status', { name: 'Revealed cards' });
  await expect(reveal.locator('.revealed-card')).toHaveCount(2);
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'clash-reveal',
    'Clash: both revealed cards show side by side with who revealed each.',
  );
  const dialog = page.getByRole('dialog');
  const bottom = dialog.getByRole('button', { name: /bottom/i }).first();
  await hoverShot(page, FEATURE, 'clash-bottom-hover', 'Hover on the Bottom button.', bottom);
  await bottom.click();
  await dialog.getByRole('button', { name: 'Confirm' }).click();
  await expect.poll(() => page.evaluate(() => window.__activeRequest?.seat ?? null)).toBe(opp);
  await switchPov(page, opp.toString());
  await dialog.getByRole('button', { name: 'Confirm' }).click();
  await expect(dialog).toBeHidden();
});

test('clash: with two opponents, the opponent is a click on a seat', async ({ page }) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [CLASH_DECK, CLASH_DECK, CLASH_DECK], {
    needs: [[CARD.duel, 1]],
  });
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Duel');
  await passUntilRequest(page, 'choosePlayer');
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'clash-opponent', 'Clash with two opponents: both seats glow.');
  await hoverShot(
    page,
    FEATURE,
    'clash-opponent-hover',
    'Hover on an opponent to clash with.',
    seatHeader(page, opp).first(),
  );
  await seatHeader(page, opp).first().click();
  await waitForRequest(page, 'arrangeLibraryTop');
});

test('learn: a discard, or else a Lesson from outside the game', async ({ page }) => {
  test.setTimeout(120_000);
  const { me } = await startSandboxGame(page, [LEARN_DECK, LEARN_DECK]);
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Seminar');
  await passUntilRequest(page, 'chooseOptional');
  const dialog = page.getByRole('dialog');
  await expect(dialog).toContainText('Discard a card to draw a card?');
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'learn-discard', 'Learn asks first for the discard and draw.');
  const no = dialog.getByRole('button', { name: 'No' });
  await hoverShot(page, FEATURE, 'learn-no-hover', 'Hover on No.', no);
  await no.click();
  await expect(dialog).toContainText('Lesson');
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'learn-lesson',
    'After No, learn offers a Lesson from outside the game.',
  );
  await dialog.getByRole('button', { name: 'Yes' }).click();
  await expect(page.getByRole('status', { name: 'Revealed cards' })).toContainText(
    'reveals Synthetic Primer',
  );
  await page.mouse.move(5, 5);
  await shot(page, FEATURE, 'learn-reveal', 'The Lesson is revealed and goes to the hand.');
  await clickHandCard(page, 'Synthetic Primer');
  await resolveWhatWasCast(page);
  await expect.poll(() => life(page, me)).toBe('23');
});

test('manifest: shows face down to the opponent and face up info to the controller', async ({
  page,
}) => {
  test.setTimeout(120_000);
  const { me, opp } = await startSandboxGame(page, [MANIFEST_DECK, MANIFEST_DECK], {
    needs: [[CARD.manifest, 1]],
  });
  await takeSeat(page, me);
  await clickHandCard(page, 'Synthetic Manifest');
  await resolveWhatWasCast(page);
  await switchPov(page, me.toString());
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'manifest-controller',
    'A manifested permanent from its controller view, showing the card beneath the face-down shell.',
  );
  await hoverShot(
    page,
    FEATURE,
    'manifest-controller-hover',
    'Hover on the manifested permanent from its controller view shows the hidden card zoom.',
    tile(page, 'viewer', 'Face-down 2/2'),
  );
  await switchPov(page, opp.toString());
  await page.mouse.move(5, 5);
  await shot(
    page,
    FEATURE,
    'manifest-opponent',
    'A manifested permanent shown face down from the opponent view.',
  );
});
