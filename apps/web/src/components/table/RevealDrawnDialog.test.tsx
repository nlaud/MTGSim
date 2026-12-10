import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { RevealDrawnDialog } from './RevealDrawnDialog';

describe('RevealDrawnDialog', () => {
  it('names the drawn card and answers reveal or keep hidden', () => {
    const onAnswer = vi.fn();
    render(<RevealDrawnDialog cardName="Test Cub" onAnswer={onAnswer} />);
    expect(screen.getByText(/You drew Test Cub/)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /^Reveal/ }));
    expect(onAnswer).toHaveBeenLastCalledWith(true);
    fireEvent.click(screen.getByRole('button', { name: /Keep hidden/ }));
    expect(onAnswer).toHaveBeenLastCalledWith(false);
  });
});
