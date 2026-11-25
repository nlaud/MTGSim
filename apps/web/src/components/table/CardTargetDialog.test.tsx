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

  it('marks the current target of a copy so that choosing it keeps it', () => {
    render(
      <CardTargetDialog
        options={[
          { id: 4, name: 'Test Bear' },
          { id: 9, name: 'Test Golem' },
        ]}
        current={[4]}
        prompt="Choose a new target for the copy"
        onConfirm={vi.fn()}
      />,
    );
    expect(screen.getByRole('radio', { name: /Test Bear \(current target\)/ })).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: /^Test Golem$/ })).toBeInTheDocument();
  });

  it('cancels the cast when the engine allows it', () => {
    const onCancel = vi.fn();
    render(
      <CardTargetDialog
        options={[{ id: 4, name: 'Test Bear' }]}
        prompt="Choose a creature card"
        onConfirm={vi.fn()}
        onCancel={onCancel}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it('says whose graveyard each card is in when the names are the same', () => {
    render(
      <CardTargetDialog
        options={[
          { id: 4, name: 'Test Halo', detail: "in Seat 1's graveyard" },
          { id: 9, name: 'Test Halo', detail: "in Seat 2's graveyard" },
        ]}
        prompt="Choose an enchantment card"
        onConfirm={vi.fn()}
      />,
    );
    expect(screen.getByRole('radio', { name: /Test Halo\s+in Seat 1's graveyard/ })).toBeVisible();
    expect(screen.getByRole('radio', { name: /Test Halo\s+in Seat 2's graveyard/ })).toBeVisible();
  });
});
