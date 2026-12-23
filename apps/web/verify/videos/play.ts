import type { Locator, Page } from '@playwright/test';
import { expect, test } from '../../e2e/fixtures';
import { openHand } from '../../e2e/hand';
import {
  CARD,
  clickHandCard,
  creature,
  currentView,
  life,
  moveCard,
  passButton,
  passUntil,
  passUntilRequest,
  resolveStack,
  seatHeader,
  seedDeck,
  sendDecision,
  startSandboxGame,
  switchPov,
  takeSeat,
  tile,
  viewerSeat,
  waitForRequest,
  type Need,
} from '../../e2e/table_helpers';
import type { FullView } from '../../src/generated/FullView';
import type { KeywordAbility } from '../../src/generated/KeywordAbility';
import type { KeywordId } from '../../src/generated/KeywordId';
import type { Step as GameStep } from '../../src/generated/Step';
import type { TokenDef } from '../../src/generated/TokenDef';
import type { Skip } from '../evidence';
import { video, type Step, type VideoSubject } from '../video';

export type CardKey = keyof typeof CARD;

export interface Side {
  hand?: CardKey[];
  battlefield?: CardKey[];
  graveyard?: CardKey[];
  /** The top of the library, the first card on top. */
  library?: CardKey[];
  /** Cards that only have to be in the deck. */
  rest?: CardKey[];
  tokens?: TokenDef[];
  /** More lines of the deck list, such as a sideboard. */
  deck?: string;
}

export interface Setup extends VideoSubject {
  me?: Side;
  opp?: Side;
  /** Plays up to the moment where the video starts. */
  before?: (t: Table) => Promise<unknown>;
}

type KeywordValue = Partial<KeywordAbility> & { kind: KeywordId };

/** A creature token that can attack at once. A keyword with a value or a quality is an object. */
export function token(
  name: string,
  power: number,
  toughness: number,
  keywords: (KeywordId | KeywordValue)[] = [],
  more: Partial<TokenDef> = {},
): TokenDef {
  return {
    ...creature(name, power, ['haste']),
    toughness,
    keywords: ['haste', ...keywords.filter((k) => typeof k === 'string')],
    abilities: keywords
      .filter((k) => typeof k !== 'string')
      .map((k) => ({ keywordWith: { quality: null, value: null, cost: [], ...k } })),
    ...more,
  };
}

export function counted(kind: KeywordId, value: number): KeywordValue {
  return { kind, value: { fixed: value.toString() } };
}

/** The table as the two players use it. Every click shows in the video. */
export class Table {
  readonly page: Page;
  readonly me: number;
  readonly opp: number;
  step: Step = () => Promise.reject(new Error('The video has not started'));
  /** Runs an action that the video leaves out, such as the turn of the other player. */
  skip: Skip = async (action) => {
    await action();
  };

  constructor(page: Page, me: number, opp: number) {
    this.page = page;
    this.me = me;
    this.opp = opp;
  }

  my(name: string): Locator {
    return tile(this.page, 'viewer', name);
  }

  their(name: string): Locator {
    return tile(this.page, 'other', name);
  }

  handCard(name: string, index = 0): Locator {
    return this.page.locator(`.hand .hand-card[aria-label^="Synthetic ${name}"]`).nth(index);
  }

  dialog(): Locator {
    return this.page.getByRole('dialog').last();
  }

  /** Checks the life of both seats, so a caption never claims what did not happen. */
  async lives(me: number, opp: number): Promise<void> {
    await expect
      .poll(async () => [await life(this.page, this.me), await life(this.page, this.opp)])
      .toEqual([me.toString(), opp.toString()]);
  }

  /** Checks the text of a tile, or that the tile is gone. */
  async shows(target: Locator, text: string | null): Promise<void> {
    if (text === null) await expect(target).toHaveCount(0);
    else await expect(target).toContainText(text);
  }

