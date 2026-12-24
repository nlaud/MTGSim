const SECTOR_NAMES = ['Alpha', 'Beta', 'Gamma'] as const;

export function sectorName(sector: number): string {
  return SECTOR_NAMES[sector] ?? `Sector ${(sector + 1).toString()}`;
}
