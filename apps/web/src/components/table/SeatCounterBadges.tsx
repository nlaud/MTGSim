import type { CounterKind } from '../../generated/CounterKind';
import type { Qty } from '../../generated/Qty';
import { formatQty } from '../cardStackUtils';

export interface SeatCounterBadgesProps {
  seatName: string;
  counters?: Partial<Record<CounterKind, Qty>> | undefined;
}

interface BadgeSpec {
  kind: 'poison' | 'energy' | 'experience' | 'ticket' | 'rad';
  label: string;
  short: string;
  symbol: string;
  lethalAt?: bigint;
  /** What the counters do, when their name does not say it. */
  note?: string;
}

const BADGES: readonly BadgeSpec[] = [
  { kind: 'poison', label: 'poison', short: 'Poison', symbol: '☠', lethalAt: 10n },
  { kind: 'energy', label: 'energy', short: 'Energy', symbol: '⚡' },
  { kind: 'experience', label: 'experience', short: 'Exp', symbol: '★' },
  { kind: 'ticket', label: 'ticket', short: 'Tickets', symbol: '🎟' },
  {
    kind: 'rad',
    label: 'rad',
    short: 'Rad',
    symbol: '☢',
    note: 'at the start of their first main phase they mill that many cards and lose 1 life for each nonland card',
  },
];

/**
 * Arena-style seat-header badges for the counters a player has (rule 122.1).
 * Only counter kinds with a positive count are shown.
 */
export function SeatCounterBadges({ seatName, counters }: SeatCounterBadgesProps) {
  if (!counters) return null;
  const shown = BADGES.flatMap((spec) => {
    const raw = counters[spec.kind];
    if (raw === undefined) return [];
    const value = BigInt(raw);
    if (value <= 0n) return [];
    return [{ spec, raw, value }];
  });

  if (shown.length === 0) return null;

  return (
    <div className="seat-counter-badges" aria-label={`${seatName}'s counters`}>
      {shown.map(({ spec, raw, value }) => {
        const isLethal = spec.lethalAt !== undefined && value >= spec.lethalAt;
        const isDanger = spec.lethalAt !== undefined && value >= spec.lethalAt - 3n;
        const countText = formatQty(raw);
        const unit = value === 1n ? 'counter' : 'counters';
        const limitText = spec.lethalAt !== undefined ? `/${spec.lethalAt.toString()}` : '';
        const title = `${seatName} has ${countText} ${spec.label} ${unit}${isLethal ? ' (lethal)' : ''}${spec.note ? `: ${spec.note}` : ''}`;
        return (
          <span
            key={spec.kind}
            className={[
              'counter-badge',
              `counter-${spec.kind}`,
              isLethal ? 'lethal' : isDanger ? 'danger' : '',
            ]
              .filter(Boolean)
              .join(' ')}
            data-counter={spec.kind}
            role="status"
            aria-label={title}
            title={title}
          >
            <span className="counter-badge-icon" aria-hidden="true">
              {spec.symbol}
            </span>
            <span className="counter-badge-name">{spec.short}</span>
            <b className="counter-badge-qty">
              {countText}
              {limitText && <span className="counter-badge-limit">{limitText}</span>}
            </b>
          </span>
        );
      })}
    </div>
  );
}
