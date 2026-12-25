import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { PayUnlessDialog } from './PayUnlessDialog';

describe('PayUnlessDialog', () => {
  it('answers pay or decline, and names the cost', () => {
    const onAnswer = vi.fn();
    render(
      <PayUnlessDialog
        cost={[{ payLife: { fixed: '2' } }]}
        ifPaid={false}
        orSacrificeSource={false}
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

  it('asks for a cost that buys the effect as a question', () => {
    render(
      <PayUnlessDialog
        cost={[{ collectEvidence: 4 }]}
        ifPaid
        orSacrificeSource={false}
        sourceName="Test Clue"
        onAnswer={vi.fn()}
      />,
    );
    expect(screen.getByText('Collect evidence 4 for the effect?')).toBeTruthy();
  });

  it('says that declining sacrifices the permanent', () => {
    const onAnswer = vi.fn();
    render(
      <PayUnlessDialog
        cost={[{ payLife: { fixed: '2' } }]}
        ifPaid={false}
        orSacrificeSource
        sourceName="Test Creature"
        onAnswer={onAnswer}
      />,
    );
    expect(screen.getByText('Pay 2 life, or Test Creature is sacrificed.')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: 'Sacrifice Test Creature' }));
    expect(onAnswer).toHaveBeenLastCalledWith(false);
  });
});
