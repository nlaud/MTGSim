import { useCallback, useEffect, useRef, useState } from 'react';
import type { SpecialActionKind } from '../../generated/SpecialActionKind';
import type { DecisionRequest } from '../../generated/DecisionRequest';
import type { GroupId } from '../../generated/GroupId';
import type { PriorityAction } from '../../generated/PriorityAction';
import type { Step } from '../../generated/Step';

/**
 * True when the seat that holds priority can do something other than pass.
 * The engine decides this: it lists an action only when it is fully legal (timing,
 * costs and, once spells exist, legal targets), so a list with only mana abilities
 * (rule 605) means pass is the only real choice. Any other action, such as a loyalty ability
 * or a tap ability, holds priority. New action kinds need no change here.
 */
export function priorityHasActions(request: DecisionRequest): boolean {
  return (
    request.kind === 'priority' &&
    request.actions.some((a) => a.kind !== 'activateAbility' || !a.isManaAbility)
  );
}

/** The actions of one kind from a list of priority actions. */
export function actionsOfKind<K extends PriorityAction['kind']>(
  actions: PriorityAction[],
  kind: K,
): Extract<PriorityAction, { kind: K }>[] {
  return actions.filter((action): action is Extract<PriorityAction, { kind: K }> => {
    return action.kind === kind;
  });
}

/**
 * The permanents with an ability the player can activate now: loyalty abilities, Equip, Crew
 * and every other ability that is not a mana ability, and special actions such as turning a
 * permanent face up. A mana ability does not count, or each untapped land would glow all the time. The engine lists an action only when it is legal.
 */
export function activatableAbilityIds(request: DecisionRequest | null): GroupId[] {
  if (request?.kind !== 'priority') {
    return [];
  }
  const ids = new Set<GroupId>();
  for (const action of actionsOfKind(request.actions, 'activateAbility')) {
    if (!action.isManaAbility) ids.add(action.groupId);
  }
  // A click on a permanent takes its special actions too (rule 116.2). A door is unlocked by a
  // click on its own half of the Room, which glows instead of the whole permanent.
  for (const { groupId, action } of specialActions(request)) {
    if (action.kind !== 'unlockDoor') ids.add(groupId);
  }
  return [...ids];
}

/** The doors of Rooms the player can unlock now, each a click on its half of the card (rule 709.5). */
export function unlockableDoors(
  request: DecisionRequest | null,
): { groupId: GroupId; door: number }[] {
  return specialActions(request).flatMap(({ groupId, action }) =>
    action.kind === 'unlockDoor' ? [{ groupId, door: action.door }] : [],
  );
}

/** The special actions the priority request lets the player take, by permanent (rule 116.2). */
export function specialActions(
  request: DecisionRequest | null,
): { groupId: GroupId; action: SpecialActionKind }[] {
  if (request?.kind !== 'priority') {
    return [];
  }
  return actionsOfKind(request.actions, 'special').map((a) => ({
    groupId: a.groupId,
    action: a.action,
  }));
}

/** The hand groups that the priority request lets the player play as a land. */
export function playableLandIds(request: DecisionRequest | null): GroupId[] {
  if (request?.kind !== 'priority') {
    return [];
  }
  return actionsOfKind(request.actions, 'playLand').map((action) => action.groupId);
}

/** Full control per seat. A seat missing from the map has auto pass on. */
export type FullControlBySeat = Readonly<Record<number, boolean>>;

/** What the auto pass rules read from the game view. */
export interface PriorityContext {
  step: Step;
  activePlayer: number;
  /** The stack, top first. */
  stack: readonly { state: { controller: number } }[];
  /** Whether the last change to the stack was an object resolving. */
  stackJustResolved: boolean;
}

/**
 * The steps where a player keeps priority with an empty stack and something to do, on their
 * own turn and on an opponent's turn. These are the default stops of MTG Arena.
 */
const OWN_TURN_STOPS: readonly Step[] = [
  'preCombatMain',
  'declareBlockers',
  'firstStrikeCombatDamage',
  'postCombatMain',
];
const OPPONENT_TURN_STOPS: readonly Step[] = [
  'declareAttackers',
  'declareBlockers',
  'firstStrikeCombatDamage',
  'endStep',
];

/**
 * True when the client passes this priority for the player, as MTG Arena does:
 * - Full control on: never.
 * - Nothing to do but pass and mana abilities: always.
 * - A non-empty stack: pass when the player put the top object there, and hold when an
 *   opponent did or when an object just resolved.
 * - An empty stack: hold only at the default stops above.
 */
export function shouldAutoPass(
  request: DecisionRequest | null,
  fullControl: FullControlBySeat,
  context: PriorityContext,
): boolean {
  if (request?.kind !== 'priority') {
    return false;
  }
  if (fullControl[request.seat] === true) {
    return false;
  }
  if (!priorityHasActions(request)) {
    return true;
  }
  const top = context.stack[0];
  if (top) {
    return top.state.controller === request.seat && !context.stackJustResolved;
  }
  const stops = request.seat === context.activePlayer ? OWN_TURN_STOPS : OPPONENT_TURN_STOPS;
  return !stops.includes(context.step);
}

/**
 * Full control for each seat. Pressing Control and Shift together, with no other key,
 * toggles it for the seat `controlSeat` names at that moment. A chord such as
 * Control+Shift+I does not toggle it.
 */
export function useFullControl(
  controlSeat: number | null,
): [FullControlBySeat, (seat: number) => void] {
  const [fullControl, setFullControl] = useState<FullControlBySeat>({});
  const seatRef = useRef(controlSeat);
  useEffect(() => {
    seatRef.current = controlSeat;
  }, [controlSeat]);

  const toggle = useCallback((seat: number) => {
    setFullControl((current) => ({ ...current, [seat]: current[seat] !== true }));
  }, []);

  useEffect(() => {
    let armed = false;
    const onKeyDown = (e: KeyboardEvent) => {
      const isChord =
        (e.key === 'Control' && e.shiftKey && !e.altKey && !e.metaKey) ||
        (e.key === 'Shift' && e.ctrlKey && !e.altKey && !e.metaKey);
      armed = isChord;
    };
    const onKeyUp = (e: KeyboardEvent) => {
      const seat = seatRef.current;
      if (armed && seat !== null && (e.key === 'Control' || e.key === 'Shift')) {
        toggle(seat);
      }
      armed = false;
    };
    const disarm = () => {
      armed = false;
    };
    window.addEventListener('keydown', onKeyDown);
    window.addEventListener('keyup', onKeyUp);
    window.addEventListener('blur', disarm);
    return () => {
      window.removeEventListener('keydown', onKeyDown);
      window.removeEventListener('keyup', onKeyUp);
      window.removeEventListener('blur', disarm);
    };
  }, [toggle]);

  return [fullControl, toggle];
}

/**
 * The mana abilities that the request lets the player activate, one per source group.
 * A priority request lists them with its other actions, and a pay request lists them too.
 */
export function manaAbilityActions(
  request: DecisionRequest | null,
): Extract<PriorityAction, { kind: 'activateAbility' }>[] {
  const actions =
    request?.kind === 'priority'
      ? request.actions
      : request?.kind === 'payMana' || request?.kind === 'modifyDieRoll'
        ? request.manaAbilities
        : [];
  const seen = new Set<GroupId>();
  return actionsOfKind(actions, 'activateAbility').filter((a) => {
    if (!a.isManaAbility) return false;
    if (seen.has(a.groupId)) return false;
    seen.add(a.groupId);
    return true;
  });
}
