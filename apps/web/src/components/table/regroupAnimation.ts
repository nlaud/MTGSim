import type { FullView } from '../../generated/FullView';
import type { GroupId } from '../../generated/GroupId';

export const REGROUP_MS = 340;

type Group = FullView['battlefield'][number];

export type Regroup =
  | { kind: 'split'; group: GroupId; from: GroupId }
  | { kind: 'merge'; group: GroupId; into: GroupId };

const keyOf = (g: Group) => `${g.state.controller.toString()}|${JSON.stringify(g.state.kind)}`;

export function findRegroups(before: FullView, after: FullView): Regroup[] {
  const was = new Map(before.battlefield.map((g) => [g.id, g]));
  const now = new Map(after.battlefield.map((g) => [g.id, g]));
  const regroups: Regroup[] = [];

  for (const g of after.battlefield) {
    if (was.has(g.id)) continue;
    const sources = before.battlefield.filter((b) => {
      if (keyOf(b) !== keyOf(g)) return false;
      const later = now.get(b.id);
      return !later || BigInt(later.qty) < BigInt(b.qty);
    });
    const source =
      sources.find((b) => now.has(b.id) && b.state.tapped === g.state.tapped) ??
      sources.find((b) => now.has(b.id)) ??
      sources[0];
    if (source) regroups.push({ kind: 'split', group: g.id, from: source.id });
  }

  for (const b of before.battlefield) {
    if (now.has(b.id)) continue;
    const into = after.battlefield.find((g) => {
      const old = was.get(g.id);
      return (
        old !== undefined &&
        keyOf(g) === keyOf(b) &&
        BigInt(g.qty) > BigInt(old.qty) &&
        g.state.tapped === b.state.tapped
      );
    });
    if (into) regroups.push({ kind: 'merge', group: b.id, into: into.id });
  }
  return regroups;
}

interface ShownTile {
  group: GroupId;
  part: string | undefined;
  qty: string;
  tapped: boolean;
  rect: DOMRect;
  place: Point;
  el: HTMLElement;
}

interface Point {
  x: number;
  y: number;
}

function placeOf(el: HTMLElement): Point {
  let x = el.offsetWidth / 2;
  let y = el.offsetHeight / 2;
  for (let node: HTMLElement | null = el; node; node = node.offsetParent as HTMLElement | null) {
    x += node.offsetLeft;
    y += node.offsetTop;
  }
  return { x, y };
}

function shownTiles(): ShownTile[] {
  return [...document.querySelectorAll<HTMLElement>('.seat .bf-tile[data-group-id]')].map((el) => ({
    group: Number(el.dataset.groupId),
    part: el.dataset.part,
    qty: el.dataset.qty ?? '',
    tapped: el.classList.contains('tapped'),
    rect: el.getBoundingClientRect(),
    place: placeOf(el),
    el,
  }));
}

export interface RegroupPlan {
  splits: { group: GroupId; from: Point }[];
  merges: { into: GroupId; from: DOMRect; ghost: HTMLElement }[];
  places: Map<GroupId, Point>;
}

export function planRegroups(regroups: Regroup[], after: FullView): RegroupPlan {
  const tiles = shownTiles();
  const plan: RegroupPlan = { splits: [], merges: [], places: new Map() };
  for (const t of tiles) {
    if (t.part === undefined) plan.places.set(t.group, t.place);
  }
  for (const r of regroups) {
    if (r.kind === 'split') {
      const g = after.battlefield.find((a) => a.id === r.group);
      const ofSource = tiles.filter((t) => t.group === r.from);
      const start =
        ofSource.find((t) => t.part !== undefined && t.qty === g?.qty) ??
        ofSource.find((t) => t.part !== undefined && t.tapped === g?.state.tapped) ??
        ofSource.find((t) => t.part === undefined);
      if (start) plan.splits.push({ group: r.group, from: start.place });
      continue;
    }
    const leaving = tiles.find((t) => t.group === r.group && t.part === undefined);
    if (!leaving) continue;
    const ghost = leavingCopy(leaving.el);
    plan.merges.push({ into: r.into, from: leaving.rect, ghost });
  }
  return plan;
}

function leavingCopy(tile: HTMLElement): HTMLElement {
  const ghost = document.createElement('div');
  ghost.className = tile.classList.contains('tapped')
    ? 'bf-tile tap-ghost tapped'
    : 'bf-tile tap-ghost';
  const style = getComputedStyle(tile);
  ghost.style.setProperty('--tile-w', style.getPropertyValue('--tile-w'));
  ghost.style.setProperty('--tile-h', style.getPropertyValue('--tile-h'));
  ghost.style.width = `${tile.offsetWidth.toString()}px`;
  ghost.style.fontSize = style.fontSize;
  const rot = tile.querySelector('.rot');
  if (rot) {
    const card = rot.cloneNode(true) as HTMLElement;
    for (const layer of card.querySelectorAll('.ly')) layer.remove();
    ghost.appendChild(card);
  }
  return ghost;
}

const tileOf = (group: GroupId) =>
  document.querySelector<HTMLElement>(
    `.seat .bf-tile[data-group-id="${group.toString()}"]:not([data-part])`,
  );

export function playRegroups(plan: RegroupPlan): Promise<void> {
  const done: Promise<unknown>[] = [];
  const easing = 'cubic-bezier(0.2, 0.8, 0.2, 1)';
  const slide = (tile: HTMLElement, from: Point) => {
    const to = placeOf(tile);
    const dx = from.x - to.x;
    const dy = from.y - to.y;
    if (Math.abs(dx) < 1 && Math.abs(dy) < 1) return;
    const motion = tile.animate(
      [{ translate: `${dx.toFixed(1)}px ${dy.toFixed(1)}px` }, { translate: '0 0' }],
      { duration: REGROUP_MS, easing },
    );
    done.push(motion.finished.catch(() => undefined));
  };
  const split = new Set(plan.splits.map((s) => s.group));
  for (const s of plan.splits) {
    const tile = tileOf(s.group);
    if (tile) slide(tile, s.from);
  }
  if (plan.splits.length > 0 || plan.merges.length > 0) {
    for (const [group, from] of plan.places) {
      const tile = split.has(group) ? null : tileOf(group);
      if (tile) slide(tile, from);
    }
  }
  for (const merge of plan.merges) {
    const tile = tileOf(merge.into);
    const ghost = merge.ghost;
    if (!tile) continue;
    ghost.style.left = `${merge.from.left.toString()}px`;
    ghost.style.top = `${merge.from.top.toString()}px`;
    document.body.appendChild(ghost);
    const to = tile.getBoundingClientRect();
    const dx = to.left + to.width / 2 - (merge.from.left + merge.from.width / 2);
    const dy = to.top + to.height / 2 - (merge.from.top + merge.from.height / 2);
    const flight = ghost.animate(
      [
        { translate: '0 0', opacity: 1 },
        { translate: `${dx.toFixed(1)}px ${dy.toFixed(1)}px`, opacity: 1, offset: 0.8 },
        { translate: `${dx.toFixed(1)}px ${dy.toFixed(1)}px`, opacity: 0 },
      ],
      { duration: REGROUP_MS, easing },
    );
    done.push(
      flight.finished
        .catch(() => undefined)
        .finally(() => {
          ghost.remove();
        }),
    );
  }
  return Promise.all(done).then(() => undefined);
}
