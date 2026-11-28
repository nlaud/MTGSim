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
};

const sampleOptions: FaceOption[] = [
  {
    faceIndex: 0,
    name: 'Spark',
    manaCost: { ...emptyMana, red: 1 },
    isLand: false,
    isFused: false,
    isPrototyped: false,
    isKicked: false,
    isAlternative: false,
  },
  {
    faceIndex: 1,
    name: 'Kindling',
    manaCost: { ...emptyMana, red: 2 },
    isLand: false,
    isFused: false,
    isPrototyped: false,
    isKicked: false,
    isAlternative: false,
  },
];

describe('FaceChoiceDialog', () => {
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
