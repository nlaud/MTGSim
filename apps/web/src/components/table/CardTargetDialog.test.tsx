import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { CardTargetDialog } from './CardTargetDialog';

describe('CardTargetDialog', () => {
  it('chooses the card that was picked', () => {
    const onConfirm = vi.fn();
    render(
      <CardTargetDialog
        options={[
          { id: 4, name: 'Test Bear' },
          { id: 9, name: 'Test Golem' },
        ]}
        prompt="Choose a creature card in your graveyard"
        onConfirm={onConfirm}
      />,
    );
    fireEvent.click(screen.getByRole('radio', { name: /Test Golem/ }));
    fireEvent.click(screen.getByRole('button', { name: /^Choose/ }));
    expect(onConfirm).toHaveBeenCalledWith(9);
  });
});
