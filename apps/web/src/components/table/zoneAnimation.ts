import type { FullView } from '../../generated/FullView';
import { copyTileFace, flyTileLayer } from './tileLayer';
import type { TileLayer } from './tileLayer';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import type { ObjectKind } from '../../generated/ObjectKind';

export const ZONE_FLIGHT_MS = 420;
export const ZONE_FADE_MS = 300;
const STAGGER_MS = 70;
const MAX_PER_MOVE = 3;
const MAX_FLIGHTS = 12;

export type ZoneName =
  'battlefield' | 'stack' | 'hand' | 'library' | 'graveyard' | 'exile' | 'command';

export interface ZoneRef {
  zone: ZoneName;
  seat: number;
}

export interface ZoneMove {
  kind: string;
  from: ZoneRef | null;
  to: ZoneRef | null;
  count: number;
}

export function kindKey(kind: ObjectKind | null | undefined): string | undefined {
  if (!kind) return undefined;
  if (kind.kind === 'card') return `card:${kind.value}`;
  if (kind.kind === 'token') return `token:${kind.value.name}`;
  return `ability:${String(kind.value.sourceGroupId)}:${String(kind.value.abilityIndex ?? 0)}`;
}

const zoneKey = (ref: ZoneRef) => `${ref.zone}:${ref.seat.toString()}`;

function census(view: FullView): Map<string, Map<string, { ref: ZoneRef; qty: bigint }>> {
  const byKind = new Map<string, Map<string, { ref: ZoneRef; qty: bigint }>>();
  const add = (groups: readonly (Group | GroupView)[], ref: (g: Group | GroupView) => ZoneRef) => {
    for (const g of groups) {
      const kind = kindKey(g.state.kind);
      if (!kind) continue;
      const r = ref(g);
      const zones = byKind.get(kind) ?? new Map<string, { ref: ZoneRef; qty: bigint }>();
      const entry = zones.get(zoneKey(r)) ?? { ref: r, qty: 0n };
      entry.qty += BigInt(g.qty);
      zones.set(zoneKey(r), entry);
      byKind.set(kind, zones);
    }
  };
  add(view.battlefield, (g) => ({ zone: 'battlefield', seat: g.state.controller }));
  add(view.phasedOut, (g) => ({ zone: 'battlefield', seat: g.state.controller }));
  add(view.stack, (g) => ({ zone: 'stack', seat: g.state.controller }));
  add(view.exile, (g) => ({ zone: 'exile', seat: g.state.owner }));
  add(view.command, (g) => ({ zone: 'command', seat: g.state.owner }));
  for (const p of view.players) {
    add(p.hand, () => ({ zone: 'hand', seat: p.seat }));
    add(p.library, () => ({ zone: 'library', seat: p.seat }));
    add(p.graveyard, () => ({ zone: 'graveyard', seat: p.seat }));
  }
  return byKind;
}

const isToken = (kind: string) => kind.startsWith('token:');
const cap = (n: bigint) => (n > BigInt(MAX_PER_MOVE) ? MAX_PER_MOVE : Number(n));

export function findZoneMoves(before: FullView, after: FullView): ZoneMove[] {
  const was = census(before);
  const now = census(after);
  const moves: ZoneMove[] = [];

  for (const kind of new Set([...was.keys(), ...now.keys()])) {
    const old = was.get(kind) ?? new Map<string, { ref: ZoneRef; qty: bigint }>();
    const cur = now.get(kind) ?? new Map<string, { ref: ZoneRef; qty: bigint }>();
    const left: { ref: ZoneRef; n: bigint }[] = [];
    const came: { ref: ZoneRef; n: bigint }[] = [];
    for (const key of new Set([...old.keys(), ...cur.keys()])) {
      const a = old.get(key)?.qty ?? 0n;
      const b = cur.get(key)?.qty ?? 0n;
      const ref = (old.get(key) ?? cur.get(key))?.ref;
      if (!ref) continue;
      if (a > b) left.push({ ref, n: a - b });
      if (b > a) came.push({ ref, n: b - a });
    }

    const pair = (match: (src: ZoneRef, dst: ZoneRef) => boolean) => {
      for (const src of left) {
        for (const dst of came) {
          if (src.n === 0n) break;
          if (dst.n === 0n || !match(src.ref, dst.ref)) continue;
          const n = src.n < dst.n ? src.n : dst.n;
          const draw = src.ref.zone === 'library' && dst.ref.zone === 'hand';
          if (!draw) moves.push({ kind, from: src.ref, to: dst.ref, count: cap(n) });
          src.n -= n;
          dst.n -= n;
        }
      }
    };
    pair((src, dst) => src.zone === 'library' && dst.zone === 'hand' && src.seat === dst.seat);
    pair((src, dst) => src.seat === dst.seat);
    pair(() => true);
    for (const src of left) {
      if (src.n === 0n) continue;
      const to: ZoneRef | null =
        isToken(kind) && src.ref.zone === 'battlefield'
          ? { zone: 'graveyard', seat: src.ref.seat }
          : null;
      moves.push({ kind, from: src.ref, to, count: cap(src.n) });
    }
    for (const dst of came) {
      if (dst.n === 0n) continue;
      moves.push({ kind, from: null, to: dst.ref, count: cap(dst.n) });
    }
  }
  return moves;
}

