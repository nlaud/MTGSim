import fs from 'node:fs';
import path from 'node:path';
import { expect, type APIRequestContext, type Page } from '@playwright/test';
import { openHand } from './hand';
import type { Decision } from '../src/generated/Decision';
import type { FullView } from '../src/generated/FullView';
import type { Group } from '../src/generated/Group';
import type { SeatView } from '../src/generated/SeatView';
import type { ZoneId } from '../src/generated/ZoneId';

declare global {
  interface Window {
    __sendDecision?: (decision: Decision, isSandbox?: boolean) => void;
    __currentView?: FullView | SeatView | null;
    __activeRequest?: { kind: string } | null;
  }
}

const SCREENSHOT_DIR = path.resolve(process.cwd(), 'test-results');

export const CARD = {
  sage: 27,
  raider: 32,
  vanguard: 33,
  anthem: 34,
  void: 35,
  purifier: 36,
  rampart: 41,
  blade: 42,
  skiff: 43,
  chronicle: 44,
  bastion: 45,
  charm: 46,
  duet: 47,
  surge: 48,
  flare: 49,
  splittingFlare: 408,
  altar: 50,
  seizure: 51,
  purge: 52,
  squire: 53,
  dominion: 54,
  mirrorMage: 55,
  restorer: 56,
  inscription: 57,
  clone: 58,
  recall: 70,
  twin: 71,
  halo: 72,
  duplicator: 59,
  swiftDuplicator: 60,
  swarmDuplicator: 61,
  goblinMaker: 62,
  twinflame: 80,
  groundskeeper: 81,
  wanderer: 82,
  censor: 470,
  kinship: 471,
  pathfinder: 472,
  shapeling: 474,
  prism: 185,
  banner: 186,
  grotto: 400,
  mass: 401,
  screen: 402,
  dye: 403,
  ghoul: 404,
  cub: 405,
  spiritcaller: 83,
  delver: 85,
  warren: 86,
  reshelf: 120,
  ambusher: 122,
  tollGate: 550,
  crystal: 121,
  forkRite: 301,
  rollCall: 302,
  cleric: 303,
  rogue: 304,
  bard: 305,
  season: 306,
  verdictLamp: 307,
  surveyor: 308,
  coinCall: 309,
  dieCast: 310,
  rollBooster: 311,
  maskling: 500,
  rager: 605,
  room: 606,
  scrapper: 607,
  wayrock: 608,
  mending: 609,
  trainee: 501,
  pennant: 502,
  epic: 503,
  hound: 504,
  hunter: 505,
  chimera: 506,
  casebook: 507,
  spacecraft: 508,
  scout: 509,
  crown: 510,
  dayfall: 511,
  nightfall: 512,
  reset: 513,
  gnawer: 514,
  mutant: 515,
  vanishing: 516,
  vulture: 600,
  barrier: 601,
  clinger: 602,
  page: 603,
  leyline: 460,
  powder: 461,
  herald: 87,
  venom: 88,
  beacon: 89,
  pledge: 450,
  wish: 451,
  mourner: 452,
  whelp: 453,
  ogre: 454,
  seer: 455,
  study: 456,
  stamper: 457,
  mutt: 458,
  mountain: 17,
  forest: 18,
  unsupportedLand: 91,
  notLegal: 92,
  veil: 560,
  spyglass: 561,
  ghast: 562,
  abstinence: 563,
  strongbox: 564,
  recycler: 565,
  likeness: 566,
  reins: 610,
  midway: 611,
  carousel: 612,
  coaster: 613,
  chime: 614,
} as const;

export function printingOf(number: number): string {
  return `ab1e0000-0000-0000-0000-${number.toString().padStart(12, '0')}`;
}

const FADE_IN_SETTLE_MS = 450;

export async function takeScreenshot(page: Page, filename: string) {
  fs.mkdirSync(SCREENSHOT_DIR, { recursive: true });
  await page.waitForTimeout(FADE_IN_SETTLE_MS);
  await page.screenshot({ path: path.join(SCREENSHOT_DIR, filename) });
}

export function povSelect(page: Page) {
  return page.getByRole('combobox', { name: /point of view/i });
}

export async function switchPov(page: Page, value: string) {
  await povSelect(page).selectOption(value);
  await expect(povSelect(page)).toHaveValue(value);
  await page.waitForFunction(() => !document.documentElement.classList.contains('vt-pov'));
}

