import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { GameOverBanner } from './GameOverBanner';

describe('GameOverBanner', () => {
  it('names the winner and says why the game ended', () => {
    render(
      <GameOverBanner
        winnerName="Seat 1"
        details={['Seat 2 lost: Life total reached 0 or less']}
      />,
    );
    expect(screen.getByRole('status')).toHaveTextContent('Seat 1 wins');
    expect(screen.getByText('Seat 2 lost: Life total reached 0 or less')).toBeInTheDocument();
  });

  it('says when the game is a draw', () => {
    render(<GameOverBanner winnerName={null} details={[]} />);
    expect(screen.getByRole('status')).toHaveTextContent('The game is a draw');
  });
});