  /** Clicks a card of the hand, to cast it or to use it. */
  async cast(name: string): Promise<void> {
    await clickHandCard(this.page, `Synthetic ${name}`);
  }

  /** Clicks a card of the second hand, which has the cards of other zones. */
  async castFromOutside(name: string): Promise<void> {
    await openHand(this.page, 'second');
    await this.page
      .getByRole('list', { name: 'Cards you can use from other zones' })
      .getByRole('button', { name: new RegExp(`^Synthetic ${name}`) })
      .first()
      .click();
  }

  async pickInHand(name: string, index = 0): Promise<void> {
    await openHand(this.page);
    await this.handCard(name, index).click();
  }

  /** Passes until a discard is asked, and discards the card. */
  async discard(name: string): Promise<void> {
    await this.until('discardToHandSize');
    await this.pickInHand(name);
    await this.page.getByRole('button', { name: 'Confirm', exact: true }).click();
  }

  /** Moves the pointer to the second hand, with the cards of other zones. */
  async pointToOutside(): Promise<void> {
    await openHand(this.page, 'second');
  }

  /** The seat stops at every step, so it can answer. */
  async takeFullControl(seat: number): Promise<void> {
    await takeSeat(this.page, seat);
    await this.see(this.me);
  }

  async press(name: string | RegExp): Promise<void> {
    await this.page.getByRole('button', { name }).first().click();
  }

  /** Pays with Auto pay. The game asks nothing when only one way to pay is left. */
  async pay(): Promise<void> {
    const button = this.page.getByRole('button', { name: 'Auto pay' });
    await this.page.waitForTimeout(600);
    const paid = passButton(this.page).and(this.page.locator(':enabled'));
    await button.or(paid).first().waitFor();
    if (await button.isVisible()) await button.click();
  }

  async clickOpponent(): Promise<void> {
    await seatHeader(this.page, this.opp).first().click();
  }

  async clickMyself(): Promise<void> {
    await seatHeader(this.page, this.me).first().click();
  }

  /** Clicks Pass priority once, so the top of the stack resolves or the step ends. */
  async pass(): Promise<void> {
    const button = passButton(this.page);
    await expect(button).toBeEnabled({ timeout: 10_000 });
    await button.click();
  }

  /** Passes until the stack is empty, with the view on the seat it was on. */
  async resolve(): Promise<void> {
    const seat = await this.page.getByRole('combobox', { name: /point of view/i }).inputValue();
    await this.pass();
    await resolveStack(this.page);
    await switchPov(this.page, seat);
  }

  async see(seat: number): Promise<void> {
    await switchPov(this.page, seat.toString());
  }

  /** Waits until the game asks `kind`, with no pass. */
  async asked(kind: string): Promise<void> {
    await waitForRequest(this.page, kind);
  }

  /** Passes until the game asks `kind`, and shows the seat that answers. */
  async until(kind: string): Promise<void> {
    await passUntilRequest(this.page, kind);
  }

  /** Passes until `target` shows, for a question that is no request of its own. */
  async passUntilShown(target: Locator): Promise<void> {
    await expect(async () => {
      if (!(await target.isVisible())) await this.pass();
      await expect(target).toBeVisible({ timeout: 1500 });
    }).toPass({ timeout: 30_000 });
  }

  async untilStep(step: GameStep, activePlayer = this.me): Promise<void> {
    const turn = (await currentView(this.page))?.turnNumber ?? 0;
    const active = (await currentView(this.page))?.activePlayer;
    const go = async () => {
      await passUntil(
        this.page,
        (view) =>
          view.step === step &&
          view.activePlayer === activePlayer &&
          (active === activePlayer || view.turnNumber > turn),
      );
      await this.see(this.me);
    };
    await (active === activePlayer ? go() : this.skip(go));
  }

