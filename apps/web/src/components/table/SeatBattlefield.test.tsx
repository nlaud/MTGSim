import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { CardDetail } from '../../generated/CardDetail';
import { SeatBattlefield } from './SeatBattlefield';
import { makeCardDetail, makeGroupView, makeObjectViewState } from './testGroups';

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
    expect(container.querySelector('.who')).toBeInTheDocument();
    expect(container.querySelector('.seat-header')).not.toBeInTheDocument();
    expect(container.querySelector('.zones')).toBeInTheDocument();
  });

  it('renders compact header for multiplayer layout when playerCount is 3 or 4', () => {
    const { container } = render(<SeatBattlefield {...defaultProps} playerCount={4} />);
    const header = container.querySelector('.seat-header');
    expect(header).toBeInTheDocument();
    expect(header).toHaveClass('who');
    expect(header?.querySelector('.zones')).toBeInTheDocument();
    expect(header?.querySelector('.seat-commander-damage')).toBeInTheDocument();
    expect(header?.querySelector('.seat-command-zone')).toBeInTheDocument();
  });

  it.each([2, 4])('shows the hand as card backs and no hand text at %i seats', (playerCount) => {
    const { container } = render(
      <SeatBattlefield {...defaultProps} handCount="9" playerCount={playerCount} />,
    );
    expect(container.querySelectorAll('.hand-back')).toHaveLength(7);
    expect(container.querySelector('.hand-count')).toHaveTextContent('+2');
    expect(screen.queryByText(/Hand/)).toBeNull();
  });

  it('shows no hand for the seat of the viewer', () => {
    const { container } = render(<SeatBattlefield {...defaultProps} isViewer playerCount={4} />);
    expect(container.querySelector('.hand-count')).toBeNull();
  });

  it.each([2, 4])('puts the commander before the name at %i seats', (playerCount) => {
    const commanders = [
      { commander: 0, cardId: 'c1', owner: 1, tax: '0', castCount: 0, damageTaken: [] },
    ];
    const { container } = render(
      <SeatBattlefield
        {...defaultProps}
        playerCount={playerCount}
        commanders={commanders}
        cardCache={{ c1: makeCardDetail('Invented Leader', { oracleId: 'c1' }) }}
        command={[
          makeGroupView(10, {
            state: makeObjectViewState({ commander: 0, kind: { kind: 'card', value: 'c1' } }),
          }),
        ]}
      />,
    );
    const zone = container.querySelector('.seat-command-zone');
    const name = container.querySelector('b');
    expect(zone).toBeInTheDocument();
    expect(zone?.compareDocumentPosition(name as Node)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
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

  it('shows a phased-out permanent with what is attached to it, and takes no click on them', () => {
    const onTileClick = vi.fn();
    const permanent = (id: number, attachedTo: number | null = null) =>
      makeGroupView(id, {
        state: makeObjectViewState({
          controller: 1,
          kind: { kind: 'card', value: 'c1' },
          attachedTo,
        }),
      });
    const { container } = render(
      <SeatBattlefield
        {...defaultProps}
        cardCache={{ c1: makeCardDetail('Invented Drifter', { oracleId: 'c1' }) }}
        battlefield={[permanent(20)]}
        phasedOut={[permanent(21), permanent(22, 21)]}
        legalTargetIds={[20]}
        onTileClick={onTileClick}
      />,
    );
    const phasedOut = container.querySelector('.bf-tile.phased-out');
    expect(phasedOut).toHaveAttribute('data-group-id', '21');
    expect(phasedOut).not.toHaveAttribute('role', 'button');
    const attached = phasedOut?.querySelector('.bf-attach.phased-out');
    expect(attached).toHaveAttribute('data-group-id', '22');
    if (phasedOut) fireEvent.click(phasedOut);
    if (attached) fireEvent.click(attached);
    expect(onTileClick).not.toHaveBeenCalled();
    const present = container.querySelector('[data-group-id="20"]');
    if (present) fireEvent.click(present);
    expect(onTileClick).toHaveBeenCalledTimes(1);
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
