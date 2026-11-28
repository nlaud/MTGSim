import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { PayUnlessDialog } from './PayUnlessDialog';

describe('PayUnlessDialog', () => {
  it('answers pay or decline, and names the cost', () => {
    const onAnswer = vi.fn();
    render(
      <PayUnlessDialog
        cost={[{ payLife: { fixed: '2' } }]}
        sourceName="Test Creature"
        onAnswer={onAnswer}
      />,
    );
    expect(screen.getByText(/Pay 2 life or the effect happens/)).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /^Pay/ }));
    expect(onAnswer).toHaveBeenLastCalledWith(true);
    fireEvent.click(screen.getByRole('button', { name: /Don't pay/ }));
    expect(onAnswer).toHaveBeenLastCalledWith(false);
  });
});
