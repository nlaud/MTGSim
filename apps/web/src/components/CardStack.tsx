import type { ReactNode } from 'react';
import { getStackLayers, MAX_STACKED_COPIES, STACK_STEP_PX } from './cardStackUtils';

export interface CardStackProps {
  count?: string | number;
  maxStackedCopies?: number;
  stepPx?: number;
  className?: string;
  front: ReactNode;
  renderBack?: (index: number) => ReactNode;
  backClassName?: string | ((index: number) => string);
  countBadge?: ReactNode;
}

/**
 * Shared card stacking component for deck view, battlefield piles, and hotseat hands.
 * Draws at most 4 overlapping copies. When a pile holds more than 4, shows the count number.
 */
export function CardStack({
  count = 1,
  maxStackedCopies = MAX_STACKED_COPIES,
  stepPx = STACK_STEP_PX,
  className = 'stack',
  front,
  renderBack,
  backClassName = 'stack-back',
  countBadge,
}: CardStackProps) {
  const layers = getStackLayers(count, maxStackedCopies);

  return (
    <div className={className} style={{ paddingTop: `${((layers - 1) * stepPx).toString()}px` }}>
      {Array.from({ length: layers - 1 }, (_, i) => {
        const cls = typeof backClassName === 'function' ? backClassName(i) : backClassName;
        return (
          <div
            key={i}
            className={cls}
            style={{ top: `${(i * stepPx).toString()}px` }}
            aria-hidden="true"
          >
            {renderBack ? renderBack(i) : null}
          </div>
        );
      })}
      <div className="stack-front">
        {front}
        {countBadge}
      </div>
    </div>
  );
}
