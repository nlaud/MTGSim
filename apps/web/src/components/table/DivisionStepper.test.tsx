import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { DivisionStepper } from './DivisionStepper';

describe('DivisionStepper', () => {
  it('shows the amount and calls onLess and onMore without bubbling to the tile', () => {
    const onLess = vi.fn();
    const onMore = vi.fn();
    const onTileClick = vi.fn();
    render(
      <div onClick={onTileClick}>
        <DivisionStepper
          control={{
            name: 'Synthetic Bear',
            amount: 2,
            canLess: true,
            canMore: true,
            onLess,
            onMore,
          }}
        />
      </div>,
    );

    expect(screen.getByLabelText('Amount for Synthetic Bear').textContent).toBe('2');
    fireEvent.click(screen.getByRole('button', { name: 'Less for Synthetic Bear' }));
    fireEvent.click(screen.getByRole('button', { name: 'More for Synthetic Bear' }));
    expect(onLess).toHaveBeenCalledTimes(1);
    expect(onMore).toHaveBeenCalledTimes(1);
    expect(onTileClick).not.toHaveBeenCalled();
  });

  it('disables the step buttons when canLess or canMore is false', () => {
    render(
      <DivisionStepper
        control={{
          name: 'Synthetic Ox',
          amount: 1,
          canLess: false,
          canMore: false,
          onLess: vi.fn(),
          onMore: vi.fn(),
        }}
      />,
    );

    expect(screen.getByRole('button', { name: 'Less for Synthetic Ox' })).toHaveProperty(
      'disabled',
      true,
    );
    expect(screen.getByRole('button', { name: 'More for Synthetic Ox' })).toHaveProperty(
      'disabled',
      true,
    );
  });
});
