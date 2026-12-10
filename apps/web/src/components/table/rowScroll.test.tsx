import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { rowOverflows, useRowScroll } from './rowScroll';

/** Gives an element the layout box jsdom does not compute. */
function box(el: HTMLElement | null, left: number, width: number) {
  if (!el) return;
  Object.defineProperty(el, 'offsetLeft', { value: left, configurable: true });
  Object.defineProperty(el, 'offsetWidth', { value: width, configurable: true });
}

/** A row 300px wide with 18px of padding, and tiles 100px wide with 20px between them. */
function Row({ tiles }: { tiles: number }) {
  const ref = useRowScroll();
  return (
    <div
      data-testid="row"
      style={{ padding: '0 18px' }}
      ref={(el) => {
        if (el) Object.defineProperty(el, 'clientWidth', { value: 300, configurable: true });
        ref(el);
      }}
    >
      {Array.from({ length: tiles }, (_, i) => (
        <div
          key={i}
          ref={(el) => {
            box(el, 18 + i * 120, 100);
          }}
        >
          Tile
        </div>
      ))}
    </div>
  );
}

describe('rowOverflows', () => {
  it('is false for a row whose tiles fit, and for an empty row', () => {
    const { unmount } = render(<Row tiles={2} />);
    expect(rowOverflows(screen.getByTestId('row'))).toBe(false);
    unmount();
    render(<Row tiles={0} />);
    expect(rowOverflows(screen.getByTestId('row'))).toBe(false);
  });

  it('is true for a row whose tiles take more than its width', () => {
    render(<Row tiles={3} />);
    expect(rowOverflows(screen.getByTestId('row'))).toBe(true);
  });

  it('leaves out how a tile is drawn, such as a card that turns', () => {
    render(<Row tiles={2} />);
    const row = screen.getByTestId('row');
    // A turned card covers more room on screen, but its tile keeps its box in the layout.
    const tile = row.firstElementChild as HTMLElement;
    tile.style.rotate = '45deg';
    expect(rowOverflows(row)).toBe(false);
  });
});

describe('useRowScroll', () => {
  it('marks only a row whose tiles do not fit', () => {
    const { unmount } = render(<Row tiles={2} />);
    expect(screen.getByTestId('row').hasAttribute('data-scrolls')).toBe(false);
    unmount();
    render(<Row tiles={3} />);
    expect(screen.getByTestId('row').hasAttribute('data-scrolls')).toBe(true);
  });
});
