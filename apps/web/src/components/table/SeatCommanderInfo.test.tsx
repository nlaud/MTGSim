import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { CommanderView } from '../../generated/CommanderView';
import { SeatCommanderDamage, SeatCommandZone } from './SeatCommanderInfo';
import { makeCardDetail, makeGroupView, makeObjectViewState } from './testGroups';

describe('SeatCommanderInfo', () => {
  const cardCache = {
    c1: makeCardDetail('Invented Leader', { oracleId: 'c1' }),
  };

  const commanders: CommanderView[] = [
    {
      commander: 0,
      cardId: 'c1',
      owner: 0,
      tax: '2',
      castCount: 1,
      damageTaken: ['0', '15'],
    },
  ];

  it('renders damage chips for SeatCommanderDamage', () => {
    render(
      <SeatCommanderDamage
        seatIndex={1}
        seatName="Seat 2"
        playerNames={['Seat 1', 'Seat 2']}
        commanders={commanders}
        damageLimit="21"
        cardCache={cardCache}
      />,
    );

    const damageDiv = screen.getByLabelText("Seat 2's commander damage");
    expect(damageDiv).toBeInTheDocument();
    expect(damageDiv).toHaveTextContent('from Seat 1');
    expect(damageDiv).toHaveTextContent('15/21');
  });

  it('renders command zone card and tax badge for SeatCommandZone', () => {
    const commandGroup = makeGroupView(10, {
      state: makeObjectViewState({
        commander: 0,
        kind: { kind: 'card', value: 'c1' },
      }),
    });

    render(
      <SeatCommandZone
        seatIndex={0}
        seatName="Seat 1"
        commanders={commanders}
        command={[commandGroup]}
        cardCache={cardCache}
      />,
    );

    const zoneDiv = screen.getByLabelText("Seat 1's command zone");
    expect(zoneDiv).toBeInTheDocument();
    const commandCard = screen.getByRole('img', {
      name: /Invented Leader, in Seat 1's command zone/,
    });
    expect(commandCard).toBeInTheDocument();
    // The tax sits in the caption under the card, like the counts of the other piles.
    const caption = commandCard.closest('.command-pile')?.querySelector('.command-caption');
    expect(caption).toHaveTextContent('Command+2');
    expect(caption?.querySelector('.tax-badge')).toHaveTextContent('+2');
  });
});
