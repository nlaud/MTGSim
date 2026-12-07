import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { Cost } from '../../generated/Cost';
import { ClassLevelDialog } from './ClassLevelDialog';

describe('ClassLevelDialog', () => {
  it('shows the level-up cost and levels up on confirm', () => {
    const onConfirm = vi.fn();
    const onClose = vi.fn();
    const costs = [
      {
        mana: {
          white: 1,
          blue: 0,
          black: 0,
          red: 0,
          green: 0,
          colorless: 0,
          generic: 1,
          x: 0,
          hybrid: [],
          phyrexian: [],
        },
      },
    ] as unknown as Cost[];
    render(
      <ClassLevelDialog
        cardName="Invented Banner"
        level={1}
        nextLevel={2}
        costs={costs}
        onConfirm={onConfirm}
        onClose={onClose}
      />,
    );
    expect(screen.getByText('Level up: Invented Banner')).toBeInTheDocument();
    expect(screen.getByText(/Level 1 to level 2 for/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: /^Level up / }));
    expect(onConfirm).toHaveBeenCalledOnce();
    fireEvent.click(screen.getByRole('button', { name: 'Not now' }));
    expect(onClose).toHaveBeenCalledOnce();
  });
});
