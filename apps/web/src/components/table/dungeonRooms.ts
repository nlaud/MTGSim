import type { DungeonView } from '../../generated/DungeonView';

/** The rooms of a dungeon with how deep each one is, topmost first (rule 309.4). */
export function roomDepths(dungeon: DungeonView): number[] {
  const depth = dungeon.rooms.map(() => 0);
  dungeon.rooms.forEach((room, index) => {
    for (const exit of room.exits) {
      depth[exit] = Math.max(depth[exit] ?? 0, (depth[index] ?? 0) + 1);
    }
  });
  return depth;
}

/** The rooms the player may move the venture marker into now, or none. */
export function chooseableRooms(
  dungeon: DungeonView,
  choice: { dungeon: number; options: readonly number[] } | null,
): readonly number[] {
  return choice !== null && choice.dungeon === dungeon.group ? choice.options : [];
}
