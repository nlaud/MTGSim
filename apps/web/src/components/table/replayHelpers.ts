import type { Phase } from '../../generated/Phase';
import type { TimelineEntry } from '../../generated/TimelineEntry';

export interface TurnMark {
  turn: number;
  step: number;
}

/** Computes the first step of each turn across the timeline. */
export function getTurnMarks(timeline: TimelineEntry[]): TurnMark[] {
  const marks: TurnMark[] = [];
  for (let i = 0; i < timeline.length; i++) {
    const entry = timeline[i];
    if (entry && (i === 0 || entry.turn !== timeline[i - 1]?.turn)) {
      marks.push({ turn: entry.turn, step: i });
    }
  }
  return marks;
}

/** Finds the first step of the next phase after currentStep. */
export function findNextPhaseStep(
  timeline: TimelineEntry[],
  currentStep: number,
  totalSteps: number,
): number {
  if (currentStep >= totalSteps || timeline.length === 0) {
    return totalSteps;
  }
  const currentIdx = Math.min(currentStep, timeline.length - 1);
  const currentEntry = timeline[currentIdx];
  if (!currentEntry) return totalSteps;
  const curPhase: Phase = currentEntry.phase;
  const curTurn: number = currentEntry.turn;

  for (let k = currentStep + 1; k < timeline.length; k++) {
    const entry = timeline[k];
    if (entry && (entry.phase !== curPhase || entry.turn !== curTurn)) {
      return k;
    }
  }
  return totalSteps;
}

/** Finds the start step of the current or previous phase before currentStep. */
export function findPrevPhaseStep(timeline: TimelineEntry[], currentStep: number): number {
  if (currentStep <= 0 || timeline.length === 0) {
    return 0;
  }
  const currentIdx = Math.min(currentStep, timeline.length - 1);
  const currentEntry = timeline[currentIdx];
  if (!currentEntry) return 0;
  const curPhase: Phase = currentEntry.phase;
  const curTurn: number = currentEntry.turn;

  // Find start of current phase
  let phaseStart = currentIdx;
  while (
    phaseStart > 0 &&
    timeline[phaseStart - 1]?.phase === curPhase &&
    timeline[phaseStart - 1]?.turn === curTurn
  ) {
    phaseStart--;
  }

  // If we are past the start of the current phase, jump to its start
  if (currentStep > phaseStart) {
    return phaseStart;
  }

  // If already at the start of current phase, jump to the start of previous phase
  if (phaseStart === 0) {
    return 0;
  }
  const prevIdx = phaseStart - 1;
  const prevEntry = timeline[prevIdx];
  if (!prevEntry) return 0;
  const prevPhase: Phase = prevEntry.phase;
  const prevTurn: number = prevEntry.turn;
  let prevStart = prevIdx;
  while (
    prevStart > 0 &&
    timeline[prevStart - 1]?.phase === prevPhase &&
    timeline[prevStart - 1]?.turn === prevTurn
  ) {
    prevStart--;
  }
  return prevStart;
}

/** Finds the first step of the next turn after currentStep. */
export function findNextTurnStep(
  timeline: TimelineEntry[],
  currentStep: number,
  totalSteps: number,
): number {
  if (currentStep >= totalSteps || timeline.length === 0) {
    return totalSteps;
  }
  const currentIdx = Math.min(currentStep, timeline.length - 1);
  const currentEntry = timeline[currentIdx];
  if (!currentEntry) return totalSteps;
  const curTurn: number = currentEntry.turn;

  for (let k = currentStep + 1; k < timeline.length; k++) {
    const t = timeline[k]?.turn;
    if (t !== undefined && t > curTurn) {
      return k;
    }
  }
  return totalSteps;
}

/** Finds the start step of the current or previous turn before currentStep. */
export function findPrevTurnStep(timeline: TimelineEntry[], currentStep: number): number {
  if (currentStep <= 0 || timeline.length === 0) {
    return 0;
  }
  const currentIdx = Math.min(currentStep, timeline.length - 1);
  const currentEntry = timeline[currentIdx];
  if (!currentEntry) return 0;
  const curTurn: number = currentEntry.turn;

  let turnStart = currentIdx;
  while (turnStart > 0 && timeline[turnStart - 1]?.turn === curTurn) {
    turnStart--;
  }

  if (currentStep > turnStart) {
    return turnStart;
  }

  if (turnStart === 0) {
    return 0;
  }
  const prevIdx = turnStart - 1;
  const prevEntry = timeline[prevIdx];
  if (!prevEntry) return 0;
  const prevTurn: number = prevEntry.turn;
  let prevStart = prevIdx;
  while (prevStart > 0 && timeline[prevStart - 1]?.turn === prevTurn) {
    prevStart--;
  }
  return prevStart;
}

/** Finds the first step of a given turn number. */
export function findTurnStartStep(timeline: TimelineEntry[], targetTurn: number): number {
  for (let k = 0; k < timeline.length; k++) {
    if (timeline[k]?.turn === targetTurn) {
      return k;
    }
  }
  const lastTurn = timeline[timeline.length - 1]?.turn;
  if (lastTurn !== undefined && targetTurn > lastTurn) {
    return timeline.length;
  }
  return 0;
}
