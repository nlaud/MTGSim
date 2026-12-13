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

    await expect
      .poll(async () => (await currentView(page))?.step, { timeout: 15000 })
      .toBe('preCombatMain');
    const active = (await currentView(page))?.activePlayer ?? 0;
    await expect(page.locator('.seat-header.must-decide')).toHaveCount(1);
    await expect(seatHeader(page, active)).toHaveClass(/must-decide/);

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

      const scrolls = await page.evaluate(
        () =>
          document.documentElement.scrollHeight > document.documentElement.clientHeight ||
          document.documentElement.scrollWidth > document.documentElement.clientWidth,
      );
      expect(scrolls).toBe(false);

      await expect(opponentSeats(page)).toHaveCount(2);
      await expect(viewerSeat(page)).toHaveCount(1);

      await expect(viewerSeat(page).locator('.who b')).toHaveText('Seat 1');
      await expect(opponentSeats(page).nth(0).locator('.who b')).toHaveText('Seat 2');
      await expect(opponentSeats(page).nth(1).locator('.who b')).toHaveText('Seat 3');

      const box1 = await opponentSeats(page).nth(0).boundingBox();
      const box2 = await opponentSeats(page).nth(1).boundingBox();
      const boxViewer = await viewerSeat(page).boundingBox();

      expect(box1).not.toBeNull();
      expect(box2).not.toBeNull();
      expect(boxViewer).not.toBeNull();
      if (!box1 || !box2 || !boxViewer) {
        throw new Error('Seat boxes must not be null');
      }

      expect(box1.x + box1.width).toBeLessThanOrEqual(box2.x + 2);
      expect(Math.abs(box1.y - box2.y)).toBeLessThan(5);
      expect(boxViewer.y).toBeGreaterThanOrEqual(box1.y + box1.height - 5);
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

      await expect(opponentSeats(page)).toHaveCount(3);
      await expect(viewerSeat(page)).toHaveCount(1);

      await expect(viewerSeat(page).locator('.who b')).toHaveText('Seat 1');
      await expect(opponentSeats(page).nth(0).locator('.who b')).toHaveText('Seat 2');
      await expect(opponentSeats(page).nth(1).locator('.who b')).toHaveText('Seat 3');
      await expect(opponentSeats(page).nth(2).locator('.who b')).toHaveText('Seat 4');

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

      expect(opp0.x + opp0.width).toBeLessThanOrEqual(opp1.x + 2);
      expect(opp1.x + opp1.width).toBeLessThanOrEqual(opp2.x + 2);

      expect(Math.abs(opp0.y - opp1.y)).toBeLessThan(5);
      expect(Math.abs(opp1.y - opp2.y)).toBeLessThan(5);
      expect(viewerBox.y).toBeGreaterThanOrEqual(opp0.y + opp0.height - 5);

      await takeTargetScreenshot(page, `table-4seat-${vp.name}.png`);

      await switchPov(page, '2');
      await expect(viewerSeat(page).locator('.who b')).toHaveText('Seat 3');
      await expect(opponentSeats(page).nth(0).locator('.who b')).toHaveText('Seat 4');
      await expect(opponentSeats(page).nth(1).locator('.who b')).toHaveText('Seat 1');
      await expect(opponentSeats(page).nth(2).locator('.who b')).toHaveText('Seat 2');

      await takeTargetScreenshot(page, `table-4seat-pov3-${vp.name}.png`);

      const activeSeat = await page.evaluate(() => {
        const view = (window as unknown as { __currentView?: { activePlayer?: number } })
          .__currentView;
        return view?.activePlayer ?? 0;
      });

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

      const ogre = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Ogre' });
      await ogre.click();

      await expect(page.locator('.seat-header.target-legal.attack-target')).toHaveCount(3);

      const oppSeats = [0, 1, 2, 3].filter((s) => s !== activeSeat);
      const targetA = oppSeats[0] ?? 1;
      const targetB = oppSeats[1] ?? 2;

      const headerA = seatHeader(page, targetA);
      await headerA.hover();
      await expect(page.locator('.combat-arrow.attack')).toHaveCount(1);

      await headerA.click();

      await expect(page.locator('.seat-header.target-legal.attack-target')).toHaveCount(0);
      await expect(page.locator('.combat-arrow.attack')).toHaveCount(1);

      const bear = page.locator('.viewer-seat-area .bf-tile', { hasText: 'Synthetic Bear' });
      await bear.click();
      await expect(page.locator('.seat-header.target-legal.attack-target')).toHaveCount(3);
      const headerB = seatHeader(page, targetB);
      await headerB.click();

      await expect(page.locator('.combat-arrow.attack')).toHaveCount(2);

      await takeTargetScreenshot(page, `table-declare-attackers-${vp.name}.png`);

      await page.getByRole('button', { name: 'Attack (2)' }).click();
    });
  }
});
