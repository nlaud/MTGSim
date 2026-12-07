/** The pawprint symbols the chosen modes add up to (rule 700.2i). */
export function pawprintsUsed(modePawprints: readonly number[], picked: readonly number[]): number {
  return picked.reduce((sum, index) => sum + (modePawprints[index] ?? 0), 0);
}

/** How many pawprints are left to spend, or `null` when the spell has no pawprint budget. */
export function pawprintsLeft(
  budget: number | null,
  modePawprints: readonly number[],
  picked: readonly number[],
): number | null {
  return budget === null ? null : budget - pawprintsUsed(modePawprints, picked);
}
