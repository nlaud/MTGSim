import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { ConcedeDialog } from './ConcedeDialog';

describe('ConcedeDialog', () => {
  it('confirms or cancels concede action', () => {
    const onConfirm = vi.fn();
    const onCancel = vi.fn();

    render(<ConcedeDialog seatName="Seat 1" onConfirm={onConfirm} onCancel={onCancel} />);

    expect(screen.getByRole('dialog')).toBeInTheDocument();
    expect(screen.getByText('Concede the game as Seat 1?')).toBeInTheDocument();
    expect(screen.getByText('Seat 1 will lose.')).toBeInTheDocument();

    const cancelBtn = screen.getByRole('button', { name: 'Cancel' });
    fireEvent.click(cancelBtn);
    expect(onCancel).toHaveBeenCalledTimes(1);

    const concedeBtn = screen.getByRole('button', { name: 'Concede' });
    fireEvent.click(concedeBtn);
    expect(onConfirm).toHaveBeenCalledTimes(1);
  });
});
