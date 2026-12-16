import type { Phase } from '../../generated/Phase';
import type { TimelineEntry } from '../../generated/TimelineEntry';

export interface TurnMark {
  turn: number;
  step: number;
}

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

export function findPrevPhaseStep(timeline: TimelineEntry[], currentStep: number): number {
  if (currentStep <= 0 || timeline.length === 0) {
    return 0;
  }
  const currentIdx = Math.min(currentStep, timeline.length - 1);
  const currentEntry = timeline[currentIdx];
  if (!currentEntry) return 0;
  const curPhase: Phase = currentEntry.phase;
  const curTurn: number = currentEntry.turn;

  let phaseStart = currentIdx;
  while (
    phaseStart > 0 &&
    timeline[phaseStart - 1]?.phase === curPhase &&
    timeline[phaseStart - 1]?.turn === curTurn
  ) {
    phaseStart--;
  }

  if (currentStep > phaseStart) {
    return phaseStart;
  }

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

export type StepUnit = 'decision' | 'phase' | 'turn';
export type StepDirection = -1 | 1;

interface StepModifiers {
  shiftKey: boolean;
  ctrlKey: boolean;
  metaKey: boolean;
}

export function stepUnit({ shiftKey, ctrlKey, metaKey }: StepModifiers): StepUnit {
  if (shiftKey && (ctrlKey || metaKey)) return 'turn';
  return shiftKey ? 'phase' : 'decision';
}

export function canStep(direction: StepDirection, step: number, totalSteps: number): boolean {
  return direction < 0 ? step > 0 : step < totalSteps;
}

export function stepTarget(
  timeline: TimelineEntry[],
  step: number,
  totalSteps: number,
  direction: StepDirection,
  unit: StepUnit,
): number {
  if (unit === 'decision') return step + direction;
  if (direction < 0) {
    return unit === 'turn' ? findPrevTurnStep(timeline, step) : findPrevPhaseStep(timeline, step);
  }
  return unit === 'turn'
    ? findNextTurnStep(timeline, step, totalSteps)
    : findNextPhaseStep(timeline, step, totalSteps);
}

export function thumbPosition(step: number, totalSteps: number, thumbWidth: string): string {
  const ratio = totalSteps > 0 ? step / totalSteps : 0;
  return `calc(${thumbWidth} / 2 + (100% - ${thumbWidth}) * ${ratio.toString()})`;
}
