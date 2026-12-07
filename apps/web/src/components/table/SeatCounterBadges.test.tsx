import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { SeatCounterBadges } from './SeatCounterBadges';

describe('SeatCounterBadges', () => {
  it('renders nothing when there are no positive counters', () => {
    const { container } = render(
      <SeatCounterBadges seatName="Seat 1" counters={{ poison: '0', energy: '0' }} />,
    );
    expect(container.firstChild).toBeNull();
  });

  it('renders poison, energy and experience badges with counts and lethal threshold', () => {
    render(
      <SeatCounterBadges
        seatName="Seat 2"
        counters={{ poison: '7', energy: '3', experience: '2' }}
      />,
    );
    const poison = screen.getByRole('status', { name: 'Seat 2 has 7 poison counters' });
    expect(poison).toHaveClass('counter-poison', 'danger');
    expect(poison).toHaveTextContent('7/10');

    const energy = screen.getByRole('status', { name: 'Seat 2 has 3 energy counters' });
    expect(energy).toHaveClass('counter-energy');
    expect(energy).toHaveTextContent('3');

    const exp = screen.getByRole('status', { name: 'Seat 2 has 2 experience counters' });
    expect(exp).toHaveClass('counter-experience');
    expect(exp).toHaveTextContent('2');
  });

  it('renders a ticket badge (rule 107.17)', () => {
    render(<SeatCounterBadges seatName="Seat 1" counters={{ ticket: '4' }} />);
    const tickets = screen.getByRole('status', { name: 'Seat 1 has 4 ticket counters' });
    expect(tickets).toHaveClass('counter-ticket');
    expect(tickets).toHaveTextContent('4');
  });

  it('says what rad counters do (rule 122.1i)', () => {
    render(<SeatCounterBadges seatName="Seat 1" counters={{ rad: '3' }} />);
    const rad = screen.getByRole('status', { name: /^Seat 1 has 3 rad counters: .* mill/ });
    expect(rad).toHaveClass('counter-rad');
    expect(rad).toHaveTextContent('3');
  });

  it('marks 10 or more poison counters as lethal', () => {
    render(<SeatCounterBadges seatName="Seat 1" counters={{ poison: '10' }} />);
    const poison = screen.getByRole('status', { name: 'Seat 1 has 10 poison counters (lethal)' });
    expect(poison).toHaveClass('counter-poison', 'lethal');
  });
});
