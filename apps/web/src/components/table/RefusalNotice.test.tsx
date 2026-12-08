import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { RefusalNotice } from './RefusalNotice';

describe('RefusalNotice', () => {
  it('says why an action was refused and can be dismissed', () => {
    const onDismiss = vi.fn();
    render(<RefusalNotice message="That is not allowed" onDismiss={onDismiss} />);
    expect(screen.getByRole('alert').textContent).toContain('That is not allowed');
    fireEvent.click(screen.getByRole('button', { name: 'Dismiss' }));
    expect(onDismiss).toHaveBeenCalledOnce();
  });
});
