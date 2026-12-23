import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { XValueDialog } from './XValueDialog';

describe('XValueDialog', () => {
  it('asks for a value of X', () => {
    render(<XValueDialog min="0" max={null} sourceName="Surge" onConfirm={vi.fn()} />);
    expect(screen.getByRole('dialog', { name: 'Choose X: Surge' })).toBeTruthy();
  });

  it('asks for the life a permanent pays as it enters, up to the life total', () => {
    const onConfirm = vi.fn();
    render(<XValueDialog min="0" max="20" sourceName="Mass" paysLife onConfirm={onConfirm} />);
    expect(screen.getByRole('dialog', { name: 'Pay life: Mass' })).toBeTruthy();
    const input = screen.getByLabelText('Life');
    fireEvent.change(input, { target: { value: '25' } });
    expect(screen.getByRole('button', { name: 'Confirm' }).hasAttribute('disabled')).toBe(true);
    fireEvent.change(input, { target: { value: '7' } });
    expect(screen.getByText('Pay 7')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(onConfirm).toHaveBeenCalledWith('7');
  });

  it('asks a helper how much mana to pay for the spell of another player', () => {
    render(<XValueDialog min="0" max="4" sourceName="Bridge" assists="Ada" onConfirm={vi.fn()} />);
    expect(screen.getByRole('dialog', { name: 'Assist: Bridge' })).toBeTruthy();
    fireEvent.change(screen.getByLabelText('Mana'), { target: { value: '3' } });
    expect(screen.getByText('Pay 3')).toBeTruthy();
  });
});
