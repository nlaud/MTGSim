import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { HandBacks } from './HandBacks';

describe('HandBacks', () => {
  it('shows one card back for each card in hand and no text', () => {
    const { container } = render(<HandBacks seatName="Seat 2" count="4" />);
    expect(container.querySelectorAll('.hand-back')).toHaveLength(4);
    expect(container).toHaveTextContent('');
    expect(screen.getByRole('img', { name: 'Seat 2: 4 cards in hand' })).toHaveAttribute(
      'title',
      '4 cards in hand',
    );
  });

  it('shows seven backs and the rest as a number when the hand is bigger', () => {
    const { container } = render(<HandBacks seatName="Seat 2" count="12" />);
    expect(container.querySelectorAll('.hand-back')).toHaveLength(7);
    expect(container).toHaveTextContent('+5');
    expect(screen.getByRole('img')).toHaveAttribute('aria-label', 'Seat 2: 12 cards in hand');
  });

  it('shows seven backs and no number for a hand of seven', () => {
    const { container } = render(<HandBacks seatName="Seat 2" count="7" />);
    expect(container.querySelectorAll('.hand-back')).toHaveLength(7);
    expect(container).not.toHaveTextContent('+');
  });

  it('shows an empty slot for an empty hand and says it in singular for one card', () => {
    const empty = render(<HandBacks seatName="Seat 2" count="0" />);
    expect(empty.container.querySelectorAll('.hand-back.empty')).toHaveLength(1);
    expect(screen.getByRole('img')).toHaveAttribute('title', '0 cards in hand');
    empty.unmount();
    render(<HandBacks seatName="Seat 2" count="1" />);
    expect(screen.getByRole('img')).toHaveAttribute('title', '1 card in hand');
  });
});
