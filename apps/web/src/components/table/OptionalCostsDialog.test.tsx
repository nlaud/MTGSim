import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { ManaCost } from '../../generated/ManaCost';
import type { OptionalCost } from '../../generated/OptionalCost';
import { OptionalCostsDialog } from './OptionalCostsDialog';

const mana = (generic: number, green = 0): ManaCost => ({
  generic,
  white: 0,
  blue: 0,
  black: 0,
  red: 0,
  green,
  colorless: 0,
  hybrid: [],
  phyrexian: [],
  snow: 0,
  x: 0,
});

const option = (keyword: OptionalCost['keyword'], generic: number, max: number): OptionalCost => ({
  keyword,
  cost: [{ mana: mana(generic) }],
  mana: mana(generic),
  max,
});

function open(options: OptionalCost[], rules: { mayDecline?: boolean; oneOnly?: boolean } = {}) {
  const onConfirm = vi.fn();
  render(
    <OptionalCostsDialog
      mana={mana(0, 1)}
      options={options}
      mayDecline={rules.mayDecline ?? true}
      oneOnly={rules.oneOnly ?? false}
      sourceName="Test Legate"
      onConfirm={onConfirm}
    />,
  );
  return onConfirm;
}

describe('OptionalCostsDialog', () => {
  it('casts without paying', () => {
    const onConfirm = open([option('kicker', 1, 1)]);
    expect(screen.getByRole('status')).toHaveTextContent('Mana to pay: {G}');
    fireEvent.click(screen.getByRole('button', { name: /Cast without/ }));
    expect(onConfirm).toHaveBeenCalledWith([0]);
  });

  it('adds the mana of each chosen cost', () => {
    const onConfirm = open([option('kicker', 1, 1), option('kicker', 2, 1)]);
    for (const box of screen.getAllByRole('checkbox')) fireEvent.click(box);
    expect(screen.getByRole('status')).toHaveTextContent('Mana to pay: {3}{G}');
    fireEvent.click(screen.getByRole('button', { name: /Cast and pay/ }));
    expect(onConfirm).toHaveBeenCalledWith([1, 1]);
  });

  it('keeps one cost when only one can be paid', () => {
    const onConfirm = open([option('kicker', 1, 1), option('kicker', 2, 1)], { oneOnly: true });
    for (const box of screen.getAllByRole('checkbox')) fireEvent.click(box);
    fireEvent.click(screen.getByRole('button', { name: /Cast and pay/ }));
    expect(onConfirm).toHaveBeenCalledWith([0, 1]);
  });

  it('counts a multikicker up to its limit', () => {
    const onConfirm = open([option('multikicker', 1, 2)]);
    const more = screen.getByRole('button', { name: /more/i });
    fireEvent.click(more);
    fireEvent.click(more);
    expect(more).toBeDisabled();
    fireEvent.click(screen.getByRole('button', { name: /Cast and pay/ }));
    expect(onConfirm).toHaveBeenCalledWith([2]);
  });

  it('needs a cost when the spell cannot be cast without one', () => {
    open([option('kicker', 1, 1), option('buyback', 9, 0)], { mayDecline: false });
    expect(screen.getByRole('button', { name: /Cast without/ })).toBeDisabled();
    expect(screen.getByRole('checkbox', { name: /Buyback/ })).toBeDisabled();
    fireEvent.click(screen.getByRole('checkbox', { name: /Kicker/ }));
    expect(screen.getByRole('button', { name: /Cast and pay/ })).toBeEnabled();
  });
});
