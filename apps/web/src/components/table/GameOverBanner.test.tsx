import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { GameOverBanner } from './GameOverBanner';

describe('GameOverBanner', () => {
  it('names the winner and says why the game ended', () => {
    render(
      <GameOverBanner
        winnerName="Seat 1"
        details={['Seat 2 lost: Life total reached 0 or less']}
        onNewGame={vi.fn()}
      />,
    );
    expect(screen.getByRole('status')).toHaveTextContent('Seat 1 wins');
    expect(screen.getByText('Seat 2 lost: Life total reached 0 or less')).toBeInTheDocument();
  });

  it('says when the game is a draw', () => {
    render(<GameOverBanner winnerName={null} details={[]} onNewGame={vi.fn()} />);
    expect(screen.getByRole('status')).toHaveTextContent('The game is a draw');
  });

  it('clearly shows a draw by mandatory loop under rule 104.4b', () => {
    render(
      <GameOverBanner
        winnerName={null}
        reason="Game drawn: a mandatory loop repeated a game state (rule 104.4b)."
        details={[]}
        onNewGame={vi.fn()}
      />,
    );
    expect(screen.getByRole('status')).toHaveTextContent('The game is a draw');
    expect(screen.getByText(/104\.4b/)).toBeInTheDocument();
  });

  it('offers a new game', () => {
    const onNewGame = vi.fn();
    render(<GameOverBanner winnerName="Seat 1" details={[]} onNewGame={onNewGame} />);
    fireEvent.click(screen.getByRole('button', { name: 'New game' }));
    expect(onNewGame).toHaveBeenCalledOnce();
  });

  it('closes in a replay with its button or Escape, and has no New game button', () => {
    const onClose = vi.fn();
    render(<GameOverBanner winnerName="Seat 1" details={[]} onClose={onClose} />);
    expect(screen.queryByRole('button', { name: 'New game' })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Close' }));
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(2);
  });
});
