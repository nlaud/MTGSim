import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { FaceOption } from '../../generated/FaceOption';
import { FaceChoiceDialog } from './FaceChoiceDialog';

const emptyMana = {
  white: 0,
  blue: 0,
  black: 0,
  red: 0,
  green: 0,
  colorless: 0,
  generic: 0,
  x: 0,
  hybrid: [],
  phyrexian: [],
  snow: 0,
};

const sampleOptions: FaceOption[] = [
  {
    faceIndex: 0,
    name: 'Spark',
    manaCost: { ...emptyMana, red: 1 },
    isLand: false,
    isFused: false,
    isPrototyped: false,
    keywordCast: null,
    isAlternative: false,
    isFaceDown: false,
    isMutate: false,
    isArrangement: false,
    isTimestampOrder: false,
    isStickerKeeper: false,
    costNow: null,
    unaffordable: false,
  },
  {
    faceIndex: 1,
    name: 'Kindling',
    manaCost: { ...emptyMana, red: 2 },
    isLand: false,
    isFused: false,
    isPrototyped: false,
    keywordCast: null,
    isAlternative: false,
    isFaceDown: false,
    isMutate: false,
    isArrangement: false,
    isTimestampOrder: false,
    isStickerKeeper: false,
    costNow: null,
    unaffordable: false,
  },
];

describe('FaceChoiceDialog', () => {
  it('shows what each choice costs now, with the printed cost struck through', () => {
    const [faceUp, other] = sampleOptions;
    if (!faceUp || !other) throw new Error('sample options');
    const faceDown: FaceOption = {
      ...other,
      name: 'Kindling (Face down)',
      manaCost: { ...emptyMana, generic: 3 },
      costNow: { ...emptyMana, generic: 2 },
      isFaceDown: true,
    };
    render(<FaceChoiceDialog options={[faceUp, faceDown]} onConfirm={vi.fn()} />);
    const option = screen.getByRole('radio', { name: /Face down/ });
    expect(option.querySelector('.face-option-printed')).toHaveTextContent('{3}');
    expect(option.querySelector('.face-option-cost')).toHaveTextContent('{3}{2}');
    const plain = screen.getAllByRole('radio').find((r) => !r.textContent.includes('Face down'));
    expect(plain?.querySelector('.face-option-printed')).toBeNull();
  });

  it('renders all face options and disables confirm when nothing is selected', () => {
    render(
      <FaceChoiceDialog
        options={sampleOptions}
        sourceName="Spark // Kindling"
        onConfirm={vi.fn()}
      />,
    );

    expect(
      screen.getByRole('dialog', { name: 'Choose face: Spark // Kindling' }),
    ).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: /Spark/ })).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: /Kindling/ })).toBeInTheDocument();
    const confirmBtn = screen.getByRole('button', { name: /Confirm/ });
    expect(confirmBtn).toBeDisabled();
  });

  it('selects an option on click and calls onConfirm with choice index', () => {
    const onConfirm = vi.fn();
    render(<FaceChoiceDialog options={sampleOptions} onConfirm={onConfirm} />);

    const kindlingRadio = screen.getByRole('radio', { name: /Kindling/ });
    fireEvent.click(kindlingRadio);
    expect(kindlingRadio).toHaveAttribute('aria-checked', 'true');

    const confirmBtn = screen.getByRole('button', { name: /Confirm/ });
    expect(confirmBtn).toBeEnabled();
    fireEvent.click(confirmBtn);
    expect(onConfirm).toHaveBeenCalledWith(1);
  });

  it('confirms immediately on double-click', () => {
    const onConfirm = vi.fn();
    render(<FaceChoiceDialog options={sampleOptions} onConfirm={onConfirm} />);

    const sparkRadio = screen.getByRole('radio', { name: /Spark/ });
    fireEvent.doubleClick(sparkRadio);
    expect(onConfirm).toHaveBeenCalledWith(0);
  });

  it('calls onCancel when Cancel is clicked', () => {
    const onCancel = vi.fn();
    render(<FaceChoiceDialog options={sampleOptions} onConfirm={vi.fn()} onCancel={onCancel} />);

    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onCancel).toHaveBeenCalledOnce();
  });
});

