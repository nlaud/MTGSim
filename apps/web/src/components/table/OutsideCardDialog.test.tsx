import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { OutsideCardDialog } from './OutsideCardDialog';

const cards = [
  { cardId: 'test-bear', name: 'Test Bear', manaCost: null },
  { cardId: 'test-ogre', name: 'Test Ogre', manaCost: null },
];

describe('OutsideCardDialog', () => {
  it('lists the matching sideboard cards and confirms the chosen one', () => {
    const onConfirm = vi.fn();
    render(<OutsideCardDialog cards={cards} onConfirm={onConfirm} />);
    expect(screen.getByRole('radio', { name: /Test Bear/ })).toBeInTheDocument();
    const confirm = screen.getByRole('button', { name: /Confirm/ });
    expect(confirm).toBeDisabled();
    fireEvent.click(screen.getByRole('radio', { name: /Test Ogre/ }));
    fireEvent.click(confirm);
    expect(onConfirm).toHaveBeenCalledWith(1);
  });
});
