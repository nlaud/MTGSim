import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { CardDetail } from '../../generated/CardDetail';
import { SeatBattlefield } from './SeatBattlefield';

const cardCache: Record<string, CardDetail> = {};

describe('SeatBattlefield', () => {
  const defaultProps = {
    seatIndex: 1,
    seatName: 'Seat 2',
    life: '40',
    handCount: '7',
    isViewer: false,
    isSandbox: false,
    battlefield: [],
    libraryCount: '92',
    graveyard: [],
    cardCache,
  };

  it('renders standard 2-seat layout when playerCount is 2', () => {
    const { container } = render(<SeatBattlefield {...defaultProps} playerCount={2} />);
    const seatEl = container.querySelector('.seat');
    expect(seatEl).toBeInTheDocument();
    // 2-seat layout renders traditional who and separate zones outside who
    expect(container.querySelector('.who')).toBeInTheDocument();
    expect(container.querySelector('.seat-header')).not.toBeInTheDocument();
    expect(container.querySelector('.zones')).toBeInTheDocument();
  });

  it('renders compact header for multiplayer layout when playerCount is 3 or 4', () => {
    const { container } = render(<SeatBattlefield {...defaultProps} playerCount={4} />);
    const header = container.querySelector('.seat-header');
    expect(header).toBeInTheDocument();
    expect(header).toHaveClass('who');
    // Zones (library & graveyard) are inside seat-header
    expect(header?.querySelector('.zones')).toBeInTheDocument();
    // The commander parts of the header have their slots
    expect(header?.querySelector('.seat-commander-damage')).toBeInTheDocument();
    expect(header?.querySelector('.seat-command-zone')).toBeInTheDocument();
  });

  it('shows a seat that left the game without its empty piles', () => {
    const { container } = render(
      <SeatBattlefield {...defaultProps} playerCount={4} hasLeft={true} />,
    );
    const header = container.querySelector('.seat-header');
    expect(header).toHaveClass('left');
    expect(screen.getByText('Left the game')).toBeInTheDocument();
    expect(header?.querySelector('.seat-header-right')).toBeNull();
    expect(header?.querySelector('.zones')).toBeNull();
  });

  it('displays active turn indicator when isActivePlayer is true in multiplayer', () => {
    const { container } = render(
      <SeatBattlefield {...defaultProps} playerCount={4} isActivePlayer={true} />,
    );
    const header = container.querySelector('.seat-header');
    expect(header).toHaveClass('active-player');
    expect(screen.queryByText('Turn')).toBeNull();
    expect(screen.getByText('Active player')).toHaveClass('sr-only');
  });

  it('displays deciding indicator when isMustDecide is true in multiplayer', () => {
    const { container } = render(
      <SeatBattlefield {...defaultProps} playerCount={4} isMustDecide={true} />,
    );
    const header = container.querySelector('.seat-header');
    expect(header).toHaveClass('must-decide');
    expect(screen.queryByText('Choosing')).toBeNull();
    expect(screen.getByText('Must decide')).toHaveClass('sr-only');
  });

  it('applies danger outline when isAttackCandidate is true and handles click', () => {
    const onPlayerTargetClick = vi.fn();
    const { container } = render(
      <SeatBattlefield
        {...defaultProps}
        playerCount={4}
        isAttackCandidate={true}
        onPlayerTargetClick={onPlayerTargetClick}
      />,
    );
    const header = container.querySelector('.seat-header');
    expect(header).toHaveClass('target-legal');
    expect(header).toHaveClass('attack-target');
    expect(header).toHaveAttribute('role', 'button');

    expect(header).toBeInTheDocument();
    if (header) {
      fireEvent.click(header);
    }
    expect(onPlayerTargetClick).toHaveBeenCalledWith(1);
  });

  it('renders poison, energy and experience counter badges in seat headers', () => {
    const counters = { poison: '4', energy: '2', experience: '1' } as const;
    const { rerender } = render(
      <SeatBattlefield {...defaultProps} playerCount={2} counters={counters} />,
    );
    expect(
      screen.getByRole('status', { name: 'Seat 2 has 4 poison counters' }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('status', { name: 'Seat 2 has 2 energy counters' }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('status', { name: 'Seat 2 has 1 experience counter' }),
    ).toBeInTheDocument();

    rerender(<SeatBattlefield {...defaultProps} playerCount={4} counters={counters} />);
    expect(
      screen.getByRole('status', { name: 'Seat 2 has 4 poison counters' }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('status', { name: 'Seat 2 has 2 energy counters' }),
    ).toBeInTheDocument();
    expect(
      screen.getByRole('status', { name: 'Seat 2 has 1 experience counter' }),
    ).toBeInTheDocument();
  });
});
