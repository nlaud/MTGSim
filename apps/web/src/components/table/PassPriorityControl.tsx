import { useEffect, useState } from 'react';
import type { ManaCost } from '../../generated/ManaCost';
import { DivisionStepper } from './DivisionStepper';
import type { DivisionControl } from './DivisionStepper';
import type { ManaPool } from '../../generated/ManaPool';
import { formatQty } from '../cardStackUtils';
import { formatManaCost } from './manaCost';
import { SPACE_PRIMARY, useSpaceConfirms } from './useSpaceConfirms';
import { AbilityTextBlock } from './AbilityTextBlock';
import type { AskerText } from './askerText';

/** A shortcut that another player proposed: this player accepts it or shortens it (rule 733.2b). */
export interface ShortcutPrompt {
  proposerName: string;
  /** How many times the recorded choices repeat as proposed so far. */
  times: string;
  /** True when an earlier player already shortened the proposal. */
  shortened: boolean;
  onAccept: () => void;
  onShorten: (times: string) => void;
}

function ShortcutAnswer({ shortcut }: { shortcut: ShortcutPrompt }) {
  const [text, setText] = useState('');
  const digits = text.replace(/^0+(?=\d)/, '');
  let valid = false;
  try {
    valid = digits !== '' && BigInt(digits) < BigInt(shortcut.times);
  } catch {
    valid = false;
  }
  return (
    <div className="pass-choice shortcut-answer" role="group" aria-label="Proposed shortcut">
      <button
        {...{ [SPACE_PRIMARY]: '' }}
        type="button"
        className="pass-btn"
        data-sound="confirm"
        onClick={shortcut.onAccept}
        aria-label="Accept the shortcut"
      >
        Accept
        <kbd>Space</kbd>
      </button>
      <div className="shortcut-shorten-row">
        <input
          type="text"
          inputMode="numeric"
          className="loop-times-input shortcut-times-input"
          value={text}
          placeholder="Repeats"
          aria-label="Shorten to this many repeats"
          onChange={(e) => {
            setText(e.target.value.replace(/[^0-9]/g, ''));
          }}
        />
        <button
          type="button"
          className="btn2 pass-alt"
          disabled={!valid}
          onClick={() => {
            shortcut.onShorten(digits);
          }}
          aria-label="Shorten the shortcut"
        >
          Shorten
        </button>
      </div>
    </div>
  );
}

interface PassPriorityControlProps {
  /** A proposed shortcut this player answers; it takes the place of Pass priority. */
  shortcut?: ShortcutPrompt | undefined;
  priorityPlayerName: string | null;
  canPass: boolean;
  onPass: () => void;
  /** True once the game has ended. */
  gameOver?: boolean;
  /** What the table waits for when nobody holds priority, such as a discard. */
  choiceText?: string | null;
  /** The name of another seat that must decide before play goes on. */
  waitingFor?: string | null;
  /** Switches the point of view to the seat in `waitingFor`. */
  onViewWaitingSeat?: (() => void) | undefined;
  /** True when auto pass is off, so every priority stops for the player. */
  fullControl?: boolean;
  /** The player the full control toggle belongs to. */
  controlSeatName?: string | null;
  /** Turns full control on or off. Control+Shift does the same. */
  onToggleFullControl?: (() => void) | undefined;
  isPayMana?: boolean | undefined;
  payCost?: ManaCost | undefined;
  payPool?: ManaPool | undefined;
  canAutoPay?: boolean | undefined;
  onAutoPay?: (() => void) | undefined;
  /** Stops casting the spell, while it waits for targets or payment. */
  onCancelCast?: (() => void) | undefined;
  /** A choice of cards in hand: the main button confirms it instead of passing priority. */
  confirmPick?: { ready: boolean; confirm: () => void } | undefined;
  /** The opening hand choice: Keep and Mulligan take the place of Pass priority. */
  mulligan?: { onKeep: () => void; onMulligan: () => void } | undefined;
  /** Opening-hand actions after mulligans: Done finishes them (rule 103.6). */
  openingHand?: { count: number; onDone: () => void } | undefined;
  isDeclareAttackers?: boolean | undefined;
  /** The generic mana the declared attackers cost in all, paid as they are declared. */
  attackCost?: number | undefined;
  /** How many creatures are declared to attack, as an exact count. */
  attackCount?: string | undefined;
  onConfirmAttackers?: (() => void) | undefined;
  isDeclareBlockers?: boolean | undefined;
  /** How many creatures are declared to block, as an exact count. */
  blockCount?: string | undefined;
  /** Total generic mana to pay for the blockers declared so far. */
  blockCost?: number | undefined;
  onConfirmBlockers?: (() => void) | undefined;
  isTargeting?: boolean | undefined;
  /** Ends the choice of targets early, for "up to" targets (rule 115.6). */
  onDoneTargets?: (() => void) | undefined;
  targetCount?: number | undefined;
  totalTargets?: number | undefined;
  /** What the target to choose can be, such as "a creature controlled by Seat 2". */
  targetText?: string | undefined;
  /** The spell or ability that asks for the targets, and its rules text. */
  targetAbility?: AskerText | undefined;
  /**
   * A question answered by clicking permanents on the board: what it asks, the rules text of
   * what asks it, and its buttons.
   */
  boardPick?:
    | {
        status: string;
        ability?: AskerText | undefined;
        confirm?: { label: string; ready: boolean; onConfirm: () => void };
        decline?: { label: string; onDecline: () => void };
        /** The parts of a division whose target has no tile on the table, shown here. */
        extraParts?: DivisionControl[] | undefined;
      }
    | undefined;
}