describe('FaceChoiceDialog for read ahead', () => {
  it('asks for a chapter when the options are chapter numbers', () => {
    const onConfirm = vi.fn();
    const options = ['I', 'II', 'III'].map((name, faceIndex) => ({
      faceIndex,
      name,
      manaCost: null,
      isLand: false,
      isFused: false,
      isPrototyped: false,
      keywordCast: null,
      isAlternative: false,
      isFaceDown: false,
      isMutate: false,
      isArrangement: false,
      isTimestampOrder: false,
      isStickerKeeper: false,
      costNow: null,
      unaffordable: false,
    }));
    render(<FaceChoiceDialog options={options} sourceName="Invented Epic" onConfirm={onConfirm} />);
    expect(screen.getByText('Choose chapter: Invented Epic')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('radio', { name: 'II' }));
    fireEvent.click(screen.getByRole('button', { name: /confirm|choose|ok/i }));
    expect(onConfirm).toHaveBeenCalledWith(1);
  });
});

function sideOption(faceIndex: number, name: string, isArrangement = false): FaceOption {
  return {
    faceIndex,
    name,
    manaCost: null,
    isLand: false,
    isFused: false,
    isPrototyped: false,
    keywordCast: null,
    isAlternative: false,
    isFaceDown: false,
    isMutate: false,
    isArrangement,
    isTimestampOrder: false,
    isStickerKeeper: false,
    costNow: null,
    unaffordable: false,
  };
}

describe('FaceChoiceDialog for mutate and merged permanents', () => {
  it('asks the owner which card keeps the stickers of the permanent that left', () => {
    const onConfirm = vi.fn();
    const options = [sideOption(0, 'Invented Mutant'), sideOption(1, 'Invented Bear')].map(
      (option) => ({ ...option, isStickerKeeper: true }),
    );
    render(<FaceChoiceDialog options={options} onConfirm={onConfirm} />);
    expect(screen.getByRole('dialog', { name: 'Keep the stickers' })).toBeInTheDocument();
    expect(screen.getByRole('radiogroup', { name: 'Cards' })).toBeInTheDocument();
    fireEvent.click(screen.getByRole('radio', { name: /Invented Bear/ }));
    fireEvent.click(screen.getByRole('button', { name: /confirm/i }));
    expect(onConfirm).toHaveBeenCalledWith(1);
  });

  it('asks whether a mutating creature spell goes over or under the creature', () => {
    const onConfirm = vi.fn();
    render(
      <FaceChoiceDialog
        options={[sideOption(0, 'Over'), sideOption(1, 'Under')]}
        sourceName="Invented Mutant"
        onConfirm={onConfirm}
      />,
    );
    expect(screen.getByRole('dialog', { name: 'Merge: Invented Mutant' })).toBeInTheDocument();
    expect(screen.getByRole('radio', { name: /over the creature/ })).toBeInTheDocument();
    fireEvent.click(screen.getByRole('radio', { name: /under the creature/ }));
    fireEvent.click(screen.getByRole('button', { name: /confirm/i }));
    expect(onConfirm).toHaveBeenCalledWith(1);
  });

  it('asks the owner of a merged permanent that left for the next card from the top', () => {
    const onConfirm = vi.fn();
    render(
      <FaceChoiceDialog
        options={[sideOption(0, 'Invented Bear', true), sideOption(1, 'Invented Mutant', true)]}
        onConfirm={onConfirm}
      />,
    );
    expect(screen.getByRole('dialog', { name: 'Arrange the cards' })).toBeInTheDocument();
    expect(screen.getByText(/from the top down/)).toBeInTheDocument();
    fireEvent.doubleClick(screen.getByRole('radio', { name: /Invented Mutant/ }));
    expect(onConfirm).toHaveBeenCalledWith(1);
  });

  it('asks the player who exiled a merged permanent for the timestamp order', () => {
    const onConfirm = vi.fn();
    const options = ['Invented Bear', 'Invented Mutant'].map((name, faceIndex) => ({
      ...sideOption(faceIndex, name, true),
      isTimestampOrder: true,
    }));
    render(<FaceChoiceDialog options={options} onConfirm={onConfirm} />);
    expect(screen.getByRole('dialog', { name: 'Order the exiled cards' })).toBeInTheDocument();
    expect(screen.getByText(/from oldest to newest/)).toBeInTheDocument();
    fireEvent.click(screen.getByRole('radio', { name: /Invented Bear/ }));
    fireEvent.click(screen.getByRole('button', { name: /confirm/i }));
    expect(onConfirm).toHaveBeenCalledWith(0);
  });
});
