import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { ModeChoiceDialog } from './ModeChoiceDialog';
import { modeRule } from './modeRule';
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

  it('allows repeating modes and removing one copy', () => {
    const onConfirm = vi.fn();
    render(
      <ModeChoiceDialog
        modes={modes}
        minModes={1}
        maxModes={3}
        allowRepeat
        onConfirm={onConfirm}
      />,
    );
    const drawBtn = screen.getByRole('checkbox', { name: /Draw a card/ });
    fireEvent.click(drawBtn);
    fireEvent.click(drawBtn);
    expect(screen.getByLabelText('Chosen 2 times')).toHaveTextContent('×2');
    fireEvent.click(screen.getByRole('button', { name: 'Remove one: Draw a card.' }));
    expect(screen.getByLabelText('Chosen 1 times')).toHaveTextContent('×1');
    fireEvent.click(screen.getByRole('checkbox', { name: /You gain 3 life/ }));
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(onConfirm).toHaveBeenCalledWith([0, 1]);
  });

  it('enforces a pawprint budget and shows mode costs and chooser notes', () => {
    const onConfirm = vi.fn();
    render(
      <ModeChoiceDialog
        modes={modes}
        minModes={0}
        maxModes={3}
        allowRepeat
        pawprintBudget={3}
        modePawprints={[1, 2, 3]}
        modeCosts={['', '{1}', '{W}']}
        chooserNote="Choosing modes for Seat 1's ability"
        onConfirm={onConfirm}
      />,
    );
    expect(screen.getByText("Choosing modes for Seat 1's ability")).toBeInTheDocument();
    expect(screen.getByText('+ {1}')).toBeInTheDocument();
    expect(screen.getByRole('status')).toHaveTextContent('0 of 3 pawprints used');
    fireEvent.click(screen.getByRole('checkbox', { name: /You gain 3 life/ }));
    expect(screen.getByRole('status')).toHaveTextContent('2 of 3 pawprints used');
    // The 3-pawprint mode exceeds the 1 remaining pawprint.
    expect(screen.getByRole('checkbox', { name: /loses 1 life/ })).toBeDisabled();
    fireEvent.click(screen.getByRole('checkbox', { name: /Draw a card/ }));
    expect(screen.getByRole('status')).toHaveTextContent('3 of 3 pawprints used');
    fireEvent.click(screen.getByRole('button', { name: 'Confirm' }));
    expect(onConfirm).toHaveBeenCalledWith([0, 1]);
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