export function PassPriorityControl({
  shortcut,
  priorityPlayerName,
  canPass,
  onPass,
  gameOver = false,
  choiceText = null,
  waitingFor = null,
  onViewWaitingSeat,
  fullControl = false,
  controlSeatName = null,
  onToggleFullControl,
  isPayMana = false,
  payCost,
  canAutoPay = false,
  onAutoPay,
  onCancelCast,
  confirmPick,
  mulligan,
  openingHand,
  isDeclareAttackers = false,
  attackCost = 0,
  attackCount = '0',
  onConfirmAttackers,
  isDeclareBlockers = false,
  blockCount = '0',
  blockCost = 0,
  onConfirmBlockers,
  isTargeting = false,
  onDoneTargets,
  targetCount = 0,
  totalTargets = 1,
  targetText,
  targetAbility,
  boardPick,
}: PassPriorityControlProps) {
  useSpaceConfirms();
  const cancelCast = (isPayMana || isTargeting || boardPick) && onCancelCast ? onCancelCast : null;
  useEscapeCancels(cancelCast);

  let status: string;
  if (gameOver) {
    status = 'Game over';
  } else if (shortcut) {
    status = `${shortcut.proposerName} repeats the loop ${formatQty(shortcut.times)} times${
      shortcut.shortened ? ' (shortened)' : ''
    }`;
  } else if (waitingFor) {
    status = `Waiting for ${waitingFor}`;
  } else if (isPayMana) {
    status = canAutoPay ? 'Pay mana cost' : 'Click mana sources to pay';
  } else if (isDeclareAttackers) {
    status =
      attackCost > 0 ? `Declare attackers (pay ${attackCost.toString()})` : 'Declare attackers';
  } else if (isDeclareBlockers) {
    status = blockCost > 0 ? `Declare blockers (pay ${blockCost.toString()})` : 'Declare blockers';
  } else if (boardPick) {
    status = boardPick.status;
  } else if (isTargeting) {
    status =
      targetText ?? `Choose target (${(targetCount + 1).toString()}/${totalTargets.toString()})`;
  } else if (priorityPlayerName) {
    status = `${priorityPlayerName} has priority`;
  } else {
    status = choiceText ?? '';
  }

  return (
    <div className="pass">
      {onToggleFullControl && (
        <button
          type="button"
          className={fullControl ? 'pass-mode on' : 'pass-mode'}
          aria-pressed={fullControl}
          title={`Full control gives ${controlSeatName ?? 'this player'} every priority, even with nothing to do. Each player has their own. Toggle it with Control+Shift.`}
          onClick={onToggleFullControl}
        >
          <span className="pass-mode-dot" aria-hidden="true" />
          {controlSeatName ? `${controlSeatName}: ` : ''}
          {fullControl ? 'Full control' : 'Auto pass'}
          <kbd>Ctrl+Shift</kbd>
        </button>
      )}
      <span className="pass-status">
        {status}
        {waitingFor && onViewWaitingSeat && (
          <button type="button" className="pass-switch" onClick={onViewWaitingSeat}>
            View as {waitingFor}
          </button>
        )}
      </span>
      {isTargeting && targetAbility && <AbilityTextBlock asker={targetAbility} />}
      {boardPick?.ability && <AbilityTextBlock asker={boardPick.ability} />}
      {boardPick?.extraParts?.map((part, index) => (
        <span key={index} className="division-extra">
          {part.name}
          <DivisionStepper control={part} />
        </span>
      ))}

      {isPayMana && (
        <div className="pay-panel-group">
          {payCost && (
            <span className="pay-cost-badge" aria-label="Cost left to pay">
              {formatManaCost(payCost)}
            </span>
          )}
          <button
            {...{ [SPACE_PRIMARY]: '' }}
            type="button"
            className="auto-pay-btn"
            data-sound="confirm"
            disabled={!canAutoPay}
            onClick={onAutoPay}
            aria-label="Auto pay"
          >
            Auto pay
            <kbd>Space</kbd>
          </button>
        </div>
      )}

      {cancelCast && (
        <button
          type="button"
          className="btn2 cancel-cast-btn"
          onClick={cancelCast}
          aria-label="Cancel"
        >
          Cancel
          <kbd>Esc</kbd>
        </button>
      )}

      {isTargeting && onDoneTargets && (
        <button
          {...{ [SPACE_PRIMARY]: '' }}
          type="button"
          className="pass-btn"
          data-sound="confirm"
          onClick={onDoneTargets}
        >
          {targetCount === 0 ? 'No target' : 'Done'}
          <kbd>Space</kbd>
        </button>
      )}

      {isDeclareAttackers && (
        <button
          {...{ [SPACE_PRIMARY]: '' }}
          type="button"
          className="pass-btn combat-btn"
          data-sound="confirm"
          onClick={onConfirmAttackers}
          aria-label={
            attackCount !== '0'
              ? `Attack (${formatQty(attackCount)})${attackCost > 0 ? ` and pay ${attackCost.toString()}` : ''}`
              : 'No attackers'
          }
        >
          {attackCount !== '0'
            ? `Attack (${formatQty(attackCount)})${attackCost > 0 ? ` - pay ${attackCost.toString()}` : ''}`
            : 'No attackers'}
          <kbd>Space</kbd>
        </button>
      )}

      {isDeclareBlockers && (
        <button
          {...{ [SPACE_PRIMARY]: '' }}
          type="button"
          className="pass-btn combat-btn"
          data-sound="confirm"
          onClick={onConfirmBlockers}
          aria-label={
            blockCount !== '0'
              ? `Block (${formatQty(blockCount)})${blockCost > 0 ? ` and pay ${blockCost.toString()}` : ''}`
              : 'No blockers'
          }
        >
          {blockCount !== '0'
            ? `Block (${formatQty(blockCount)})${blockCost > 0 ? ` - pay ${blockCost.toString()}` : ''}`
            : 'No blockers'}
          <kbd>Space</kbd>
        </button>
      )}

      {mulligan && (
        <div className="pass-choice">
          <button
            {...{ [SPACE_PRIMARY]: '' }}
            type="button"
            className="pass-btn"
            data-sound="confirm"
            onClick={mulligan.onKeep}
            aria-label="Keep"
          >
            Keep
            <kbd>Space</kbd>
          </button>
          <button type="button" className="btn2 pass-alt" onClick={mulligan.onMulligan}>
            Mulligan
          </button>
        </div>
      )}

      {openingHand && (
        <button
          {...{ [SPACE_PRIMARY]: '' }}
          type="button"
          className="pass-btn"
          data-sound="confirm"
          onClick={openingHand.onDone}
          aria-label="Done opening-hand actions"
        >
          Done
          <kbd>Space</kbd>
        </button>
      )}

      {confirmPick && (
        <button
          {...{ [SPACE_PRIMARY]: '' }}
          type="button"
          className="pass-btn"
          data-sound="confirm"
          disabled={!confirmPick.ready}
          onClick={confirmPick.confirm}
          aria-label="Confirm"
        >
          Confirm
          <kbd>Space</kbd>
        </button>
      )}

      {boardPick?.decline && (
        <button type="button" className="btn2" onClick={boardPick.decline.onDecline}>
          {boardPick.decline.label}
        </button>
      )}

      {boardPick?.confirm && (
        <button
          {...{ [SPACE_PRIMARY]: '' }}
          type="button"
          className="pass-btn"
          data-sound="confirm"
          disabled={!boardPick.confirm.ready}
          onClick={boardPick.confirm.onConfirm}
          aria-label={boardPick.confirm.label}
        >
          {boardPick.confirm.label}
          <kbd>Space</kbd>
        </button>
      )}

      {shortcut && <ShortcutAnswer key={shortcut.times} shortcut={shortcut} />}

      {!shortcut &&
        !mulligan &&
        !openingHand &&
        !confirmPick &&
        !boardPick &&
        !isPayMana &&
        !isDeclareAttackers &&
        !isDeclareBlockers && (
          <button
            {...{ [SPACE_PRIMARY]: '' }}
            type="button"
            className="pass-btn"
            data-sound="confirm"
            disabled={!canPass}
            onClick={onPass}
            aria-label="Pass priority"
          >
            Pass priority
            <kbd>Space</kbd>
          </button>
        )}
    </div>
  );
}

/**
 * Escape cancels the spell or ability that is being cast, like the Cancel button, while no
 * window is open over the table: a window closes on Escape itself.
 */
function useEscapeCancels(cancel: (() => void) | null): void {
  useEffect(() => {
    if (!cancel) return undefined;
    const onKey = (e: KeyboardEvent) => {
      if (e.key !== 'Escape' || e.defaultPrevented || e.repeat) return;
      if (document.querySelector('[role="dialog"]')) return;
      e.preventDefault();
      cancel();
    };
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('keydown', onKey);
    };
  }, [cancel]);
}
