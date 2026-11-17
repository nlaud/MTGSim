import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { CardDetail } from '../../generated/CardDetail';
import type { GroupView } from '../../generated/GroupView';
import { HandArea } from './HandArea';

const mockForestDetail = {
  oracleId: 'forest-id',
  name: 'Forest',
  manaCost: '',
  typeLine: 'Basic Land - Forest',
  oracleText: '{T}: Add {G}.',
  power: null,
  toughness: null,
  loyalty: null,
  defense: null,
  defaultPrintingId: 'forest-printing',
} as unknown as CardDetail;

const mockCardCache: Record<string, CardDetail> = {
  'forest-id': mockForestDetail,
};

describe('HandArea', () => {
  it('renders empty hand placeholder when hand is empty', () => {
    render(
      <HandArea
        hand={[]}
        cardCache={{}}
        decisionRequest={null}
        canAct={false}
        onPlayLand={vi.fn()}
        onKeep={vi.fn()}
        onMulligan={vi.fn()}
        onConfirmBottom={vi.fn()}
        onConfirmDiscard={vi.fn()}
      />,
    );

    expect(screen.getByText('Empty hand')).toBeInTheDocument();
  });

  it('renders hand cards and plays legal land on click', () => {
    const handlePlayLand = vi.fn();
    const hand: GroupView[] = [
      {
        id: 101,
        qty: '1',
        pinned: false,
        state: {
          kind: { kind: 'card', value: 'forest-id' },
          tapped: false,
          controller: 0,
          owner: 0,
        } as unknown as GroupView['state'],
      },
    ];

    render(
      <HandArea
        hand={hand}
        cardCache={mockCardCache}
        decisionRequest={{
          kind: 'priority',
          seat: 0,
          canPlayLand: true,
          legalLands: [101],
        }}
        canAct={true}
        onPlayLand={handlePlayLand}
        onKeep={vi.fn()}
        onMulligan={vi.fn()}
        onConfirmBottom={vi.fn()}
        onConfirmDiscard={vi.fn()}
      />,
    );

    const landCard = screen.getByRole('button', { name: /Forest/i });
    expect(landCard).toBeInTheDocument();
    expect(landCard).toHaveClass('playable');

    fireEvent.click(landCard);
    expect(handlePlayLand).toHaveBeenCalledWith(101);
  });

  it('renders mulligan and keep controls', () => {
    const handleKeep = vi.fn();
    const handleMulligan = vi.fn();

    render(
      <HandArea
        hand={[]}
        cardCache={{}}
        decisionRequest={{
          kind: 'mulligan',
          seat: 0,
          mulliganCount: 1,
        }}
        canAct={true}
        onPlayLand={vi.fn()}
        onKeep={handleKeep}
        onMulligan={handleMulligan}
        onConfirmBottom={vi.fn()}
        onConfirmDiscard={vi.fn()}
      />,
    );

    const keepBtn = screen.getByRole('button', { name: /keep/i });
    const mulliganBtn = screen.getByRole('button', { name: /mulligan/i });

    expect(keepBtn).toBeInTheDocument();
    expect(mulliganBtn).toBeInTheDocument();

    fireEvent.click(keepBtn);
    expect(handleKeep).toHaveBeenCalledTimes(1);

    fireEvent.click(mulliganBtn);
    expect(handleMulligan).toHaveBeenCalledTimes(1);
  });
});
