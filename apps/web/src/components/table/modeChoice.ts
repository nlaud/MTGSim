export function pawprintsUsed(modePawprints: readonly number[], picked: readonly number[]): number {
  return picked.reduce((sum, index) => sum + (modePawprints[index] ?? 0), 0);
}

export function pawprintsLeft(
  budget: number | null,
  modePawprints: readonly number[],
  picked: readonly number[],
): number | null {
  return budget === null ? null : budget - pawprintsUsed(modePawprints, picked);
}
