import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { useSidewaysWheel } from './useSidewaysWheel';

function Strip({ cards, className = 'hand' }: { cards: number; className?: string }) {
  useSidewaysWheel();
  return (
    <div
      className={className}
      data-testid="strip"
      ref={(el) => {
        if (!el) return;
        Object.defineProperty(el, 'clientWidth', { value: 300, configurable: true });
        Object.defineProperty(el, 'scrollWidth', { value: cards * 100, configurable: true });
      }}
    >
      <button>Card</button>
    </div>
  );
}

describe('useSidewaysWheel', () => {
  it('scrolls a strip that is too wide with a plain wheel', () => {
    render(<Strip cards={9} />);
    const free = fireEvent.wheel(screen.getByText('Card'), { deltaY: 120 });
    expect(free).toBe(false);
    expect(screen.getByTestId('strip').scrollLeft).toBe(120);
  });

  it('leaves a strip that fits, zooming and sideways wheels alone', () => {
    const { rerender } = render(<Strip cards={2} />);
    const card = screen.getByText('Card');
    expect(fireEvent.wheel(card, { deltaY: 120 })).toBe(true);
    rerender(<Strip cards={9} />);
    expect(fireEvent.wheel(card, { deltaY: 120, ctrlKey: true })).toBe(true);
    expect(fireEvent.wheel(card, { deltaX: 50, deltaY: 120 })).toBe(true);
    expect(screen.getByTestId('strip').scrollLeft).toBe(0);
  });

  it('scrolls a row of tiles only when its tiles do not fit', () => {
    // A card that turns reaches past a row whose tiles fit. That row does not scroll.
    render(<Strip cards={9} className="row" />);
    const card = screen.getByText('Card');
    expect(fireEvent.wheel(card, { deltaY: 120 })).toBe(true);
    expect(screen.getByTestId('strip').scrollLeft).toBe(0);
    // rowScroll.ts marks a row whose tiles do not fit.
    screen.getByTestId('strip').setAttribute('data-scrolls', '');
    expect(fireEvent.wheel(card, { deltaY: 120 })).toBe(false);
    expect(screen.getByTestId('strip').scrollLeft).toBe(120);
  });
});
