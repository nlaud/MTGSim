export function opponentSeatsInTurnOrder(viewerSeat: number, playerCount: number): number[] {
  if (playerCount <= 1) return [];
  const normalizedViewer = ((viewerSeat % playerCount) + playerCount) % playerCount;
  const opponents: number[] = [];
  for (let i = 1; i < playerCount; i++) {
    opponents.push((normalizedViewer + i) % playerCount);
  }
  return opponents;
}

export function isMultiplayer(playerCount: number): boolean {
  return playerCount > 2;
}

export function opponentColumnCount(playerCount: number): number {
  if (playerCount <= 1) return 0;
  return playerCount > 2 ? playerCount - 1 : 1;
}
