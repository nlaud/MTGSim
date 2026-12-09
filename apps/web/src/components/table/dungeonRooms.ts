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

/** Where a room sits on the drawn dungeon card: grid lines, from 1, like CSS grid. */
export interface RoomPlace {
  row: number;
  rowSpan: number;
  colStart: number;
  colEnd: number;
  /** Where each arrow of the room leaves its bottom edge, as a part of the room's width. */
  exitAt: number[];
}

/** The grid of a drawn dungeon card: the width of each column and the place of each room. */
export interface DungeonLayout {
  rows: number;
  /** The widths of the columns, as parts of the card's width. */
  columns: number[];
  places: RoomPlace[];
}

const EPSILON = 1e-6;

/**
 * Lays the rooms out the way a dungeon card prints them: one row for each step down, the rooms
 * of a row side by side, each room under the rooms that lead to it. A room whose arrows skip a
 * row stands tall beside the rooms it skips.
 */
export function dungeonLayout(dungeon: DungeonView): DungeonLayout {
  const { rooms } = dungeon;
  const depth = roomDepths(dungeon);
  const rows = Math.max(0, ...depth) + 1;
  const depthOf = (i: number) => depth[i] ?? 0;
  const span = rooms.map((room, i) => {
    const below = room.exits.map(depthOf).filter((d) => d > depthOf(i));
    return (below.length > 0 ? Math.min(...below) : rows) - depthOf(i);
  });
  const parents: number[][] = rooms.map(() => []);
  rooms.forEach((room, i) => {
    for (const exit of room.exits) parents[exit]?.push(i);
  });
  const left = rooms.map(() => 0);
  const right = rooms.map(() => 1);
  const center = (i: number) => {
    const from = parents[i] ?? [];
    if (from.length === 0) return 0.5;
    return from.reduce((sum, p) => sum + ((left[p] ?? 0) + (right[p] ?? 1)) / 2, 0) / from.length;
  };

  for (let row = 0; row < rows; row++) {
    const indices = rooms.map((_, i) => i);
    const carried = indices
      .filter((i) => depthOf(i) < row && depthOf(i) + (span[i] ?? 1) > row)
      .sort((a, b) => (left[a] ?? 0) - (left[b] ?? 0));
    const fresh = indices
      .filter((i) => depthOf(i) === row)
      .sort((a, b) => center(a) - center(b) || a - b);
    if (fresh.length === 0) continue;
    // The width the rooms that started higher up leave free on this row.
    const segments: [number, number][] = [];
    let from = 0;
    for (const i of carried) {
      if ((left[i] ?? 0) > from + EPSILON) segments.push([from, left[i] ?? 0]);
      from = Math.max(from, right[i] ?? 1);
    }
    if (from < 1 - EPSILON) segments.push([from, 1]);
    if (segments.length === 0) segments.push([0, 1]);
    // Each new room goes in the free part under the rooms that lead to it.
    const groups: number[][] = segments.map(() => []);
    for (const i of fresh) {
      const c = center(i);
      let best = 0;
      segments.forEach(([a, b], s) => {
        const [ba, bb] = segments[best] ?? [0, 1];
        const distance = c < a ? a - c : c > b ? c - b : 0;
        const bestDistance = c < ba ? ba - c : c > bb ? c - bb : 0;
        if (distance < bestDistance) best = s;
      });
      groups[best]?.push(i);
    }
    segments.forEach(([a, b], s) => {
      const group = groups[s] ?? [];
      const width = (b - a) / Math.max(1, group.length);
      group.forEach((i, k) => {
        left[i] = a + k * width;
        right[i] = a + (k + 1) * width;
      });
    });
  }

  const edges = [...left, ...right]
    .map((x) => Math.round(x / EPSILON) * EPSILON)
    .filter((x, i, all) => all.findIndex((y) => Math.abs(y - x) < EPSILON) === i)
    .sort((a, b) => a - b);
  const line = (x: number) => edges.findIndex((y) => Math.abs(y - x) < EPSILON * 10) + 1;
  const columns = edges.slice(1).map((x, i) => x - (edges[i] ?? 0));
  const places = rooms.map((room, i) => {
    const a = left[i] ?? 0;
    const b = right[i] ?? 1;
    return {
      row: depthOf(i) + 1,
      rowSpan: span[i] ?? 1,
      colStart: line(a),
      colEnd: line(b),
      exitAt: room.exits.map((exit) => {
        const lo = Math.max(a, left[exit] ?? 0);
        const hi = Math.min(b, right[exit] ?? 1);
        return hi > lo ? ((lo + hi) / 2 - a) / (b - a) : 0.5;
      }),
    };
  });
  return { rows, columns, places };
}

/**
 * The printed text of each room's ability, read from the dungeon card's text: a line holds the
 * room's name, a separator and the ability, and may end with where its arrows lead.
 */
export function roomTexts(dungeon: DungeonView, oracleText: string | undefined): (string | null)[] {
  const byName = new Map<string, string>();
  for (const raw of (oracleText ?? '').split('\n')) {
    const line = raw.replace(/\s*\(Leads to:[^)]*\)\s*$/, '').trim();
    const match = /^(.+?)(?:\s*->[^:]*)?(?::\s|\s-\s|\s—\s)(.+)$/.exec(line);
    if (match?.[1] && match[2]) byName.set(match[1].trim(), match[2].trim());
  }
  return dungeon.rooms.map((room) => byName.get(room.name) ?? null);
}
