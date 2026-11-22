import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { CopyChoiceDialog } from './CopyChoiceDialog';

const options = [
  { id: 4, name: 'Test Bear' },
  { id: 9, name: 'Test Ogre' },
];

describe('CopyChoiceDialog', () => {
  it('confirms the chosen permanent', () => {
    const onConfirm = vi.fn();
    render(<CopyChoiceDialog options={options} sourceName="Test Mimic" onConfirm={onConfirm} />);
    fireEvent.click(screen.getByRole('radio', { name: /Test Ogre/ }));
    fireEvent.click(screen.getByRole('button', { name: /^Copy/ }));
    expect(onConfirm).toHaveBeenCalledWith(9);
  });

  it('lets the player decline', () => {
    const onConfirm = vi.fn();
    render(<CopyChoiceDialog options={options} onConfirm={onConfirm} />);
    fireEvent.click(screen.getByRole('button', { name: /Don't copy/ }));
    expect(onConfirm).toHaveBeenCalledWith(null);
  });
});
