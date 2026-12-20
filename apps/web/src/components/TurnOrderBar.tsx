import { useState } from 'react';
import type { OrderRow } from '../generated/OrderRow';
import { intervalText, plusMinus, shares } from './chartMath';
import { formatPercent, ordinal } from './runFormat';

interface TurnOrderBarProps {
  rows: OrderRow[];
  players: number;
}

function positionName(position: number, players: number): string {
  if (players !== 2) return `${ordinal(position)} to play`;
  return position === 1 ? 'On the play' : 'On the draw';
}

function positionColor(index: number, count: number): string {
  const lightness = count > 1 ? 0.8 - (0.3 * index) / (count - 1) : 0.7;
  return `oklch(${lightness.toFixed(3)} 0.1 195)`;
}

export function TurnOrderBar({ rows, players }: TurnOrderBarProps) {
  const [active, setActive] = useState<number | null>(null);
  const winShares = shares(rows.map((o) => o.wins));
  const classOf = (position: number, base: string) =>
    active === position ? `${base} active` : base;

  return (
    <div className={active === null ? 'turn-order' : 'turn-order has-active'}>
      <div className="chart-head">
        <h3>Turn order</h3>
      </div>
      <div className="order-bar">
        {rows.map((o, i) => (
          <div
            key={o.position}
            className={classOf(o.position, 'order-segment')}
            style={{ flexGrow: winShares[i] ?? 0, background: positionColor(i, rows.length) }}
            data-position={o.position}
            title={`${positionName(o.position, players)}: ${o.wins.toString()} wins`}
            onPointerEnter={() => {
              setActive(o.position);
            }}
            onPointerLeave={() => {
              setActive(null);
            }}
          />
        ))}
      </div>
      <ul className="chart-key">
        {rows.map((o, i) => (
          <li key={o.position}>
            <div
              className={classOf(o.position, 'key-entry')}
              data-position={o.position}
              title={`${positionName(o.position, players)}: ${intervalText({ low: o.win_ci_low, high: o.win_ci_high })}`}
              onPointerEnter={() => {
                setActive(o.position);
              }}
              onPointerLeave={() => {
                setActive(null);
              }}
            >
              <i className="swatch" style={{ background: positionColor(i, rows.length) }} />
              <span className="key-name">{positionName(o.position, players)}</span>
              <span className="key-rate">{formatPercent(o.win_rate)}</span>
              <span className="key-interval">
                {plusMinus(o.win_rate, { low: o.win_ci_low, high: o.win_ci_high })}
              </span>
            </div>
          </li>
        ))}
      </ul>
    </div>
  );
}
