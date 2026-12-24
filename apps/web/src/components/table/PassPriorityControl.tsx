import { useEffect, useState } from 'react';
import type { ManaCost } from '../../generated/ManaCost';
import { DivisionStepper } from './DivisionStepper';
import type { DivisionControl } from './DivisionStepper';
import type { ManaColor } from '../../generated/ManaColor';
import type { ManaPool } from '../../generated/ManaPool';
import { formatQty } from '../cardStackUtils';
import { formatManaCost, phyrexianSymbol } from './manaCost';
import { SPACE_PRIMARY, useSpaceConfirms } from './useSpaceConfirms';
import { AbilityTextBlock } from './AbilityTextBlock';
import type { AskerText } from './askerText';

export interface PerspectiveSwitch {
  label: string;
  title: string;
  isControlledView: boolean;
  onSwitch: () => void;
}

export interface ShortcutPrompt {
  proposerName: string;
  times: string;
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
  shortcut?: ShortcutPrompt | undefined;
  priorityPlayerName: string | null;
  canPass: boolean;
  onPass: () => void;
  gameOver?: boolean;
  choiceText?: string | null;
  waitingFor?: string | null;
  onViewWaitingSeat?: (() => void) | undefined;
  fullControl?: boolean;
  controlSeatName?: string | null;
  onToggleFullControl?: (() => void) | undefined;
  perspectiveSwitch?: PerspectiveSwitch | undefined;
  isPayMana?: boolean | undefined;
  canConvoke?: boolean | undefined;
  payCost?: ManaCost | undefined;
  payPool?: ManaPool | undefined;
  canAutoPay?: boolean | undefined;
  onAutoPay?: (() => void) | undefined;
  payableWithLife?: readonly ManaColor[] | undefined;
  onPayWithLife?: ((color: ManaColor) => void) | undefined;
  onCancelCast?: (() => void) | undefined;
  confirmPick?: { ready: boolean; label: string; confirm: () => void } | undefined;
  mulligan?: { onKeep: () => void; onMulligan: () => void } | undefined;
  openingHand?: { count: number; onDone: () => void } | undefined;
  isDeclareAttackers?: boolean | undefined;
  attackCost?: number | undefined;
  attackCount?: string | undefined;
  onConfirmAttackers?: (() => void) | undefined;
  onDoneBanding?: (() => void) | undefined;
  isDeclareBlockers?: boolean | undefined;
  blockCount?: string | undefined;
  blockCost?: number | undefined;
  onConfirmBlockers?: (() => void) | undefined;
  isTargeting?: boolean | undefined;
  onDoneTargets?: (() => void) | undefined;
  targetCount?: number | undefined;
  totalTargets?: number | undefined;
  targetText?: string | undefined;
  targetAbility?: AskerText | undefined;
  boardPick?:
    | {
        status: string;
        ability?: AskerText | undefined;
        confirm?: { label: string; ready: boolean; onConfirm: () => void };
        decline?: { label: string; onDecline: () => void };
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
  perspectiveSwitch,
  isPayMana = false,
  canConvoke = false,
  payCost,
  canAutoPay = false,
  onAutoPay,
  payableWithLife = [],
  onPayWithLife,
  onCancelCast,
  confirmPick,
  mulligan,
  openingHand,
  isDeclareAttackers = false,
  attackCost = 0,
  attackCount = '0',
  onConfirmAttackers,
  onDoneBanding,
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
  const isPicking = isPayMana || isTargeting || Boolean(boardPick) || Boolean(confirmPick);
  const cancelCast = isPicking && onCancelCast ? onCancelCast : null;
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
    status = canConvoke
      ? 'Click mana sources, or permanents to tap'
      : canAutoPay
        ? 'Pay mana cost'
        : 'Click mana sources to pay';
  } else if (onDoneBanding) {
    status = 'Click creatures to add to the band';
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
      {perspectiveSwitch && (
        <button
          type="button"
          className={
            perspectiveSwitch.isControlledView ? 'pass-perspective active' : 'pass-perspective'
          }
          aria-pressed={perspectiveSwitch.isControlledView}
          title={perspectiveSwitch.title}
          onClick={perspectiveSwitch.onSwitch}
        >
          <span className="pass-perspective-dot" aria-hidden="true" />
          {perspectiveSwitch.label}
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
          {payableWithLife.map((color) => (
            <button
              key={color}
              type="button"
              className="btn2 pay-life-btn"
              onClick={() => onPayWithLife?.(color)}
            >
              Pay 2 life for {phyrexianSymbol(color)}
            </button>
          ))}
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

      {onDoneBanding && (
        <button
          {...{ [SPACE_PRIMARY]: '' }}
          type="button"
          className="pass-btn combat-btn"
          data-sound="confirm"
          onClick={onDoneBanding}
        >
          Done
          <kbd>Space</kbd>
        </button>
      )}

      {isDeclareAttackers && !onDoneBanding && (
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
          aria-label={confirmPick.label}
        >
          {confirmPick.label}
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
