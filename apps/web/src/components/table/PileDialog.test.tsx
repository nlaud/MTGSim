import { fireEvent, render, screen, within } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { ChoosePileDialog, SeparatePilesDialog } from './PileDialog';

describe('SeparatePilesDialog', () => {
  it('moves cards between piles on click and confirms the first pile indices', () => {
    const onConfirm = vi.fn();
    render(
      <SeparatePilesDialog
        cards={['Test Bear', 'Test Cub', 'Test Island']}
        onConfirm={onConfirm}
      />,
    );
    const pile1 = screen.getByRole('group', { name: 'Pile 1 (3)' });
    fireEvent.click(within(pile1).getByRole('button', { name: 'Move Test Cub to Pile 2' }));

    const pile2 = screen.getByRole('group', { name: 'Pile 2 (1)' });
    expect(within(pile2).getByRole('button', { name: 'Move Test Cub to Pile 1' })).toBeVisible();
    expect(screen.getByRole('status')).toHaveTextContent('Pile 1: 2, Pile 2: 1');

    fireEvent.click(screen.getByRole('button', { name: /Confirm piles/ }));
    expect(onConfirm).toHaveBeenCalledWith([0, 2]);
  });

  it('can leave one pile empty', () => {
    const onConfirm = vi.fn();
    render(<SeparatePilesDialog cards={['Test Bear']} onConfirm={onConfirm} />);
    fireEvent.click(screen.getByRole('button', { name: 'Move Test Bear to Pile 2' }));
    expect(screen.getByRole('group', { name: 'Pile 1 (0)' })).toHaveTextContent('Empty pile');
    fireEvent.click(screen.getByRole('button', { name: /Confirm piles/ }));
    expect(onConfirm).toHaveBeenCalledWith([]);
  });
});

describe('ChoosePileDialog', () => {
  it('chooses a pile when clicked, including an empty pile', () => {
    const onChoose = vi.fn();
    render(<ChoosePileDialog piles={[['Test Bear', 'Test Island'], []]} onChoose={onChoose} />);
    const pile1 = screen.getByRole('button', { name: 'Choose Pile 1' });
    expect(pile1).toHaveTextContent('Test Bear');
    expect(pile1).toHaveTextContent('Test Island');
    const pile2 = screen.getByRole('button', { name: 'Choose Pile 2' });
    expect(pile2).toHaveTextContent('Empty pile');

    fireEvent.click(pile2);
    expect(onChoose).toHaveBeenCalledWith(1);
    fireEvent.click(pile1);
    expect(onChoose).toHaveBeenCalledWith(0);
  });
});
