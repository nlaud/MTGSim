import type { FullView } from '../../generated/FullView';
import type { GroupId } from '../../generated/GroupId';

export const TAP_DURATION_MS = 250;
/** A card that joins a pile flies there while it turns, a little slower than a turn alone. */
export const JOIN_DURATION_MS = 360;

/**
 * A battlefield tile that tapped or untapped between two views without a tile of its own
 * to turn: a new group, or objects that joined a pile that was already there.
 */
export interface TapChange {
  groupId: GroupId;
  toTapped: boolean;
  /**
   * When the objects joined an existing pile, the group they came from. Its tile flies onto
   * the pile while it turns. Without it, the new tile turns in place.
   */
  from?: GroupId;
}

type Group = FullView['battlefield'][number];

const keyOf = (g: Group) => `${g.state.controller.toString()}|${JSON.stringify(g.state.kind)}`;

/**
 * Finds the tiles that tapped or untapped as new groups or by joining a pile. Tapping part
 * of a pile, or merging piles again, gives the objects a new group or moves them into an old
 * one, so there is no tile whose quarter turn shows it. A tile that keeps its id and its
 * objects turns with a CSS transition instead.
 */
export function findTapChanges(before: FullView, after: FullView): TapChange[] {
  const oldById = new Map(before.battlefield.map((g) => [g.id, g]));
  const changes: TapChange[] = [];

  for (const g of after.battlefield) {
    const key = keyOf(g);
    const old = oldById.get(g.id);
    const qty = BigInt(g.qty);
    const grewBy = old ? qty - BigInt(old.qty) : qty;
    if (old) {
      // A tile that kept its id and turned uses its CSS transition, and one that did not
      // turn and did not grow has nothing new to show.
      if (old.state.tapped !== g.state.tapped || grewBy <= 0n) continue;
    }

    // The objects came from groups of the same card in the other state that shrank or left.
    const source = before.battlefield.find((b) => {
      if (keyOf(b) !== key || b.state.tapped === g.state.tapped) return false;
      const now = after.battlefield.find((a) => a.id === b.id);
      return !now || BigInt(now.qty) < BigInt(b.qty) || now.state.tapped !== b.state.tapped;
    });
    if (!source) continue;

    if (old) {
      changes.push({ groupId: g.id, toTapped: g.state.tapped, from: source.id });
    } else {
      changes.push({ groupId: g.id, toTapped: g.state.tapped });
    }
  }
  return changes;
}

/** The box of every battlefield tile, by group id, to fly a joining card from. */
export function measureTiles(): Map<GroupId, DOMRect> {
  const rects = new Map<GroupId, DOMRect>();
  for (const tile of document.querySelectorAll<HTMLElement>('.bf-tile[data-group-id]')) {
    if (tile.dataset.part) continue;
    rects.set(Number(tile.dataset.groupId), tile.getBoundingClientRect());
  }
  return rects;
}

/**
 * Turns each changed tile a quarter turn from its old state to its new one. A card that
 * joined a pile flies from its old place onto the pile while it turns.
 */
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

    // A copy of the pile's front card, in the old tile's place, flies onto the pile.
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