const seatSel = (seat: number) => `.seat[data-seat="${seat.toString()}"]`;

function cardsIn(ref: ZoneRef, kind: string): HTMLElement[] {
  const k = CSS.escape(kind);
  const query = (sel: string) => [...document.querySelectorAll<HTMLElement>(sel)];
  switch (ref.zone) {
    case 'battlefield':
      return query(`${seatSel(ref.seat)} .bf-tile[data-kind="${k}"]:not([data-part])`);
    case 'stack':
      return query(`.stack-list .stk[data-kind="${k}"]`);
    case 'hand':
      return query(
        `.hand-wrapper[data-seat="${ref.seat.toString()}"] .hand-card[data-kind="${k}"]`,
      );
    default:
      return [];
  }
}

function outsideHandCard(ref: ZoneRef, kind: string): HTMLElement | null {
  if (ref.zone !== 'graveyard' && ref.zone !== 'exile' && ref.zone !== 'command') return null;
  return document.querySelector<HTMLElement>(
    `.outside-hand[data-seat="${ref.seat.toString()}"] .hand-card[data-zone="${ref.zone}"][data-kind="${CSS.escape(kind)}"]`,
  );
}

function anchorOf(ref: ZoneRef): HTMLElement | null {
  const seat = document.querySelector<HTMLElement>(seatSel(ref.seat));
  switch (ref.zone) {
    case 'library':
      return seat?.querySelector<HTMLElement>('.library-zone .pile') ?? null;
    case 'graveyard':
      return seat?.querySelector<HTMLElement>('.graveyard-zone .pile') ?? null;
    case 'command':
      return seat?.querySelector<HTMLElement>('.seat-command-zone .command-card') ?? null;
    case 'hand':
      return (
        seat?.querySelector<HTMLElement>('.hand-count') ??
        document.querySelector<HTMLElement>(
          `.hand-wrapper[data-seat="${ref.seat.toString()}"] .hand`,
        )
      );
    case 'stack':
      return document.querySelector<HTMLElement>('.stack-panel');
    case 'battlefield':
      return seat;
    default:
      return null;
  }
}

function tileOf(el: HTMLElement): TileLayer | null {
  return el.classList.contains('bf-tile') ? copyTileFace(el) : null;
}

function copyAgain(layer: TileLayer): TileLayer {
  return { el: layer.el.cloneNode(true) as HTMLElement, size: layer.size };
}

function faceOf(el: HTMLElement): HTMLElement {
  return el.querySelector<HTMLElement>('.face, .hand-card-face, .stk > img, .stk-ph') ?? el;
}

function imageOf(el: HTMLElement | null): string | null {
  const img = el?.querySelector('img');
  return img ? img.currentSrc || img.src : null;
}

interface End {
  rect: DOMRect;
  image: string | null;
  tile: TileLayer | null;
  card: HTMLElement | null;
  pile: boolean;
}

export interface ZoneFlightPlan {
  moves: ZoneMove[];
  starts: (End | null)[];
  groupsBefore: Set<string>;
}

function groupIdOf(el: HTMLElement): string | undefined {
  return el.dataset.groupId ?? el.dataset.stackGroupId;
}

export function planZoneFlights(moves: ZoneMove[], after: FullView): ZoneFlightPlan {
  const stays = new Set<string>(
    [
      ...after.battlefield,
      ...after.phasedOut,
      ...after.stack,
      ...after.players.flatMap((p) => p.hand),
    ].map((g) => g.id.toString()),
  );
  const groupsBefore = new Set<string>();
  for (const el of document.querySelectorAll<HTMLElement>(
    '[data-group-id], [data-stack-group-id]',
  )) {
    const id = groupIdOf(el);
    if (id) groupsBefore.add(id);
  }
  const starts = moves.map((move): End | null => {
    if (!move.from) return null;
    const cards = cardsIn(move.from, move.kind);
    const card =
      cards.find((el) => {
        const id = groupIdOf(el);
        return id !== undefined && !stays.has(id);
      }) ?? cards[0];
    if (card) {
      return {
        rect: faceOf(card).getBoundingClientRect(),
        image: imageOf(card),
        tile: tileOf(card),
        card: null,
        pile: false,
      };
    }
    const outside = outsideHandCard(move.from, move.kind);
    if (outside) {
      return {
        rect: faceOf(outside).getBoundingClientRect(),
        image: imageOf(outside),
        tile: null,
        card: null,
        pile: false,
      };
    }
    const anchor = anchorOf(move.from);
    if (!anchor) return null;
    return {
      rect: anchor.getBoundingClientRect(),
      image: null,
      tile: null,
      card: null,
      pile: true,
    };
  });
  return { moves, starts, groupsBefore };
}

function box(r: DOMRect) {
  return {
    left: `${r.left.toString()}px`,
    top: `${r.top.toString()}px`,
    width: `${r.width.toString()}px`,
    height: `${r.height.toString()}px`,
  };
}

