import type { Qty } from '../../generated/Qty';
import { formatQty } from '../cardStackUtils';

const MOST_BACKS = 7;

interface HandBacksProps {
  seatName: string;
  count: Qty;
}

export function HandBacks({ seatName, count }: HandBacksProps) {
  const total = BigInt(count);
  const shown = Number(total < BigInt(MOST_BACKS) ? total : BigInt(MOST_BACKS));
  const more = total - BigInt(shown);
  const label = `${formatQty(count)} ${total === 1n ? 'card' : 'cards'} in hand`;
  return (
    <span className="hand-count" role="img" aria-label={`${seatName}: ${label}`} title={label}>
      {total === 0n ? (
        <span className="hand-back empty" />
      ) : (
        Array.from({ length: shown }, (_, i) => <span key={i} className="hand-back" />)
      )}
      {more > 0n && <span className="hand-more">+{formatQty(more.toString())}</span>}
    </span>
  );
}
