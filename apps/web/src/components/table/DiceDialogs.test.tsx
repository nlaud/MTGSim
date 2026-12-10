import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import {
  CoinCallDialog,
  IgnoreDieRollDialog,
  ModifyDieRollDialog,
  StoredDieRollsDialog,
} from './DiceDialogs';

describe('CoinCallDialog', () => {
  it('calls the side that was clicked', () => {
    const onCall = vi.fn();
    render(<CoinCallDialog onCall={onCall} />);
    fireEvent.click(screen.getByRole('button', { name: 'Call tails' }));
    expect(onCall).toHaveBeenCalledWith('tails');
  });
});

describe('ModifyDieRollDialog', () => {
  const options = [
    { description: 'add 2', sourceName: 'Test Charm', isReroll: false, cost: [], canPay: true },
  ];
  it('applies the option to the clicked die', () => {
    const onChoose = vi.fn();
    render(
      <ModifyDieRollDialog
        rolls={[
          [6, 2],
          [6, 5],
        ]}
        options={options}
        onChoose={onChoose}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Die 2: d6 showing 5' }));
    fireEvent.click(screen.getByRole('button', { name: /add 2/ }));
    expect(onChoose).toHaveBeenCalledWith(0, 1);
  });
  it('leaves the table clickable when permanents can be tapped for mana', () => {
    render(
      <ModifyDieRollDialog rolls={[[6, 2]]} options={options} canTapMana onChoose={vi.fn()} />,
    );
    expect(document.querySelector('.modal-backdrop.pass-through')).not.toBeNull();
    expect(screen.getByText(/Click a land to tap it for mana/)).toBeTruthy();
  });
  it('blocks the table when there is no mana to tap', () => {
    render(<ModifyDieRollDialog rolls={[[6, 2]]} options={options} onChoose={vi.fn()} />);
    expect(document.querySelector('.modal-backdrop.pass-through')).toBeNull();
  });
  it('keeps the roll', () => {
    const onChoose = vi.fn();
    render(<ModifyDieRollDialog rolls={[[6, 2]]} options={options} onChoose={onChoose} />);
    fireEvent.click(screen.getByRole('button', { name: /Keep the roll/ }));
    expect(onChoose).toHaveBeenCalledWith(null, 0);
  });
});

describe('IgnoreDieRollDialog', () => {
  it('lets only tied dice be clicked', () => {
    const onChoose = vi.fn();
    render(
      <IgnoreDieRollDialog
        rolls={[
          [6, 1],
          [6, 4],
          [6, 1],
        ]}
        tiedIndices={[0, 2]}
        onChoose={onChoose}
      />,
    );
    expect(screen.queryByRole('button', { name: 'Die 2: d6 showing 4' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Die 3: d6 showing 1' }));
    expect(onChoose).toHaveBeenCalledWith(2);
  });
});

describe('StoredDieRollsDialog', () => {
  it('confirms the toggled dice', () => {
    const onConfirm = vi.fn();
    render(
      <StoredDieRollsDialog
        rolls={[
          [6, 3],
          [8, 8],
        ]}
        onConfirm={onConfirm}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Stored die 2: d8 showing 8' }));
    fireEvent.click(screen.getByRole('button', { name: /Reroll 1 die/ }));
    expect(onConfirm).toHaveBeenCalledWith([1]);
  });
});