export async function enableFullControl(page: Page, seat: number) {
  const button = page.locator('.pass-mode');
  await expect(button).toContainText(`Seat ${(seat + 1).toString()}:`);
  if ((await button.getAttribute('aria-pressed')) !== 'true') await button.click();
  await expect(button).toContainText(`Seat ${(seat + 1).toString()}: Full control`);
}

export async function syncCards(request: APIRequestContext) {
  await request.post('/api/cards/update');
  for (let i = 0; i < 100; i++) {
    await new Promise((r) => setTimeout(r, 500));
    const res = await request.get('/api/cards/status');
    const s = (await res.json()) as { state: string };
    if (s.state === 'ready') break;
  }
}

export async function seedDeck(request: APIRequestContext, name: string, text: string) {
  const response = await request.post('/api/decks', { data: { name, format: 'freeform', text } });
  expect([200, 201, 409], `deck "${name}"`).toContain(response.status());
}

export async function sendDecision(page: Page, decision: Decision, isSandbox = false) {
  await page.evaluate(
    ({ dec, sandbox }) => {
      window.__sendDecision?.(dec, sandbox);
    },
    { dec: decision, sandbox: isSandbox },
  );
}

export async function currentView(page: Page): Promise<FullView | SeatView | null> {
  return page.evaluate(() => window.__currentView ?? null);
}

export async function life(page: Page, seat: number): Promise<string | undefined> {
  const view = (await currentView(page)) as SeatView | null;
  return view?.players[seat]?.life;
}

export async function keepEveryHand(page: Page) {
  for (let i = 0; i < 80; i++) {
    if (((await currentView(page))?.turnNumber ?? 0) >= 1) return;
    const keep = page.getByRole('button', { name: 'Keep', exact: true });
    const other = page.locator('.pass-switch');
    if ((await keep.count()) > 0) {
      await keep.click({ timeout: 1500 }).catch(() => undefined);
    } else if ((await other.count()) > 0) {
      await other.click({ timeout: 1500 }).catch(() => undefined);
    }
    await page.waitForTimeout(150);
  }
  throw new Error('The hands were never kept');
}

export async function seeDecidingSeat(page: Page) {
  await expect(page.locator('.viewer-seat-area .seat-header.must-decide')).toHaveCount(1);
}

export type Need = number | [number, number];

export async function startSandboxGame(
  page: Page,
  decks: string[],
  options: { seed?: number; needs?: Need[]; otherNeeds?: Need[]; thirdNeeds?: Need[] } = {},
): Promise<{ me: number; opp: number; third: number }> {
  const first = options.seed ?? 42;
  for (let seed = first; seed < first + 40; seed++) {
    await page.goto('/');
    if (decks.length > 2) {
      await page.getByRole('button', { name: `${decks.length.toString()} seats` }).click();
    }
    for (const [i, deck] of decks.entries()) {
      await page
        .locator(`#seat-deck-${i.toString()}`)
        .selectOption({ label: `${deck} (40 cards)` });
    }
    await page.getByLabel('Seed (optional)').fill(seed.toString());
    await page.getByRole('button', { name: 'Start Game' }).click();
    await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
    await keepEveryHand(page);
    await switchPov(page, 'sandbox');
    await expect(page.locator('.sandbox-panel')).toBeVisible();
    const view = (await currentView(page)) as FullView | null;
    const me = view?.activePlayer ?? 0;
    const opp = (me + 1) % decks.length;
    const third = (me + 2) % decks.length;
    let ready = true;
    const groups: [number, Need[] | undefined][] = [
      [me, options.needs],
      [opp, options.otherNeeds],
      [third, options.thirdNeeds],
    ];
    for (const [seat, needs] of groups) {
      for (const need of needs ?? []) {
        const [number, least] = typeof need === 'number' ? [need, 1] : need;
        if ((await countCard(page, 'hand', seat, number)) < least) ready = false;
      }
    }
    if (ready) return { me, opp, third };
  }
  throw new Error('No seed gave opening hands with the cards the test needs');
}

function isCard(group: Group | { state: { kind: Group['state']['kind'] | null } }, number: number) {
  const kind = group.state.kind;
  return kind?.kind === 'card' && kind.value.endsWith(number.toString().padStart(12, '0'));
}

export async function findGroup(
  page: Page,
  zone: 'library' | 'hand' | 'graveyard' | 'battlefield',
  seat: number,
  number: number,
): Promise<number> {
  const view = (await currentView(page)) as FullView | null;
  expect(view).not.toBeNull();
  const player = view?.players[seat];
  const groups: Group[] =
    zone === 'battlefield'
      ? (view?.battlefield ?? []).filter((g) => g.state.controller === seat)
      : (player?.[zone] ?? []);
  const found = groups.find((g) => isCard(g, number));
  expect(found, `card ${number.toString()} in ${zone} of seat ${seat.toString()}`).toBeDefined();
  return found?.id ?? 0;
}

