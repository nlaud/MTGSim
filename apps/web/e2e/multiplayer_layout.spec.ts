import { expect, test } from './fixtures';
import {
  createTokens,
  currentView,
  keepEveryHand,
  seeDecidingSeat,
  passButton,
  opponentSeats,
  povSelect,
  seatHeader,
  seedDeck,
  startSeatsGame,
  switchPov,
  takeTargetScreenshot,
  viewerSeat,
} from './table_helpers';

const DECK = 'Multiplayer Test Deck';
const VIEWPORTS = [
  { name: '1280x800', width: 1280, height: 800 },
  { name: '1920x1080', width: 1920, height: 1080 },
] as const;

test.describe('3-seat and 4-seat multiplayer table layout', () => {
  test.beforeAll(async ({ request }) => {
    await request.post('/api/cards/update');
    for (let i = 0; i < 100; i++) {
      await new Promise((r) => setTimeout(r, 500));
      const res = await request.get('/api/cards/status');
      const s = (await res.json()) as { state: string };
      if (s.state === 'ready') break;
    }
    await seedDeck(request, DECK, '40 Synthetic Plains');
  });

  test('the deciding seat outline goes straight to the next seat that stops, through auto pass', async ({
    page,
  }) => {
    await page.setViewportSize({ width: 1280, height: 800 });
    await startSeatsGame(page, 4, DECK);
    await keepEveryHand(page);

    // The starting player stops in their first main phase, with a land to play.
    await expect
      .poll(async () => (await currentView(page))?.step, { timeout: 15000 })
      .toBe('preCombatMain');
    const active = (await currentView(page))?.activePlayer ?? 0;
    await expect(page.locator('.seat-header.must-decide')).toHaveCount(1);
    await expect(seatHeader(page, active)).toHaveClass(/must-decide/);

    // Record every seat that shows the deciding outline from now on, in every frame.
    await page.evaluate(() => {
      const seen = new Set<string>();
      (window as unknown as { decidingSeats: Set<string> }).decidingSeats = seen;
      const record = () => {
        for (const el of document.querySelectorAll('.seat-header.must-decide')) {
          seen.add(el.closest<HTMLElement>('.seat')?.dataset.seat ?? '?');
        }
      };
      new MutationObserver(record).observe(document.body, {
        subtree: true,
        attributes: true,
        attributeFilter: ['class'],
        childList: true,
      });
    });

    // The other seats have nothing to do, so auto pass passes for them until the active player
    // stops again in their second main phase. The outline never visits a seat that auto passes.
    await passButton(page).click();
    await expect
      .poll(async () => (await currentView(page))?.step, { timeout: 15000 })
      .toBe('postCombatMain');
    await expect(seatHeader(page, active)).toHaveClass(/must-decide/);
    const seats = await page.evaluate(() => [
      ...(window as unknown as { decidingSeats: Set<string> }).decidingSeats,
    ]);
    expect(seats).toEqual([active.toString()]);
  });

  for (const vp of VIEWPORTS) {
    test(`3 seats at ${vp.name}: top row seats side by side in turn order, viewer at bottom`, async ({
      page,
    }) => {
      await page.setViewportSize({ width: vp.width, height: vp.height });
      await startSeatsGame(page, 3, DECK);
      await keepEveryHand(page);
      await seeDecidingSeat(page);
      await switchPov(page, '0');

      // Verify no horizontal or vertical page scroll
      const scrolls = await page.evaluate(
        () =>
          document.documentElement.scrollHeight > document.documentElement.clientHeight ||
          document.documentElement.scrollWidth > document.documentElement.clientWidth,
      );
      expect(scrolls).toBe(false);

      // 3 seats: 2 in top row, 1 in viewer area
      await expect(opponentSeats(page)).toHaveCount(2);
      await expect(viewerSeat(page)).toHaveCount(1);

      // Viewer is Seat 1 (index 0). Top row has Seat 2 (index 1) and Seat 3 (index 2)
      await expect(viewerSeat(page).locator('.who b')).toHaveText('Seat 1');
      await expect(opponentSeats(page).nth(0).locator('.who b')).toHaveText('Seat 2');
      await expect(opponentSeats(page).nth(1).locator('.who b')).toHaveText('Seat 3');

      // Check bounding boxes: top row seats sit side by side above viewer
      const box1 = await opponentSeats(page).nth(0).boundingBox();
      const box2 = await opponentSeats(page).nth(1).boundingBox();
      const boxViewer = await viewerSeat(page).boundingBox();

      expect(box1).not.toBeNull();
      expect(box2).not.toBeNull();
      expect(boxViewer).not.toBeNull();
      if (!box1 || !box2 || !boxViewer) {
        throw new Error('Seat boxes must not be null');
      }

      // Side by side: Seat 2 is left of Seat 3
      expect(box1.x + box1.width).toBeLessThanOrEqual(box2.x + 2);
      // Roughly equal Y and height
      expect(Math.abs(box1.y - box2.y)).toBeLessThan(5);
      // Viewer is below both top seats
      expect(boxViewer.y).toBeGreaterThanOrEqual(box1.y + box1.height - 5);
      // Viewer spans across the field
      expect(boxViewer.width).toBeGreaterThan(box1.width * 1.5);

      await takeTargetScreenshot(page, `table-3seat-${vp.name}.png`);
    });

    test(`4 seats at ${vp.name}: 3 opponents side by side, POV rotation, attack aiming at headers`, async ({
      page,
    }) => {
      test.setTimeout(60000);
      await page.setViewportSize({ width: vp.width, height: vp.height });
      await startSeatsGame(page, 4, DECK);
      await keepEveryHand(page);
      await seeDecidingSeat(page);
      await switchPov(page, '0');

      // 4 seats: 3 in top row, 1 in viewer area
      await expect(opponentSeats(page)).toHaveCount(3);
      await expect(viewerSeat(page)).toHaveCount(1);

      // When viewer is Seat 1 (index 0): top row from left to right is Seat 2, Seat 3, Seat 4
      await expect(viewerSeat(page).locator('.who b')).toHaveText('Seat 1');
      await expect(opponentSeats(page).nth(0).locator('.who b')).toHaveText('Seat 2');
      await expect(opponentSeats(page).nth(1).locator('.who b')).toHaveText('Seat 3');
      await expect(opponentSeats(page).nth(2).locator('.who b')).toHaveText('Seat 4');

      // Check bounding boxes: all 3 opponent seats sit side by side from left to right
      const opp0 = await opponentSeats(page).nth(0).boundingBox();
      const opp1 = await opponentSeats(page).nth(1).boundingBox();
      const opp2 = await opponentSeats(page).nth(2).boundingBox();
      const viewerBox = await viewerSeat(page).boundingBox();

      expect(opp0).not.toBeNull();
      expect(opp1).not.toBeNull();
      expect(opp2).not.toBeNull();
      expect(viewerBox).not.toBeNull();
      if (!opp0 || !opp1 || !opp2 || !viewerBox) {
        throw new Error('Opponent seat boxes must not be null');
      }

      // Top row left-to-right order: opp0 < opp1 < opp2
      expect(opp0.x + opp0.width).toBeLessThanOrEqual(opp1.x + 2);
      expect(opp1.x + opp1.width).toBeLessThanOrEqual(opp2.x + 2);

      // All top row seats are vertically aligned above viewer
      expect(Math.abs(opp0.y - opp1.y)).toBeLessThan(5);
      expect(Math.abs(opp1.y - opp2.y)).toBeLessThan(5);
      expect(viewerBox.y).toBeGreaterThanOrEqual(opp0.y + opp0.height - 5);

      await takeTargetScreenshot(page, `table-4seat-${vp.name}.png`);

      // Test POV rotation: switch to Seat 3 (index 2)
      // Top row in turn order must be: Seat 4 (index 3), Seat 1 (index 0), Seat 2 (index 1)
      await switchPov(page, '2');
      await expect(viewerSeat(page).locator('.who b')).toHaveText('Seat 3');
      await expect(opponentSeats(page).nth(0).locator('.who b')).toHaveText('Seat 4');
      await expect(opponentSeats(page).nth(1).locator('.who b')).toHaveText('Seat 1');
      await expect(opponentSeats(page).nth(2).locator('.who b')).toHaveText('Seat 2');

      await takeTargetScreenshot(page, `table-4seat-pov3-${vp.name}.png`);

      // Find who is active on turn 1
      const activeSeat = await page.evaluate(() => {
        const view = (window as unknown as { __currentView?: { activePlayer?: number } })
          .__currentView;
        return view?.activePlayer ?? 0;
      });

      // Set up tokens in sandbox for the active player to test declare attackers flow
      await povSelect(page).selectOption('sandbox');
      await createTokens(page, {
        name: 'Synthetic Ogre',
        seat: activeSeat.toString(),
        qty: '1',
        creature: true,
        power: '3',
        toughness: '3',
      });
      await createTokens(page, {
        name: 'Synthetic Bear',
        seat: activeSeat.toString(),
        qty: '1',
        creature: true,
        power: '2',
        toughness: '2',
      });
      await povSelect(page).selectOption(activeSeat.toString());
      await page.waitForFunction(() => !document.documentElement.className.includes('vt-'));

      // Advance priority to Declare Attackers step
      const noAttackers = page.getByRole('button', { name: 'No attackers' });
      for (let i = 0; i < 60; i++) {
        if (await noAttackers.isVisible()) break;
        const viewSeat = page.locator('.pass-switch');
        if ((await viewSeat.count()) > 0 && (await viewSeat.isVisible())) {
          await viewSeat.click({ timeout: 1500 }).catch(() => undefined);
          await page.waitForTimeout(100);
          continue;
        }
        const pass = page.getByRole('button', { name: 'Pass priority' });
        if ((await pass.count()) > 0 && (await pass.isVisible())) {
          await pass.click({ timeout: 1500 }).catch(() => undefined);
          await page.waitForTimeout(100);
          continue;
        }
        await page.waitForTimeout(150);
      }
      await expect(noAttackers).toBeVisible({ timeout: 10000 });
      await switchPov(page, activeSeat.toString());

      // In declare attackers:
      // Clicking a creature enters aiming mode: legal opponent seat headers get danger outline
      const ogre = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Ogre' });
      await ogre.click();

      // All 3 opponent seat headers get attack-target danger outline
      await expect(page.locator('.seat-header.target-legal.attack-target')).toHaveCount(3);

      // Identify two opponents to attack
      const oppSeats = [0, 1, 2, 3].filter((s) => s !== activeSeat);
      const targetA = oppSeats[0] ?? 1;
      const targetB = oppSeats[1] ?? 2;

      // Hover over first opponent header: aim arrow points to it
      const headerA = seatHeader(page, targetA);
      await headerA.hover();
      await expect(page.locator('.combat-arrow.attack')).toHaveCount(1);

      // Click headerA to attack targetA
      await headerA.click();

      // Aiming ends, arrow now confirmed to targetA
      await expect(page.locator('.seat-header.target-legal.attack-target')).toHaveCount(0);
      await expect(page.locator('.combat-arrow.attack')).toHaveCount(1);

      // Now click Synthetic Bear to attack targetB
      const bear = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Bear' });
      await bear.click();
      await expect(page.locator('.seat-header.target-legal.attack-target')).toHaveCount(3);
      const headerB = seatHeader(page, targetB);
      await headerB.click();

      // Two declared attack arrows: one to targetA, one to targetB
      await expect(page.locator('.combat-arrow.attack')).toHaveCount(2);

      // Screenshot during declare attackers with combat arrows pointing to seat headers
      await takeTargetScreenshot(page, `table-declare-attackers-${vp.name}.png`);

      // Confirm attacks
      await page.getByRole('button', { name: 'Attack (2)' }).click();
    });
  }
});
