import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { Cost } from '../../generated/Cost';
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

  it('says what a revealed miracle card can be cast for', () => {
    const miracle: Cost[] = [{ payLife: { fixed: '2' } }];
    render(<RevealDrawnDialog cardName="Test Marvel" miracle={miracle} onAnswer={vi.fn()} />);
    expect(screen.getByText('Miracle: Test Marvel')).toBeTruthy();
    expect(screen.getByText('Reveal the card you drew to cast it for 2 life.')).toBeTruthy();
  });
});
