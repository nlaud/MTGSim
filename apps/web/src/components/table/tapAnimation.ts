import type { FullView } from '../../generated/FullView';
import type { GroupId } from '../../generated/GroupId';

export const TAP_DURATION_MS = 250;

/** A battlefield tile that turned, as a new group, between two views. */
export interface TapChange {
  groupId: GroupId;
  toTapped: boolean;
}

/**
 * Finds the tiles that tapped or untapped as new groups. Tapping part of a pile, or merging
 * piles again, gives the objects a new group id, so the tile is new and its quarter turn has
 * no old state to turn from. A tile that keeps its id turns with a CSS transition instead.
 */
export function findTapChanges(before: FullView, after: FullView): TapChange[] {
  const count = (view: FullView) => {
    const tapped = new Map<string, bigint>();
    const untapped = new Map<string, bigint>();
    for (const g of view.battlefield) {
      const key = `${g.state.controller.toString()}|${JSON.stringify(g.state.kind)}`;
      const map = g.state.tapped ? tapped : untapped;
      map.set(key, (map.get(key) ?? 0n) + BigInt(g.qty));
    }
    return { tapped, untapped };
  };
  const was = count(before);
  const now = count(after);
  const oldIds = new Set(before.battlefield.map((g) => g.id));

  const changes: TapChange[] = [];
  for (const g of after.battlefield) {
    if (oldIds.has(g.id)) continue;
    const key = `${g.state.controller.toString()}|${JSON.stringify(g.state.kind)}`;
    const tappedGrew = (now.tapped.get(key) ?? 0n) > (was.tapped.get(key) ?? 0n);
    const untappedGrew = (now.untapped.get(key) ?? 0n) > (was.untapped.get(key) ?? 0n);
    if (g.state.tapped && tappedGrew && (was.untapped.get(key) ?? 0n) > 0n) {
      changes.push({ groupId: g.id, toTapped: true });
    } else if (!g.state.tapped && untappedGrew && (was.tapped.get(key) ?? 0n) > 0n) {
      changes.push({ groupId: g.id, toTapped: false });
    }
  }
  return changes;
}

/** Turns each changed tile a quarter turn from its old state to its new one. */
export function playTapChanges(changes: TapChange[]): void {
  for (const change of changes) {
    const rot = document.querySelector<HTMLElement>(
      `.bf-tile[data-group-id="${change.groupId.toString()}"] .rot`,
    );
    if (!rot) continue;
    // The turn alone animates: the tapped tile's inward shift comes from its style.
    const upright = '0deg';
    const turned = '90deg';
    rot.animate(
      [
        { rotate: change.toTapped ? upright : turned },
        { rotate: change.toTapped ? turned : upright },
      ],
      { duration: TAP_DURATION_MS, easing: 'ease' },
    );
  }
}
