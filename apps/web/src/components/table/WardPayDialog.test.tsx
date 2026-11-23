import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { WardPayDialog } from './WardPayDialog';

describe('WardPayDialog', () => {
  it('answers pay or decline', () => {
    const onAnswer = vi.fn();
    render(<WardPayDialog cost={[]} sourceName="Test Warded" onAnswer={onAnswer} />);
    fireEvent.click(screen.getByRole('button', { name: /^Pay/ }));
    expect(onAnswer).toHaveBeenLastCalledWith(true);
    fireEvent.click(screen.getByRole('button', { name: /Don't pay/ }));
    expect(onAnswer).toHaveBeenLastCalledWith(false);
  });
});
