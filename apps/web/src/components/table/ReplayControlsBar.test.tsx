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
        onPerspectiveChange={vi.fn()}
        onTakeOver={vi.fn()}
      />,
    );

    const turnInput = screen.getByLabelText(/jump to turn/i);
    expect(turnInput).toHaveValue(1);

    fireEvent.keyDown(turnInput, { key: 'Enter' });
    // Step 2 is the first decision where turn === 1
    expect(handleStepChange).toHaveBeenCalledWith(2);
  });

  it('renders turn marks with Mulligans and Turn labels', () => {
    const { container } = render(
      <ReplayControlsBar
        totalSteps={5}
        step={0}
        timeline={mockTimeline}
        playerCount={2}
        playerNames={['Alice', 'Bob']}
        perspective="full"
        onStepChange={vi.fn()}
        onPerspectiveChange={vi.fn()}
        onTakeOver={vi.fn()}
      />,
    );

    const marks = container.querySelectorAll('.replay-turn-mark');
    expect(marks.length).toBeGreaterThanOrEqual(2);
    expect(marks[0]?.getAttribute('title')).toBe('Mulligans');
    expect(marks[1]?.getAttribute('title')).toBe('Turn 1');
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
