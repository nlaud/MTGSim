import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { searchCards } from '../../api';
import type { ChosenValue } from '../../generated/ChosenValue';
import { NamedChoiceDialog } from './NamedChoiceDialog';
import { namedChoiceStatus, namedChoiceTitle, namedOptionLabel } from './namedChoice';

vi.mock('../../api', () => ({
  searchCards: vi.fn(),
}));

const COLORS: ChosenValue[] = [
  { kind: 'color', color: 'white' },
  { kind: 'color', color: 'red' },
];

describe('namedChoiceStatus', () => {
  it('says what the player chooses', () => {
    expect(namedChoiceStatus(COLORS, null, 'Test Prism')).toBe('chooses a color for Test Prism');
    expect(namedChoiceStatus([], { kind: 'creatureType' }, 'Test Seal')).toBe(
      'chooses a creature type for Test Seal',
    );
    expect(namedChoiceStatus([], null, 'Test Seal')).toBe('chooses a value for Test Seal');
    expect(namedChoiceStatus([{ kind: 'paid', paid: true }], null, 'Test Land')).toBe(
      'decides whether to pay for Test Land',
    );
  });
});

describe('NamedChoiceDialog', () => {
  it('names what is asked from the first option', () => {
    expect(namedChoiceTitle(COLORS)).toBe('Choose a color');
    expect(namedChoiceTitle([{ kind: 'cardType', cardType: 'land' }])).toBe('Choose a card type');
    expect(namedChoiceTitle([{ kind: 'player', seat: 1 }])).toBe('Choose an opponent');
    expect(namedChoiceTitle([{ kind: 'player', seat: 1 }], { kind: 'protector' })).toBe(
      'Choose a protector',
    );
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

  it('searches card names with autocomplete and shows server refusal errors', async () => {
    vi.mocked(searchCards).mockResolvedValue([
      { name: 'Test Alpha Blade', oracleId: 'o1', typeLine: 'Artifact' },
      { name: 'Test Beta Guard', oracleId: 'o2', typeLine: 'Creature - Human' },
    ]);
    const onChoose = vi.fn();
    render(
      <NamedChoiceDialog
        options={[]}
        choiceKind={{ kind: 'cardName', filter: null }}
        playerNames={['Ann', 'Bo']}
        errorMessage="Unknown card name"
        onChoose={onChoose}
      />,
    );

    expect(screen.getByText('Choose a card name')).toBeTruthy();
    expect(screen.getByRole('alert').textContent).toContain('Unknown card name');

    const input = screen.getByLabelText('Card name');
    fireEvent.change(input, { target: { value: 'Test' } });
    // The refusal was about the last answer, so typing a new one takes it away.
    expect(screen.queryByRole('alert')).toBeNull();

    await waitFor(() => {
      expect(searchCards).toHaveBeenCalledWith('Test', 15, null);
      expect(screen.getByText('Test Alpha Blade')).toBeTruthy();
    });

    fireEvent.click(screen.getByText('Test Alpha Blade'));
    expect(onChoose).toHaveBeenCalledWith(0, 'Test Alpha Blade');

    fireEvent.change(input, { target: { value: 'Invented Name' } });
    fireEvent.click(screen.getByRole('button', { name: 'Choose' }));
    expect(onChoose).toHaveBeenCalledWith(0, 'Invented Name');
  });

  it('sends the filter of the choice with the search and says when no name fits', async () => {
    vi.mocked(searchCards).mockResolvedValue([]);
    render(
      <NamedChoiceDialog
        options={[{ kind: 'cardName', name: 'Test Sample', interchangeableKey: 'test sample' }]}
        choiceKind={{ kind: 'cardName', filter: { not: { hasType: 'land' } } }}
        playerNames={[]}
        onChoose={vi.fn()}
      />,
    );
    // The names come from the search, not from the samples the request carries.
    expect(screen.queryByText('Test Sample')).toBeNull();
    fireEvent.change(screen.getByLabelText('Card name'), { target: { value: 'Hill' } });
    await waitFor(() => {
      expect(screen.getByRole('status').textContent).toBe('No card name fits.');
    });
    expect(searchCards).toHaveBeenLastCalledWith('Hill', 15, { not: { hasType: 'land' } });
  });

  it('shows a mana symbol for a color, with focus on the window and not on an option', () => {
    render(<NamedChoiceDialog options={COLORS} playerNames={[]} onChoose={vi.fn()} />);
    const white = screen.getByRole('button', { name: 'White' });
    expect(white.className).toContain('color-pick');
    expect(white.getAttribute('data-sound')).toBe('confirm');
    expect(white.querySelector('.mana-pip-white')?.textContent).toBe('W');
    expect(document.activeElement).toBe(screen.getByRole('dialog'));
  });

  it('filters creature types and keeps the original option index', () => {
    const options: ChosenValue[] = [
      { kind: 'creatureType', creatureType: 'Angel' },
      { kind: 'creatureType', creatureType: 'Goblin' },
      { kind: 'creatureType', creatureType: 'Zombie' },
    ];
    const onChoose = vi.fn();
    render(
      <NamedChoiceDialog
        options={options}
        choiceKind={{ kind: 'creatureType' }}
        playerNames={['Ann', 'Bo']}
        onChoose={onChoose}
      />,
    );

    expect(screen.getByText('Choose a creature type')).toBeTruthy();
    const filterInput = screen.getByLabelText('Creature type');
    fireEvent.change(filterInput, { target: { value: 'gob' } });

    expect(screen.queryByText('Angel')).toBeNull();
    expect(screen.getByText('Goblin')).toBeTruthy();

    fireEvent.click(screen.getByText('Goblin'));
    expect(onChoose).toHaveBeenCalledWith(1);
  });

  it('formats and chooses 208.2b characteristic options', () => {
    const options: [ChosenValue, ChosenValue] = [
      {
        kind: 'characteristics',
        index: 0,
        option: {
          power: 3,
          toughness: 3,
          colors: ['white'],
          subtypes: ['Beast'],
          keywords: ['vigilance'],
        },
      },
      {
        kind: 'characteristics',
        index: 1,
        option: {
          power: 2,
          toughness: 2,
          colors: [],
          subtypes: ['Construct'],
          keywords: [],
        },
      },
    ];
    expect(namedChoiceTitle(options)).toBe('Choose characteristics');
    expect(namedOptionLabel(options[0], [])).toBe('3/3 white Beast with vigilance');
    expect(namedOptionLabel(options[1], [])).toBe('2/2 Construct');
  });
});
