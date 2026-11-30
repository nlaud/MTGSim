/**
 * Layout helpers for 3-seat and 4-seat multiplayer tables.
 */

/**
 * Returns the opponent seats in turn order, starting immediately after the viewer seat
 * and proceeding clockwise (left to right in the top opponent row).
 *
 * For a 2-seat game:
 *   viewer 0 -> [1]
 *   viewer 1 -> [0]
 *
 * For a 3-seat game:
 *   viewer 0 -> [1, 2]
 *   viewer 1 -> [2, 0]
 *   viewer 2 -> [0, 1]
 *
 * For a 4-seat game:
 *   viewer 0 -> [1, 2, 3]
 *   viewer 1 -> [2, 3, 0]
 *   viewer 2 -> [3, 0, 1]
 *   viewer 3 -> [0, 1, 2]
 */
export function opponentSeatsInTurnOrder(viewerSeat: number, playerCount: number): number[] {
  if (playerCount <= 1) return [];
  const normalizedViewer = ((viewerSeat % playerCount) + playerCount) % playerCount;
  const opponents: number[] = [];
  for (let i = 1; i < playerCount; i++) {
    opponents.push((normalizedViewer + i) % playerCount);
  }
  return opponents;
}

/** Whether a game has 3 or more seats, using the multiplayer top-row layout. */
export function isMultiplayer(playerCount: number): boolean {
  return playerCount > 2;
}

/** The number of opponent columns in the top row. */
export function opponentColumnCount(playerCount: number): number {
  if (playerCount <= 1) return 0;
  return playerCount > 2 ? playerCount - 1 : 1;
}