function zoneId(zone: 'library' | 'hand' | 'graveyard' | 'battlefield', seat: number): ZoneId {
  return zone === 'battlefield' ? { kind: 'battlefield' } : { kind: zone, seat };
}

export async function countCard(
  page: Page,
  zone: 'library' | 'hand' | 'graveyard' | 'battlefield',
  seat: number,
  number: number,
): Promise<number> {
  return page.evaluate(
    ({ zoneName, seatIdx, num }) => {
      const view = window.__currentView as FullView | null;
      if (!view) return 0;
      const groups: Group[] =
        zoneName === 'battlefield'
          ? view.battlefield.filter((g) => g.state.controller === seatIdx)
          : (view.players[seatIdx]?.[zoneName] ?? []);
      let total = 0;
      for (const g of groups) {
        const kind = g.state.kind;
        if (kind.kind === 'card' && kind.value.endsWith(num.toString().padStart(12, '0'))) {
          total += Number(g.qty);
        }
      }
      return total;
    },
    { zoneName: zone, seatIdx: seat, num: number },
  );
}

export async function moveCard(
  page: Page,
  number: number,
  from: 'library' | 'hand' | 'graveyard' | 'battlefield',
  to: 'library' | 'hand' | 'graveyard' | 'battlefield',
  seat = 0,
  qty = '1',
) {
  const groupId = await findGroup(page, from, seat, number);
  const before = await countCard(page, to, seat, number);
  await sendDecision(
    page,
    {
      action: 'moveObjects',
      fromZone: zoneId(from, seat),
      toZone: zoneId(to, seat),
      groupId,
      qty,
    },
    true,
  );
  await expect.poll(() => countCard(page, to, seat, number)).toBe(before + Number(qty));
}

export async function takeSeat(page: Page, seat: number) {
  await switchPov(page, seat.toString());
  const mode = page.locator('.pass-mode');
  if ((await mode.getAttribute('aria-pressed')) !== 'true') await mode.click();
  await expect(mode).toHaveAttribute('aria-pressed', 'true');
}

export async function clickHandCard(page: Page, name: string) {
  await openHand(page);
  await page.locator(`.hand .hand-card[aria-label^="${name}"]`).first().click();
}

export function passButton(page: Page) {
  return page.getByRole('button', { name: /pass priority/i });
}

export async function passOnce(page: Page) {
  await expect(passButton(page)).toBeEnabled({ timeout: 10000 });
  await passButton(page).click();
}

export function tile(page: Page, seat: 'viewer' | 'other', name: string) {
  const area = seat === 'viewer' ? '.viewer-seat-area' : '.other-seats';
  return page.locator(`${area} .bf-tile`, { hasText: name }).first();
}

export async function makeTokens(
  page: Page,
  name: string,
  seat: number,
  qty: string,
  power = '2',
  toughness = '2',
) {
  await page.locator('#token-name').fill(name);
  const creature = page.getByRole('checkbox', { name: 'Creature' });
  if (!(await creature.isChecked())) await creature.click();
  await page.locator('#token-p').fill(power);
  await page.locator('#token-t').fill(toughness);
  await page.locator('#token-seat').selectOption(seat.toString());
  await page.locator('#token-qty').fill(qty);
  await page.getByRole('button', { name: /create tokens/i }).click();
}

async function discardOne(page: Page, seat: number) {
  const before = await povSelect(page).inputValue();
  await switchPov(page, seat.toString());
  await openHand(page);
  await page.locator('.hand .hand-card').first().click();
  await page.getByRole('button', { name: 'Confirm', exact: true }).click();
  await expect(page.locator('.pass-status')).not.toHaveText(/discards to hand size/);
  await switchPov(page, before);
}

async function hasReached(page: Page, reached: (view: SeatView | FullView) => boolean) {
  const { view, asking } = await page.evaluate(() => ({
    view: window.__currentView ?? null,
    asking: window.__activeRequest?.kind ?? null,
  }));
  if (!view) return false;
  if (reached(view)) return true;
  return (
    (asking === 'declareAttackers' || asking === 'declareBlockers') &&
    reached({ ...view, step: asking })
  );
}

