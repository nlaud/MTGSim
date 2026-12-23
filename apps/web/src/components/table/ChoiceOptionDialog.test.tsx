import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { ChoiceOptionDialog } from './ChoiceOptionDialog';

describe('ChoiceOptionDialog', () => {
  it('names both options and reports the selected index', () => {
    const onAnswer = vi.fn();
    render(
      <ChoiceOptionDialog
        title="Villainous choice"
        sourceName="Test Scheme"
        text="You face a villainous choice."
        options={['You lose 3 life', 'Draw a card']}
        onAnswer={onAnswer}
      />,
    );

    expect(screen.getByRole('dialog', { name: 'Villainous choice: Test Scheme' })).toBeVisible();
    fireEvent.click(screen.getByRole('button', { name: 'Draw a card' }));
    expect(onAnswer).toHaveBeenCalledWith(1);
  });
});
