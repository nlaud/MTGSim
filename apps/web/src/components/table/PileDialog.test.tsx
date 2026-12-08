import { fireEvent, render, screen, within } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { makeCardDetail } from './testGroups';
import { ChoosePileDialog, SeparatePilesDialog } from './PileDialog';

const bear = { name: 'Test Bear', cardId: 'bear' };
const cub = { name: 'Test Cub', cardId: null };
const island = { name: 'Test Island', cardId: null };
const cardCache = { bear: makeCardDetail('Test Bear', { defaultPrintingId: 'bear-print' }) };

describe('SeparatePilesDialog', () => {
  it('moves cards between piles on click and confirms the first pile indices', () => {
    const onConfirm = vi.fn();
    render(<SeparatePilesDialog cards={[bear, cub, island]} onConfirm={onConfirm} />);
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
    render(<SeparatePilesDialog cards={[bear]} onConfirm={onConfirm} />);
    fireEvent.click(screen.getByRole('button', { name: 'Move Test Bear to Pile 2' }));
    expect(screen.getByRole('group', { name: 'Pile 1 (0)' })).toHaveTextContent('Empty pile');
    fireEvent.click(screen.getByRole('button', { name: /Confirm piles/ }));
    expect(onConfirm).toHaveBeenCalledWith([]);
  });
});

describe('ChoosePileDialog', () => {
  it('chooses a pile when clicked, including an empty pile', () => {
    const onChoose = vi.fn();
    render(<ChoosePileDialog piles={[[bear, island], []]} onChoose={onChoose} />);
    const pile1 = screen.getByRole('button', { name: 'Choose Pile 1' });
    expect(within(pile1).getByTitle('Test Bear')).toBeInTheDocument();
    expect(within(pile1).getByTitle('Test Island')).toHaveTextContent('Test Island');
    const pile2 = screen.getByRole('button', { name: 'Choose Pile 2' });
    expect(pile2).toHaveTextContent('Empty pile');

    fireEvent.click(pile2);
    expect(onChoose).toHaveBeenCalledWith(1);
    fireEvent.click(pile1);
    expect(onChoose).toHaveBeenCalledWith(0);
  });

  it('shows the picture of each card once its details are there', () => {
    render(<ChoosePileDialog piles={[[bear], []]} cardCache={cardCache} onChoose={vi.fn()} />);
    const face = screen.getByTitle('Test Bear');
    expect(face.querySelector('img')?.getAttribute('src')).toContain('bear-print');
  });

  it('asks which card to manifest, by name', () => {
    const onChoose = vi.fn();
    render(<ChoosePileDialog piles={[[bear], [cub]]} purpose="manifest" onChoose={onChoose} />);
    expect(screen.getByRole('dialog', { name: 'Choose a card to manifest' })).toBeVisible();
    fireEvent.click(screen.getByRole('button', { name: 'Choose Test Cub' }));
    expect(onChoose).toHaveBeenCalledWith(1);
  });

  it('numbers the face-down piles in exile and shows only the backs of their cards', () => {
    const onChoose = vi.fn();
    const hidden = { name: 'Face-down card', cardId: null };
    render(
      <ChoosePileDialog
        piles={[[bear], [hidden, hidden], [hidden]]}
        purpose="exileToGraveyard"
        onChoose={onChoose}
      />,
    );
    expect(screen.getByRole('dialog', { name: 'Choose a card in exile' })).toBeVisible();
    expect(screen.getByRole('button', { name: 'Choose Test Bear' })).toBeVisible();
    const first = screen.getByRole('button', { name: 'Choose Face-down pile 1' });
    expect(first.querySelectorAll('.card-choice-back')).toHaveLength(2);
    fireEvent.click(screen.getByRole('button', { name: 'Choose Face-down pile 2' }));
    expect(onChoose).toHaveBeenCalledWith(2);
  });
});