  /** Passes until the next turn of this player reaches `step`. */
  async nextTurn(step: GameStep, activePlayer = this.me): Promise<void> {
    const turn = (await currentView(this.page))?.turnNumber ?? 0;
    await this.skip(async () => {
      await passUntil(
        this.page,
        (view) =>
          view.turnNumber > turn && view.activePlayer === activePlayer && view.step === step,
      );
      await this.see(this.me);
    });
  }

  /** Goes to the next upkeep of seat 1 and resolves what triggers in it. */
  async nextUpkeep(): Promise<void> {
    await this.nextTurn('upkeep');
    await this.resolve();
  }

  async attack(...names: string[]): Promise<void> {
    for (const name of names) await this.my(name).click();
    await this.press(/^Attack \(/);
  }

  /** Shows the defending seat and declares its blocks, or none. */
  async block(text: string, ...blocks: [blocker: string, attacker: string][]): Promise<void> {
    await passUntil(this.page, (view) => view.step === 'declareBlockers');
    await this.see(this.opp);
    await this.asked('declareBlockers');
    await this.step(text, async () => {
      for (const [blocker, attacker] of blocks) {
        await this.my(blocker).click();
        await this.their(attacker).click();
      }
      await this.press(blocks.length > 0 ? /^Block \(/ : 'No blockers');
    });
    await this.see(this.me);
  }

  /** Moves the pointer to the hand, which opens it. */
  async pointToHand(): Promise<void> {
    await openHand(this.page);
  }

  /** Clicks an option of the open dialog. */
  async choose(name: string | RegExp): Promise<void> {
    const dialog = this.dialog();
    await dialog
      .getByRole('button', { name })
      .or(dialog.getByRole('radio', { name }))
      .or(dialog.getByRole('checkbox', { name }))
      .first()
      .click();
  }

  /** Clicks the main button of the open dialog. */
  async confirm(): Promise<void> {
    await this.dialog().locator('.btn2.pri:not(.library-dest-btn)').click();
  }

  /** Resolves everything on the stack, and takes the offered order of the triggers. */
  async settleTriggers(): Promise<void> {
    const order = this.dialog().filter({ hasText: 'Order Simultaneous Triggers' });
    const ready = passButton(this.page).and(this.page.locator(':enabled'));
    for (let passed = false; ; passed = true) {
      await order.or(ready).first().waitFor();
      if (await order.isVisible()) {
        await this.confirm();
        break;
      }
      if (passed) break;
      await this.pass();
    }
    if ((await currentView(this.page))?.stack.length) await this.resolve();
  }

  async openPile(zone: 'exile' | 'graveyard'): Promise<void> {
    await viewerSeat(this.page).locator(`.${zone}-zone .pile`).click();
  }
}

async function handOf(page: Page, seat: number) {
  return ((await currentView(page)) as FullView | null)?.players[seat]?.hand ?? [];
}

/** Puts every card of the hand into the library, except the ones to keep. */
async function clearHand(page: Page, seat: number, keep: CardKey[]): Promise<void> {
  for (const { id, qty, state } of await handOf(page, seat)) {
    const printing = state.kind.kind === 'card' ? state.kind.value : '';
    const kept = keep.filter((key) => printing.endsWith(cardNumber(CARD[key]))).length;
    const excess = Number(qty) - kept;
    if (excess <= 0) continue;
    const before = (await handOf(page, seat)).reduce((sum, g) => sum + Number(g.qty), 0);
    await sendDecision(
      page,
      {
        action: 'moveObjects',
        fromZone: { kind: 'hand', seat },
        toZone: { kind: 'library', seat },
        groupId: id,
        qty: excess.toString(),
      },
      true,
    );
    await expect
      .poll(async () => (await handOf(page, seat)).reduce((sum, g) => sum + Number(g.qty), 0))
      .toBe(before - excess);
  }
}

/** The cards that the opening hand must hold: a card can leave the hand, but not the library. */
function needs({ hand = [], battlefield = [], graveyard = [], library = [] }: Side) {
  const counts = new Map<CardKey, number>();
  for (const key of [...hand, ...battlefield, ...graveyard, ...library]) {
    counts.set(key, (counts.get(key) ?? 0) + 1);
  }
  return counts;
}

const cardNumber = (number: number) => number.toString().padStart(12, '0');

/** A double-faced card has an oracle number that is not the number of its printing. */
const ORACLE: Partial<Record<CardKey, number>> = { dawn: 37 };

async function cardName(page: Page, key: CardKey): Promise<string> {
  const oracleId = `00000000-0000-0000-0000-${cardNumber(ORACLE[key] ?? CARD[key])}`;
  const response = await page.request.get(`/api/cards/${oracleId}`);
  return ((await response.json()) as { name: string }).name.split(' // ')[0] ?? '';
}

/** Saves a small deck in which the needed cards are likely to be in the opening hand. */
async function saveDeck(page: Page, name: string, side: Side): Promise<void> {
  const wanted = needs(side);
  if (wanted.size === 0) wanted.set('forest', 7);
  const total = [...wanted.values()].reduce((sum, n) => sum + n, 0);
  const copies = Math.max(2, Math.ceil(20 / total));
  const lines: string[] = [];
  for (const [key, count] of wanted) {
    lines.push(`${(count * copies).toString()} ${await cardName(page, key)}`);
  }
  for (const key of side.rest ?? []) lines.push(`2 ${await cardName(page, key)}`);
  await seedDeck(page.request, name, [...lines, side.deck ?? ''].join('\n'));
}

async function setSide(page: Page, seat: number, side: Side): Promise<void> {
  const { battlefield = [], graveyard = [], library = [], hand = [], tokens = [] } = side;
  for (const key of battlefield) await moveCard(page, CARD[key], 'hand', 'battlefield', seat);
  for (const key of graveyard) await moveCard(page, CARD[key], 'hand', 'graveyard', seat);
  await clearHand(page, seat, [...hand, ...library]);
  for (const key of [...library].reverse()) {
    await moveCard(page, CARD[key], 'hand', 'library', seat);
  }
  for (const definition of tokens) {
    await sendDecision(page, { action: 'createTokens', seat, definition, qty: '1' }, true);
  }
}

/** Starts a game in which seat 1 has the first turn and both opening hands have the needed cards. */
async function startGame(page: Page, name: string, me: Side, opp: Side) {
  const decks = [`${name} A`, `${name} B`] as const;
  await saveDeck(page, decks[0], me);
  await saveDeck(page, decks[1], opp);
  const list = (side: Side): Need[] => [...needs(side)].map(([key, n]) => [CARD[key], n]);
  for (let seed = 42; ; seed += 100) {
    const seats = await startSandboxGame(page, [...decks], {
      seed,
      needs: list(me),
      otherNeeds: list(opp),
    });
    if (seats.me === 0) return seats;
  }
}

/** Sets a table up and records one mechanic on it. Seat 1 is "me", at the bottom. */
export async function mechanic(
  page: Page,
  setup: Setup,
  play: (t: Table) => Promise<void>,
): Promise<void> {
  const { me: mySide = {}, opp: oppSide = {} } = setup;
  const { me, opp } = await startGame(page, `Video ${setup.rule} ${setup.title}`, mySide, oppSide);
  // Full control first, or the game passes the main phase while the seat has nothing to do.
  await takeSeat(page, me);
  await switchPov(page, 'sandbox');
  await setSide(page, me, mySide);
  await setSide(page, opp, oppSide);
  await takeSeat(page, me);
  const table = new Table(page, me, opp);
  await setup.before?.(table);
  await video(page, setup, async (step, skip) => {
    table.step = step;
    table.skip = skip;
    await play(table);
  });
}

/** Declares the video of one mechanic. */
export function film(setup: Setup, play: (t: Table) => Promise<void>): void {
  test(`${setup.rule} ${setup.title}`, ({ page }) => mechanic(page, setup, play));
}
