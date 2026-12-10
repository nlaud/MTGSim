import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { TableDialog } from './TableDialog';

describe('TableDialog', () => {
  it('takes the focus itself when the control to focus is disabled', () => {
    render(
      <TableDialog title="Abilities" onCancel={vi.fn()}>
        <button type="button" data-autofocus disabled>
          Use
        </button>
      </TableDialog>,
    );
    expect(screen.getByRole('dialog')).toHaveFocus();
  });

  it('closes on Escape when the focus is outside every window', () => {
    const onCancel = vi.fn();
    render(
      <TableDialog title="Abilities" onCancel={onCancel}>
        <p>Choose</p>
      </TableDialog>,
    );
    (document.activeElement as HTMLElement | null)?.blur();
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it('closes only once on Escape in the window', () => {
    const onCancel = vi.fn();
    render(
      <TableDialog title="Abilities" onCancel={onCancel}>
        <p>Choose</p>
      </TableDialog>,
    );
    fireEvent.keyDown(screen.getByRole('dialog'), { key: 'Escape' });
    expect(onCancel).toHaveBeenCalledTimes(1);
  });

  it('closes only the window on top', () => {
    const below = vi.fn();
    const top = vi.fn();
    render(
      <>
        <TableDialog title="Below" onCancel={below}>
          <p>Below</p>
        </TableDialog>
        <TableDialog title="Top" onCancel={top}>
          <p>Top</p>
        </TableDialog>
      </>,
    );
    (document.activeElement as HTMLElement | null)?.blur();
    fireEvent.keyDown(document.body, { key: 'Escape' });
    expect(top).toHaveBeenCalledTimes(1);
    expect(below).not.toHaveBeenCalled();
  });
});
