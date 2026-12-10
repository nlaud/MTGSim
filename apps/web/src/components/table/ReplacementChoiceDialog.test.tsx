import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { ReplacementOption } from '../../generated/ReplacementOption';
import { ReplacementChoiceDialog } from './ReplacementChoiceDialog';

const testOptions: ReplacementOption[] = [
  {
    effectId: 101n,
    sourceName: 'Synthetic Void',
    description: 'If a creature would die, exile it instead.',
    source: null,
  },
  {
    effectId: 102n,
    sourceName: 'Synthetic Purifier',
    description: 'If a card would be put into a graveyard from anywhere, exile it instead.',
    source: null,
  },
];

describe('ReplacementChoiceDialog', () => {
  it('renders replacement options', () => {
    render(<ReplacementChoiceDialog options={testOptions} onChoose={vi.fn()} />);
    expect(screen.getByText('Choose Replacement Effect')).toBeInTheDocument();
    expect(screen.getByText('Synthetic Void')).toBeInTheDocument();
    expect(screen.getByText('Synthetic Purifier')).toBeInTheDocument();
    expect(screen.getByText('If a creature would die, exile it instead.')).toBeInTheDocument();
  });

  it('selects option on click and confirms on Space or button click', () => {
    const onChoose = vi.fn();
    render(<ReplacementChoiceDialog options={testOptions} onChoose={onChoose} />);

    // Click second option
    fireEvent.click(screen.getByText('Synthetic Purifier'));

    // Confirm
    const btn = screen.getByRole('button', { name: /apply chosen replacement effect/i });
    fireEvent.click(btn);

    expect(onChoose).toHaveBeenCalledWith(1);
  });

  it('confirms first option on Space by default', () => {
    const onChoose = vi.fn();
    render(<ReplacementChoiceDialog options={testOptions} onChoose={onChoose} />);

    fireEvent.keyDown(window, { key: ' ', code: 'Space' });
    expect(onChoose).toHaveBeenCalledWith(0);
  });
});
