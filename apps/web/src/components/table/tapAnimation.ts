import type { FullView } from '../../generated/FullView';
import type { GroupId } from '../../generated/GroupId';
import { kindKey } from './zoneAnimation';

export const TAP_DURATION_MS = 250;
export const JOIN_DURATION_MS = 360;

export interface TapChange {
  groupId: GroupId;
  toTapped: boolean;
  from?: GroupId;
}

type Group = FullView['battlefield'][number];

const keyOf = (g: Group) => `${g.state.controller.toString()}|${JSON.stringify(g.state.kind)}`;

export function findTapChanges(
  before: FullView,
  after: FullView,
  shown?: ReadonlyMap<string, ShownTaps>,
): TapChange[] {
  const oldById = new Map(before.battlefield.map((g) => [g.id, g]));
  const changes: TapChange[] = [];
  const wanted = new Map<string, ShownTaps>();
  for (const g of after.battlefield) {
    const key = shownKey(g.state.controller, kindKey(g.state.kind));
    const counts = wanted.get(key) ?? { tapped: 0n, untapped: 0n };
    if (g.state.tapped) counts.tapped += BigInt(g.qty);
    else counts.untapped += BigInt(g.qty);
    wanted.set(key, counts);
  }
  const alreadyShown = (g: Group) => {
    const key = shownKey(g.state.controller, kindKey(g.state.kind));
    const was = shown?.get(key);
    const now = wanted.get(key);
    if (!was || !now) return false;
    return g.state.tapped ? was.tapped >= now.tapped : was.untapped >= now.untapped;
  };

  for (const g of after.battlefield) {
    const key = keyOf(g);
    const old = oldById.get(g.id);
    const qty = BigInt(g.qty);
    const grewBy = old ? qty - BigInt(old.qty) : qty;
    if (old) {
      if (old.state.tapped !== g.state.tapped || grewBy <= 0n) continue;
    }

    const source = before.battlefield.find((b) => {
      if (keyOf(b) !== key || b.state.tapped === g.state.tapped) return false;
      const now = after.battlefield.find((a) => a.id === b.id);
      return !now || BigInt(now.qty) < BigInt(b.qty) || now.state.tapped !== b.state.tapped;
    });
    if (!source || alreadyShown(g)) continue;

    if (old) {
      changes.push({ groupId: g.id, toTapped: g.state.tapped, from: source.id });
    } else {
      changes.push({ groupId: g.id, toTapped: g.state.tapped });
    }
  }
  return changes;
}

export interface ShownTaps {
  tapped: bigint;
  untapped: bigint;
}

const shownKey = (seat: number, kind: string | undefined) => `${seat.toString()}|${kind ?? ''}`;

export function measureShownTaps(): Map<string, ShownTaps> {
  const shown = new Map<string, ShownTaps>();
  for (const tile of document.querySelectorAll<HTMLElement>('.seat .bf-tile[data-qty]')) {
    const seat = tile.closest<HTMLElement>('.seat')?.dataset.seat;
    if (seat === undefined) continue;
    const key = shownKey(Number(seat), tile.dataset.kind);
    const counts = shown.get(key) ?? { tapped: 0n, untapped: 0n };
    const qty = BigInt(tile.dataset.qty ?? '0');
    if (tile.classList.contains('tapped')) counts.tapped += qty;
    else counts.untapped += qty;
    shown.set(key, counts);
  }
  return shown;
}

export function measureTiles(): Map<GroupId, DOMRect> {
  const rects = new Map<GroupId, DOMRect>();
  for (const tile of document.querySelectorAll<HTMLElement>('.bf-tile[data-group-id]')) {
    if (tile.dataset.part) continue;
    rects.set(Number(tile.dataset.groupId), tile.getBoundingClientRect());
  }
  return rects;
}

export function playTapChanges(changes: TapChange[], before: Map<GroupId, DOMRect>): void {
  const upright = '0deg';
  const turned = '90deg';
  for (const change of changes) {
    const tile = document.querySelector<HTMLElement>(
      `.bf-tile[data-group-id="${change.groupId.toString()}"]:not([data-part])`,
    );
    const rot = tile?.querySelector<HTMLElement>('.rot');
    if (!tile || !rot) continue;
    const start = change.toTapped ? upright : turned;
    const end = change.toTapped ? turned : upright;

    const fromRect = change.from === undefined ? undefined : before.get(change.from);
    if (!fromRect) {
      rot.animate([{ rotate: start }, { rotate: end }], {
        duration: TAP_DURATION_MS,
        easing: 'ease',
      });
      continue;
    }

    const ghost = document.createElement('div');
    ghost.className = 'bf-tile tap-ghost';
    const style = getComputedStyle(tile);
    ghost.style.setProperty('--tile-w', style.getPropertyValue('--tile-w'));
    ghost.style.setProperty('--tile-h', style.getPropertyValue('--tile-h'));
    ghost.style.width = `${tile.offsetWidth.toString()}px`;
    ghost.style.fontSize = style.fontSize;
    ghost.style.left = `${fromRect.left.toString()}px`;
    ghost.style.top = `${fromRect.top.toString()}px`;
    const card = rot.cloneNode(true) as HTMLElement;
    for (const layer of card.querySelectorAll('.ly')) layer.remove();
    ghost.appendChild(card);
    document.body.appendChild(ghost);

    const toRect = tile.getBoundingClientRect();
    const dx = toRect.left + toRect.width / 2 - (fromRect.left + fromRect.width / 2);
    const dy = toRect.top + toRect.height / 2 - (fromRect.top + fromRect.height / 2);
    const flight = ghost.animate(
      [{ translate: '0 0' }, { translate: `${dx.toFixed(1)}px ${dy.toFixed(1)}px` }],
      { duration: JOIN_DURATION_MS, easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)' },
    );
    card.animate([{ rotate: start }, { rotate: end }], {
      duration: JOIN_DURATION_MS,
      easing: 'ease',
    });
    void flight.finished.finally(() => {
      ghost.remove();
    });
  }
}