export async function passUntil(page: Page, reached: (view: SeatView | FullView) => boolean) {
  const combat = page.locator('.pass-btn.combat-btn');
  for (let i = 0; i < 150; i++) {
    const combatAsks = (await combat.count()) > 0;
    if (await hasReached(page, reached)) return;
    const status = await page.locator('.pass-status').innerText();
    const discarding = /^Seat (\d) discards to hand size/.exec(status);
    if (discarding?.[1] !== undefined) {
      await discardOne(page, Number(discarding[1]) - 1);
      continue;
    }
    const viewSeat = page.locator('.pass-switch');
    if ((await viewSeat.count()) > 0) {
      await viewSeat.click({ timeout: 2000 }).catch(() => undefined);
      await page.waitForTimeout(300);
      continue;
    }
    if (combatAsks) {
      await combat.click({ timeout: 2000 }).catch(() => undefined);
      continue;
    }
    const pass = passButton(page);
    if ((await pass.count()) > 0 && (await pass.isEnabled({ timeout: 500 }).catch(() => false))) {
      await pass.click({ timeout: 2000 }).catch(() => undefined);
      continue;
    }
    const perspective = page.locator('.pass-perspective');
    if ((await perspective.count()) > 0) {
      const needsSwitch = await page.evaluate(() => {
        const req = window.__activeRequest as { seat?: number } | null | undefined;
        const shown = document.querySelector('.viewer-seat-area .seat')?.getAttribute('data-seat');
        return req?.seat !== undefined && shown !== null && shown !== req.seat.toString();
      });
      if (needsSwitch) {
        await page.waitForTimeout(250);
        if (await hasReached(page, reached)) return;
        const stillDisabled = await pass.isDisabled().catch(() => false);
        if (stillDisabled) {
          await perspective.click({ timeout: 2000 }).catch(() => undefined);
          await page.waitForTimeout(300);
          continue;
        }
      }
    }
    await page.waitForTimeout(100);
  }
  const view = await currentView(page);
  const status = await page.locator('.pass-status').innerText();
  throw new Error(
    `The table never reached the state: turn ${String(view?.turnNumber)}, ${String(view?.step)}, ` +
      `active seat ${String(view?.activePlayer)}, "${status}"`,
  );
}

const TARGET_SCREENSHOT_DIR = path.resolve(import.meta.dirname, '../../../target/screenshots');

export async function takeTargetScreenshot(page: Page, filename: string) {
  fs.mkdirSync(TARGET_SCREENSHOT_DIR, { recursive: true });
  fs.mkdirSync(SCREENSHOT_DIR, { recursive: true });
  await page.waitForTimeout(FADE_IN_SETTLE_MS);
  await page.screenshot({ path: path.join(TARGET_SCREENSHOT_DIR, filename) });
  await page.screenshot({ path: path.join(SCREENSHOT_DIR, filename) });
}

export function seatHeader(page: Page, seat: number) {
  return page.locator(
    `.seat[data-seat="${seat.toString()}"] .seat-header, .seat[data-seat="${seat.toString()}"] .who`,
  );
}

export function opponentSeats(page: Page) {
  return page.locator('.other-seats .seat');
}

export function viewerSeat(page: Page) {
  return page.locator('.viewer-seat-area .seat');
}

export async function createTokens(
  page: Page,
  opts: {
    name: string;
    seat: string;
    qty: string;
    creature: boolean;
    power?: string;
    toughness?: string;
  },
) {
  await page.locator('#token-name').fill(opts.name);
  const creature = page.getByRole('checkbox', { name: 'Creature' });
  if ((await creature.isChecked()) !== opts.creature) {
    await creature.setChecked(opts.creature);
  }
  if (opts.power !== undefined) await page.locator('#token-p').fill(opts.power);
  if (opts.toughness !== undefined) await page.locator('#token-t').fill(opts.toughness);
  await page.locator('#token-seat').selectOption(opts.seat);
  await page.locator('#token-qty').fill(opts.qty);
  await page.getByRole('button', { name: 'Create tokens' }).click();
}

export async function startSeatsGame(
  page: Page,
  seats: 2 | 3 | 4,
  deckName = 'Multiplayer Test Deck',
) {
  await page.goto('/');
  await expect(page.getByRole('heading', { name: 'Start a New Game' })).toBeVisible();
  if (seats > 2) {
    await page.getByRole('button', { name: `${seats.toString()} seats` }).click();
  }
  for (let s = 0; s < seats; s++) {
    await page
      .locator(`#seat-deck-${s.toString()}`)
      .selectOption({ label: `${deckName} (40 cards)` });
  }
  await page.getByRole('button', { name: 'Start Game' }).click();
  await expect(page.locator('.table-screen')).toBeVisible({ timeout: 10000 });
}
