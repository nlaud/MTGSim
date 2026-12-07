import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { ChosenValue } from '../../generated/ChosenValue';
import { NamedChoiceDialog } from './NamedChoiceDialog';
import { namedChoiceTitle, namedOptionLabel } from './namedChoice';

const COLORS: ChosenValue[] = [
  { kind: 'color', color: 'white' },
  { kind: 'color', color: 'red' },
];

describe('NamedChoiceDialog', () => {
  it('names what is asked from the first option', () => {
    expect(namedChoiceTitle(COLORS)).toBe('Choose a color');
    expect(namedChoiceTitle([{ kind: 'cardType', cardType: 'land' }])).toBe('Choose a card type');
    expect(namedChoiceTitle([{ kind: 'player', seat: 1 }])).toBe('Choose an opponent');
  });

  it('labels colors, card types and seats', () => {
    expect(namedOptionLabel({ kind: 'color', color: 'red' }, [])).toBe('Red');
    expect(namedOptionLabel({ kind: 'cardType', cardType: 'planeswalker' }, [])).toBe(
      'Planeswalker',
    );
    expect(namedOptionLabel({ kind: 'player', seat: 1 }, ['Ann', 'Bo'])).toBe('Bo');
  });

  it('names the words of a choice between words', () => {
    const words = ['khans', 'dragons'];
    expect(namedChoiceTitle([{ kind: 'word', index: 0 }])).toBe('Choose a word');
    expect(namedOptionLabel({ kind: 'word', index: 1 }, [], words)).toBe('Dragons');
    const onChoose = vi.fn();
    render(
      <NamedChoiceDialog
        options={[
          { kind: 'word', index: 0 },
          { kind: 'word', index: 1 },
        ]}
        words={words}
        playerNames={[]}
        onChoose={onChoose}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Dragons' }));
    expect(onChoose).toHaveBeenLastCalledWith(1);
  });

  it('asks whether a cost is paid as the permanent enters', () => {
    const pay: ChosenValue = { kind: 'paid', paid: true };
    const decline: ChosenValue = { kind: 'paid', paid: false };
    expect(namedChoiceTitle([pay, decline])).toBe('Pay the cost?');
    expect(namedOptionLabel(pay, [])).toBe('Pay');
    expect(namedOptionLabel(decline, [])).toBe('Do not pay');
  });

  it('answers with the place of the clicked option', () => {
    const onChoose = vi.fn();
    render(
      <NamedChoiceDialog
        options={COLORS}
        sourceName="Test Prism"
        playerNames={['Ann', 'Bo']}
        onChoose={onChoose}
      />,
    );
    expect(screen.getByText('Test Prism')).toBeTruthy();
    fireEvent.click(screen.getByRole('button', { name: /Red/ }));
    expect(onChoose).toHaveBeenLastCalledWith(1);
  });
});
