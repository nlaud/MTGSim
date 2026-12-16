import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { TimelineEntry } from '../../generated/TimelineEntry';
import { ReplayControlsBar } from './ReplayControlsBar';

const mockTimeline: TimelineEntry[] = [
  {
    index: 0,
    turn: 0,
    phase: 'beginning',
    step: 'untap',
    activeSeat: 0,
    decidingSeat: 0,
    label: 'Keep opening hand',
  },
  {
    index: 1,
    turn: 0,
    phase: 'beginning',
    step: 'untap',
    activeSeat: 0,
    decidingSeat: 1,
    label: 'Keep opening hand',
  },
  {
    index: 2,
    turn: 1,
    phase: 'preCombatMain',
    step: 'preCombatMain',
    activeSeat: 0,
    decidingSeat: 0,
    label: 'Play land',
  },
  {
    index: 3,
    turn: 1,
    phase: 'preCombatMain',
    step: 'preCombatMain',
    activeSeat: 0,
    decidingSeat: 0,
    label: 'Pass priority',
  },
  {
    index: 4,
    turn: 2,
    phase: 'preCombatMain',
    step: 'preCombatMain',
    activeSeat: 1,
    decidingSeat: 1,
    label: 'Pass priority',
  },
];

describe('ReplayControlsBar', () => {
  it('formats decision pill with decider name and label', () => {
    render(
      <ReplayControlsBar
        totalSteps={5}
        step={0}
        timeline={mockTimeline}
        playerCount={2}
        playerNames={['Alice', 'Bob']}
        perspective="full"
        onStepChange={vi.fn()}
        onStep={vi.fn()}
        onPerspectiveChange={vi.fn()}
        onTakeOver={vi.fn()}
      />,
    );

    expect(screen.getByText('Alice: Keep opening hand')).toBeInTheDocument();
  });

  it('shows Turn 1 and jumps to first decision of turn 1 on enter', () => {
    const handleStepChange = vi.fn();
    render(
      <ReplayControlsBar
        totalSteps={5}
        step={0}
        timeline={mockTimeline}
        playerCount={2}
        playerNames={['Alice', 'Bob']}
        perspective="full"
        onStepChange={handleStepChange}
        onStep={vi.fn()}
        onPerspectiveChange={vi.fn()}
        onTakeOver={vi.fn()}
      />,
    );

    const turnInput = screen.getByLabelText(/jump to turn/i);
    expect(turnInput).toHaveValue(1);

    fireEvent.keyDown(turnInput, { key: 'Enter' });
    expect(handleStepChange).toHaveBeenCalledWith(2);
  });

  it('draws one mark for each turn', () => {
    const { container } = render(
      <ReplayControlsBar
        totalSteps={4}
        step={0}
        timeline={mockTimeline}
        playerCount={2}
        playerNames={['Alice', 'Bob']}
        perspective="full"
        onStepChange={vi.fn()}
        onStep={vi.fn()}
        onPerspectiveChange={vi.fn()}
        onTakeOver={vi.fn()}
      />,
    );

    expect(container.querySelectorAll('.replay-turn-mark')).toHaveLength(3);
    expect(container.querySelectorAll('.replay-turn-mark.active')).toHaveLength(1);
  });

  it('steps by a decision, a phase or a turn from the same Previous and Next buttons', () => {
    const onStep = vi.fn();
    render(
      <ReplayControlsBar
        totalSteps={5}
        step={2}
        timeline={mockTimeline}
        playerCount={2}
        perspective={0}
        onStepChange={vi.fn()}
        onStep={onStep}
        onPerspectiveChange={vi.fn()}
        onTakeOver={vi.fn()}
      />,
    );

    const next = screen.getByRole('button', { name: 'Next decision' });
    fireEvent.click(next);
    fireEvent.click(next, { shiftKey: true });
    fireEvent.click(next, { shiftKey: true, ctrlKey: true });
    fireEvent.click(screen.getByRole('button', { name: 'Previous decision' }), {
      shiftKey: true,
      metaKey: true,
    });
    expect(onStep.mock.calls).toEqual([
      [1, 'decision'],
      [1, 'phase'],
      [1, 'turn'],
      [-1, 'turn'],
    ]);
    expect(next).toHaveAttribute('title', expect.stringContaining('Shift for a phase'));
    expect(screen.queryByRole('button', { name: /First|Last|Back/ })).not.toBeInTheDocument();
  });

  it('disables Previous at the start and Next at the end', () => {
    const { rerender } = render(
      <ReplayControlsBar
        totalSteps={5}
        step={0}
        timeline={mockTimeline}
        playerCount={2}
        perspective={0}
        onStepChange={vi.fn()}
        onStep={vi.fn()}
        onPerspectiveChange={vi.fn()}
        onTakeOver={vi.fn()}
      />,
    );
    expect(screen.getByRole('button', { name: 'Previous decision' })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Next decision' })).toBeEnabled();
    rerender(
      <ReplayControlsBar
        totalSteps={5}
        step={5}
        timeline={mockTimeline}
        playerCount={2}
        perspective={0}
        onStepChange={vi.fn()}
        onStep={vi.fn()}
        onPerspectiveChange={vi.fn()}
        onTakeOver={vi.fn()}
      />,
    );
    expect(screen.getByRole('button', { name: 'Next decision' })).toBeDisabled();
  });

  it('provides perspective options including Full information and seats', () => {
    const handlePerspectiveChange = vi.fn();
    render(
      <ReplayControlsBar
        totalSteps={5}
        step={2}
        timeline={mockTimeline}
        playerCount={2}
        playerNames={['Alice', 'Bob']}
        perspective="full"
        onStepChange={vi.fn()}
        onStep={vi.fn()}
        onPerspectiveChange={handlePerspectiveChange}
        onTakeOver={vi.fn()}
      />,
    );

    const select = screen.getByLabelText(/perspective/i);
    expect(select).toBeInTheDocument();

    fireEvent.change(select, { target: { value: '0' } });
    expect(handlePerspectiveChange).toHaveBeenCalledWith(0);
  });
});
