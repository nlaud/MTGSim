import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { TimePileDialog } from './TimePileDialog';

describe('TimePileDialog', () => {
  it('splits a pile between adding and removing, never more than the pile', () => {
    const onConfirm = vi.fn();
    render(
      <TimePileDialog name="Test Relic" copies="5" onConfirm={onConfirm} onCancel={vi.fn()} />,
    );
    fireEvent.change(screen.getByLabelText('Add a time counter to'), { target: { value: '4' } });
    fireEvent.change(screen.getByLabelText('Remove a time counter from'), {
      target: { value: '2' },
    });
    const choose = screen.getByRole<HTMLButtonElement>('button', { name: 'Choose' });
    expect(choose.disabled).toBe(true);
    fireEvent.click(screen.getByRole('button', { name: 'Remove a time counter from the rest' }));
    fireEvent.click(choose);
    expect(onConfirm).toHaveBeenCalledWith({ add: 4, remove: 1 });
  });
});