function cardBoxIn(anchor: DOMRect, like: DOMRect): DOMRect {
  const w = Math.min(like.width, Math.max(anchor.width, 24));
  const h = Math.min(like.height, Math.max(anchor.height, 32));
  return new DOMRect(
    anchor.left + anchor.width / 2 - w / 2,
    anchor.top + anchor.height / 2 - h / 2,
    w,
    h,
  );
}

function ghost(rect: DOMRect, image: string | null, tile = false): HTMLElement {
  const el = document.createElement('div');
  el.className = image || tile ? 'flying-card flying-zone' : 'flying-card flying-back flying-zone';
  el.setAttribute('aria-hidden', 'true');
  Object.assign(el.style, box(rect));
  if (image) {
    const img = document.createElement('img');
    img.src = image;
    img.alt = '';
    el.appendChild(img);
  }
  document.body.appendChild(el);
  return el;
}

export async function playZoneFlights(plan: ZoneFlightPlan): Promise<void> {
  const flights: Promise<unknown>[] = [];
  let started = 0;
  const hidden: (HTMLElement | SVGElement)[] = [];

  plan.moves.forEach((move, index) => {
    const start = plan.starts[index] ?? null;
    let end: End | null = null;
    if (move.to) {
      const cards = cardsIn(move.to, move.kind);
      const fresh = cards.find((el) => {
        const id = groupIdOf(el);
        return id !== undefined && !plan.groupsBefore.has(id);
      });
      const card = fresh ?? cards[0];
      if (card) {
        end = {
          rect: faceOf(card).getBoundingClientRect(),
          image: imageOf(card),
          tile: tileOf(card),
          card: fresh ?? null,
          pile: false,
        };
      } else {
        const anchor = anchorOf(move.to);
        if (anchor) {
          end = {
            rect: anchor.getBoundingClientRect(),
            image: null,
            tile: null,
            card: null,
            pile: true,
          };
          const top = move.to.zone === 'graveyard' ? anchor.querySelector('img') : null;
          if (top && !hidden.includes(top)) {
            top.style.visibility = 'hidden';
            hidden.push(top);
          }
        }
      }
    }

    for (let n = 0; n < move.count && started < MAX_FLIGHTS; n++, started++) {
      const delay = started * STAGGER_MS;
      if (start && end) {
        const from = start.pile ? cardBoxIn(start.rect, end.rect) : start.rect;
        const to = end.pile ? cardBoxIn(end.rect, start.rect) : end.rect;
        if (end.card && n === 0) {
          end.card.style.visibility = 'hidden';
          hidden.push(end.card);
        }
        const timing = {
          duration: ZONE_FLIGHT_MS,
          delay,
          easing: 'cubic-bezier(0.2, 0.7, 0.2, 1)',
          fill: 'both' as const,
        };
        const endTile = end.tile && n === 0 ? end.tile : end.tile ? copyAgain(end.tile) : null;
        const startTile = endTile ? null : start.tile && n === 0 ? start.tile : null;
        const image = endTile ? start.image : startTile ? end.image : (start.image ?? end.image);
        const fly = ghost(from, image, endTile !== null || startTile !== null);
        const picture = fly.querySelector('img');
        if (endTile) {
          flights.push(flyTileLayer(fly, endTile, from, to, timing, true).finished);
          if (picture) {
            flights.push(
              picture.animate([{ opacity: 1 }, { opacity: 1, offset: 0.2 }, { opacity: 0 }], timing)
                .finished,
            );
          }
        } else if (startTile) {
          const leaving = flyTileLayer(fly, startTile, from, to, timing);
          flights.push(leaving.finished);
          flights.push(
            startTile.el.animate(
              [{ opacity: 1 }, { opacity: 1, offset: 0.4 }, { opacity: 0 }],
              timing,
            ).finished,
          );
        }
        const fades = end.pile || (move.to?.zone === 'graveyard' && isToken(move.kind));
        flights.push(
          fly
            .animate(
              [
                { ...box(from), opacity: 1 },
                { ...box(to), opacity: fades ? 0.15 : 1 },
              ],
              timing,
            )
            .finished.finally(() => {
              fly.remove();
            }),
        );
      } else if (end && !start) {
        const target = end.card ?? null;
        if (target && n === 0) {
          flights.push(
            target.animate(
              [
                { opacity: 0, scale: '0.6' },
                { opacity: 1, scale: '1' },
              ],
              { duration: ZONE_FADE_MS, delay, easing: 'cubic-bezier(0.2, 0.8, 0.2, 1.2)' },
            ).finished,
          );
        }
      } else if (start && !end) {
        const fly = ghost(start.rect, start.image);
        flights.push(
          fly
            .animate(
              [
                { opacity: 1, scale: '1' },
                { opacity: 0, scale: '0.7' },
              ],
              { duration: ZONE_FADE_MS, delay, easing: 'ease-in', fill: 'both' },
            )
            .finished.finally(() => {
              fly.remove();
            }),
        );
      }
    }
  });

  try {
    await Promise.all(flights);
  } catch {
    // An animation cancelled by a removed element is done too.
  } finally {
    for (const el of hidden) el.style.visibility = '';
  }
}
