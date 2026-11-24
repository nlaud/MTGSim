import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { ModeChoiceDialog } from './ModeChoiceDialog';
import { modeRule } from './modeRule';
import { SacrificeChoiceDialog } from './SacrificeChoiceDialog';
import { CrewChoiceDialog } from './CrewChoiceDialog';
import { OptionalAbilityDialog } from './OptionalAbilityDialog';
import { XValueDialog } from './XValueDialog';

describe('modeRule', () => {
  it('says how many modes to pick', () => {
    expect(modeRule(1, 1, 3)).toBe('Choose one');
    expect(modeRule(2, 2, 3)).toBe('Choose two');
    expect(modeRule(1, 2, 2)).toBe('Choose one or both');
    expect(modeRule(1, 3, 3)).toBe('Choose one or more');
    expect(modeRule(0, 2, 4)).toBe('Choose zero to two');
    expect(modeRule(0, 3, 3)).toBe('Choose any number');
  });
});

describe('ModeChoiceDialog', () => {
  const modes = ['Draw a card.', 'You gain 3 life.', 'Target player loses 1 life.'];

  it('picks one mode and confirms it', () => {
    const onConfirm = vi.fn();
    render(<ModeChoiceDialog modes={modes} minModes={1} maxModes={1} onConfirm={onConfirm} />);
    expect(screen.getByText('Choose one')).toBeInTheDocument();
    const confirm = screen.getByRole('button', { name: 'Confirm' });
    expect(confirm).toBeDisabled();
    fireEvent.click(screen.getByRole('radio', { name: /gain 3 life/ }));
    // A second pick replaces the first.
    fireEvent.click(screen.getByRole('radio', { name: /Draw a card/ }));
    expect(confirm).toBeEnabled();
    fireEvent.click(confirm);
    expect(onConfirm).toHaveBeenCalledWith([0]);
  });

  it('picks exactly two modes and sends them in the order the card lists them', () => {
    const onConfirm = vi.fn();
    render(<ModeChoiceDialog modes={modes} minModes={2} maxModes={2} onConfirm={onConfirm} />);
    fireEvent.click(screen.getByRole('checkbox', { name: /loses 1 life/ }));
    const confirm = screen.getByRole('button', { name: 'Confirm' });
    expect(confirm).toBeDisabled();
    fireEvent.click(screen.getByRole('checkbox', { name: /Draw a card/ }));
    // The two picks are in, so the third mode cannot be picked.
    expect(screen.getByRole('checkbox', { name: /gain 3 life/ })).toBeDisabled();
    fireEvent.click(confirm);
    expect(onConfirm).toHaveBeenCalledWith([0, 2]);
  });

  it('allows one or more modes', () => {
    const onConfirm = vi.fn();
    render(<ModeChoiceDialog modes={modes} minModes={1} maxModes={3} onConfirm={onConfirm} />);
    expect(screen.getByText('Choose one or more')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('checkbox', { name: /Draw a card/ }));
    fireEvent.click(screen.getByRole('checkbox', { name: /gain 3 life/ }));
    fireEvent.click(screen.getByRole('checkbox', { name: /loses 1 life/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(onConfirm).toHaveBeenCalledWith([0, 1, 2]);
  });

  it('allows any number of modes for a kicked spell', () => {
    const onConfirm = vi.fn();
    render(<ModeChoiceDialog modes={modes} minModes={0} maxModes={3} onConfirm={onConfirm} />);
    expect(screen.getByText('Choose any number')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('checkbox', { name: /Draw a card/ }));
    fireEvent.click(screen.getByRole('checkbox', { name: /loses 1 life/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(onConfirm).toHaveBeenCalledWith([0, 2]);
  });

  it('offers to cancel the cast', () => {
    const onCancel = vi.fn();
    render(
      <ModeChoiceDialog
        modes={modes}
        minModes={1}
        maxModes={1}
        onConfirm={vi.fn()}
        onCancel={onCancel}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onCancel).toHaveBeenCalledOnce();
  });

  it('marks its confirm button for Space and the confirm sound', () => {
    render(<ModeChoiceDialog modes={modes} minModes={1} maxModes={1} onConfirm={vi.fn()} />);
    const confirm = screen.getByRole('button', { name: 'Confirm' });
    expect(confirm).toHaveAttribute('data-space-primary');
    expect(confirm).toHaveAttribute('data-sound', 'confirm');
  });
});

describe('XValueDialog', () => {
  it('accepts a number far past what a double holds', () => {
    const onConfirm = vi.fn();
    render(<XValueDialog min="0" max={null} onConfirm={onConfirm} />);
    fireEvent.change(screen.getByLabelText('X'), {
      target: { value: '123,456,789,012,345,678,901,234' },
    });
    expect(screen.getByRole('status')).toHaveTextContent('X = 123,456,789,012,345,678,901,234');
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(onConfirm).toHaveBeenCalledWith('123456789012345678901234');
  });

  it('rejects text that is not a whole number and values outside the limits', () => {
    render(<XValueDialog min="2" max="10" onConfirm={vi.fn()} />);
    const input = screen.getByLabelText('X');
    const confirm = screen.getByRole('button', { name: 'Confirm' });
    expect(confirm).toBeEnabled();
    for (const bad of ['1', '11', '-3', '2.5', 'abc', '']) {
      fireEvent.change(input, { target: { value: bad } });
      expect(confirm).toBeDisabled();
      expect(screen.getByRole('status')).toHaveTextContent('A whole number from 2 to 10.');
    }
    fireEvent.change(input, { target: { value: '10' } });
    expect(confirm).toBeEnabled();
    expect(screen.getByRole('status')).toHaveTextContent('X = 10');
  });

  it('starts at the lowest value and can cancel the cast', () => {
    const onCancel = vi.fn();
    render(<XValueDialog min="0" max={null} onConfirm={vi.fn()} onCancel={onCancel} />);
    expect(screen.getByLabelText('X')).toHaveValue('0');
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onCancel).toHaveBeenCalledOnce();
  });
});

describe('SacrificeChoiceDialog', () => {
  const names: Record<number, string> = { 1: 'Test Squire', 2: 'Test Hound' };
  const nameOf = (id: number) => names[id] ?? 'Unknown';

  it('picks single permanents with a toggle', () => {
    const onConfirm = vi.fn();
    render(
      <SacrificeChoiceDialog
        options={[
          [1, '1'],
          [2, '1'],
        ]}
        count="1"
        nameOf={nameOf}
        onConfirm={onConfirm}
      />,
    );
    const confirm = screen.getByRole('button', { name: 'Sacrifice' });
    expect(confirm).toBeDisabled();
    fireEvent.click(screen.getByRole('checkbox', { name: 'Sacrifice Test Hound' }));
    // One is all the cost takes, so the other cannot be added.
    expect(screen.getByRole('checkbox', { name: 'Sacrifice Test Squire' })).toBeDisabled();
    expect(screen.getByRole('status')).toHaveTextContent('1 of 1 chosen');
    fireEvent.click(confirm);
    expect(onConfirm).toHaveBeenCalledWith([[2, '1']]);
  });

  it('takes quantities from piles with a running total', () => {
    const onConfirm = vi.fn();
    render(
      <SacrificeChoiceDialog
        options={[
          [1, '1000000000000'],
          [2, '3'],
        ]}
        count="5"
        nameOf={nameOf}
        onConfirm={onConfirm}
      />,
    );
    expect(screen.getByText('pile of 1,000,000,000,000')).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText('Quantity of Test Hound'), { target: { value: '3' } });
    expect(screen.getByRole('status')).toHaveTextContent('3 of 5 chosen');
    expect(screen.getByRole('button', { name: 'Sacrifice' })).toBeDisabled();
    // Rest fills the cost from the other pile.
    fireEvent.click(screen.getByRole('button', { name: 'Rest as Test Squire' }));
    expect(screen.getByRole('status')).toHaveTextContent('5 of 5 chosen');
    fireEvent.click(screen.getByRole('button', { name: 'Sacrifice' }));
    expect(onConfirm).toHaveBeenCalledWith([
      [1, '2'],
      [2, '3'],
    ]);
  });

  it('refuses more than a pile holds and more than the cost takes', () => {
    render(
      <SacrificeChoiceDialog options={[[1, '2']]} count="1" nameOf={nameOf} onConfirm={vi.fn()} />,
    );
    const input = screen.getByLabelText('Quantity of Test Squire');
    fireEvent.change(input, { target: { value: '3' } });
    expect(input).toHaveAttribute('aria-invalid', 'true');
    expect(screen.getByRole('button', { name: 'Sacrifice' })).toBeDisabled();
    fireEvent.change(input, { target: { value: '2' } });
    expect(screen.getByRole('status')).toHaveTextContent('1 too many');
    expect(screen.getByRole('button', { name: 'Sacrifice' })).toBeDisabled();
  });

  it('can cancel the cast', () => {
    const onCancel = vi.fn();
    render(
      <SacrificeChoiceDialog
        options={[[1, '1']]}
        count="1"
        nameOf={nameOf}
        onConfirm={vi.fn()}
        onCancel={onCancel}
      />,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onCancel).toHaveBeenCalledOnce();
  });
});

describe('CrewChoiceDialog', () => {
  const names: Record<number, string> = { 1: 'Test Squire', 2: 'Test Hound' };
  const nameOf = (id: number) => names[id] ?? 'Unknown';

  it('needs enough power before it confirms', () => {
    const onConfirm = vi.fn();
    render(
      <CrewChoiceDialog
        options={[
          [1, '1', 1],
          [2, '1', 3],
        ]}
        power={3}
        nameOf={nameOf}
        vehicleName="Test Rig"
        onConfirm={onConfirm}
      />,
    );
    const confirm = screen.getByRole('button', { name: 'Crew' });
    expect(confirm).toBeDisabled();
    fireEvent.click(screen.getByRole('checkbox', { name: 'Tap Test Squire' }));
    expect(screen.getByRole('status')).toHaveTextContent('Power 1 of 3');
    expect(confirm).toBeDisabled();
    fireEvent.click(screen.getByRole('checkbox', { name: 'Tap Test Hound' }));
    expect(screen.getByRole('status')).toHaveTextContent('Power 4 of 3');
    fireEvent.click(confirm);
    expect(onConfirm).toHaveBeenCalledWith([
      [1, '1'],
      [2, '1'],
    ]);
  });

  it('takes part of a pile and can cancel', () => {
    const onConfirm = vi.fn();
    const onCancel = vi.fn();
    render(
      <CrewChoiceDialog
        options={[[1, '5', 2]]}
        power={4}
        nameOf={nameOf}
        onConfirm={onConfirm}
        onCancel={onCancel}
      />,
    );
    fireEvent.change(screen.getByLabelText('Quantity of Test Squire'), { target: { value: '2' } });
    fireEvent.click(screen.getByRole('button', { name: 'Crew' }));
    expect(onConfirm).toHaveBeenCalledWith([[1, '2']]);
    fireEvent.click(screen.getByRole('button', { name: 'Cancel' }));
    expect(onCancel).toHaveBeenCalledOnce();
  });
});

describe('OptionalAbilityDialog', () => {
  it('answers yes or no', () => {
    const onAnswer = vi.fn();
    render(<OptionalAbilityDialog sourceName="Test Scribe" onAnswer={onAnswer} />);
    fireEvent.click(screen.getByRole('button', { name: 'Yes' }));
    expect(onAnswer).toHaveBeenLastCalledWith(true);
    fireEvent.click(screen.getByRole('button', { name: 'No' }));
    expect(onAnswer).toHaveBeenLastCalledWith(false);
  });
});
