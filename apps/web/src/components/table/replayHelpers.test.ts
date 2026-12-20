import { describe, expect, it } from 'vitest';
import type { TimelineEntry } from '../../generated/TimelineEntry';
import {
  findNextPhaseStep,
  findNextTurnStep,
  findPrevPhaseStep,
  findPrevTurnStep,
  findTurnStartStep,
  canStep,
  getTurnMarks,
  stepTarget,
  stepUnit,
  thumbPosition,
} from './replayHelpers';

function makeEntry(
  index: number,
  turn: number,
  phase: TimelineEntry['phase'],
  step: TimelineEntry['step'],
): TimelineEntry {
  return {
    index,
    turn,
    phase,
    step,
    activeSeat: 0,
    decidingSeat: 0,
    label: `Action ${index.toString()}`,
  };
}

describe('replayHelpers', () => {
  const sampleTimeline: TimelineEntry[] = [
    makeEntry(0, 1, 'beginning', 'untap'),
    makeEntry(1, 1, 'beginning', 'upkeep'),
    makeEntry(2, 1, 'preCombatMain', 'preCombatMain'),
    makeEntry(3, 1, 'preCombatMain', 'preCombatMain'),
    makeEntry(4, 1, 'ending', 'endStep'),
    makeEntry(5, 2, 'beginning', 'untap'),
    makeEntry(6, 2, 'beginning', 'draw'),
    makeEntry(7, 2, 'preCombatMain', 'preCombatMain'),
  ];
  const totalSteps = 8;

  it('computes turn marks correctly', () => {
    const marks = getTurnMarks(sampleTimeline);
    expect(marks).toEqual([
      { turn: 1, step: 0 },
      { turn: 2, step: 5 },
    ]);
  });

  describe('findNextPhaseStep', () => {
    it('jumps from beginning to preCombatMain in turn 1', () => {
      expect(findNextPhaseStep(sampleTimeline, 0, totalSteps)).toBe(2);
      expect(findNextPhaseStep(sampleTimeline, 1, totalSteps)).toBe(2);
    });

    it('jumps from preCombatMain to ending in turn 1', () => {
      expect(findNextPhaseStep(sampleTimeline, 2, totalSteps)).toBe(4);
      expect(findNextPhaseStep(sampleTimeline, 3, totalSteps)).toBe(4);
    });

    it('jumps across turn boundary from ending to turn 2 beginning', () => {
      expect(findNextPhaseStep(sampleTimeline, 4, totalSteps)).toBe(5);
    });

    it('jumps to totalSteps at the end of timeline', () => {
      expect(findNextPhaseStep(sampleTimeline, 7, totalSteps)).toBe(8);
      expect(findNextPhaseStep(sampleTimeline, 8, totalSteps)).toBe(8);
    });
  });

  describe('findPrevPhaseStep', () => {
    it('jumps to start of current phase if past start', () => {
      expect(findPrevPhaseStep(sampleTimeline, 1)).toBe(0);
      expect(findPrevPhaseStep(sampleTimeline, 3)).toBe(2);
      expect(findPrevPhaseStep(sampleTimeline, 6)).toBe(5);
    });

    it('jumps to start of previous phase if at start of current phase', () => {
      expect(findPrevPhaseStep(sampleTimeline, 2)).toBe(0);
      expect(findPrevPhaseStep(sampleTimeline, 4)).toBe(2);
      expect(findPrevPhaseStep(sampleTimeline, 5)).toBe(4);
      expect(findPrevPhaseStep(sampleTimeline, 7)).toBe(5);
    });

    it('stops at 0 when at step 0', () => {
      expect(findPrevPhaseStep(sampleTimeline, 0)).toBe(0);
    });
  });

  describe('findNextTurnStep', () => {
    it('jumps to next turn start from anywhere in turn 1', () => {
      expect(findNextTurnStep(sampleTimeline, 0, totalSteps)).toBe(5);
      expect(findNextTurnStep(sampleTimeline, 2, totalSteps)).toBe(5);
      expect(findNextTurnStep(sampleTimeline, 4, totalSteps)).toBe(5);
    });

    it('jumps to totalSteps when in the last turn', () => {
      expect(findNextTurnStep(sampleTimeline, 5, totalSteps)).toBe(8);
      expect(findNextTurnStep(sampleTimeline, 7, totalSteps)).toBe(8);
    });
  });

  describe('findPrevTurnStep', () => {
    it('jumps to start of current turn if past start', () => {
      expect(findPrevTurnStep(sampleTimeline, 2)).toBe(0);
      expect(findPrevTurnStep(sampleTimeline, 4)).toBe(0);
      expect(findPrevTurnStep(sampleTimeline, 6)).toBe(5);
      expect(findPrevTurnStep(sampleTimeline, 7)).toBe(5);
    });

    it('jumps to start of previous turn if at start of current turn', () => {
      expect(findPrevTurnStep(sampleTimeline, 5)).toBe(0);
    });

    it('stops at 0 when at turn 1 start', () => {
      expect(findPrevTurnStep(sampleTimeline, 0)).toBe(0);
    });
  });

  describe('findTurnStartStep', () => {
    it('finds start step for existing turns', () => {
      expect(findTurnStartStep(sampleTimeline, 1)).toBe(0);
      expect(findTurnStartStep(sampleTimeline, 2)).toBe(5);
    });

    it('handles out of bounds turn gracefully', () => {
      expect(findTurnStartStep(sampleTimeline, 0)).toBe(0);
      expect(findTurnStartStep(sampleTimeline, 99)).toBe(totalSteps);
    });
  });

  it('reads the step unit from the modifier keys, with Cmd as Ctrl', () => {
    const none = { shiftKey: false, ctrlKey: false, metaKey: false };
    expect(stepUnit(none)).toBe('decision');
    expect(stepUnit({ ...none, ctrlKey: true })).toBe('decision');
    expect(stepUnit({ ...none, shiftKey: true })).toBe('phase');
    expect(stepUnit({ ...none, shiftKey: true, ctrlKey: true })).toBe('turn');
    expect(stepUnit({ ...none, shiftKey: true, metaKey: true })).toBe('turn');
  });

  it('knows when a step is possible', () => {
    expect(canStep(-1, 0, 5)).toBe(false);
    expect(canStep(-1, 1, 5)).toBe(true);
    expect(canStep(1, 5, 5)).toBe(false);
    expect(canStep(1, 4, 5)).toBe(true);
  });

  it('picks the target of a step in one place', () => {
    expect(stepTarget(sampleTimeline, 3, 8, 1, 'decision')).toBe(4);
    expect(stepTarget(sampleTimeline, 3, 8, -1, 'decision')).toBe(2);
    expect(stepTarget(sampleTimeline, 3, 8, 1, 'phase')).toBe(
      findNextPhaseStep(sampleTimeline, 3, 8),
    );
    expect(stepTarget(sampleTimeline, 3, 8, -1, 'turn')).toBe(findPrevTurnStep(sampleTimeline, 3));
  });

  it('puts the first and last step on the ends of the thumb travel', () => {
    expect(thumbPosition(0, 10, '14px')).toBe('calc(14px / 2 + (100% - 14px) * 0)');
    expect(thumbPosition(10, 10, '14px')).toBe('calc(14px / 2 + (100% - 14px) * 1)');
    expect(thumbPosition(0, 0, '14px')).toBe('calc(14px / 2 + (100% - 14px) * 0)');
  });
});
