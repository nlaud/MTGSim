import type { Group } from '../../generated/Group';
import type { ObjectState } from '../../generated/ObjectState';

/** A battlefield permanent for tests: an invented card, with the state overridden as needed. */
export function permanent(
  id: number,
  cardId: string,
  state: Partial<ObjectState> = {},
  qty = '1',
): Group {
  return {
    id,
    qty,
    pinned: false,
    state: {
      kind: { kind: 'card', value: cardId },
      isCopy: false,
      owner: 0,
      controller: 0,
      tapped: false,
      faceDown: false,
      summoningSick: false,
      counters: {},
      markedDamage: 0,
      deathtouchDamage: false,
      appliedEffects: [],
      timestamp: 0n,
      targets: [],
      attacking: null,
      blocking: null,
      attachedTo: null,
      protector: null,
      activationsThisTurn: {},
      loyaltyActivatedThisTurn: false,
      triggersThisTurn: {},
      chosenModes: [],
      xValue: null,
      castWithFlashback: false,
      kickerPaid: false,
      ...state,
    },
  };
}
