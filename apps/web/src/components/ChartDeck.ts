import type { SubjectStats } from '../generated/SubjectStats';

export interface ChartDeck {
  stats: SubjectStats;
  name: string;
  color: string;
}
