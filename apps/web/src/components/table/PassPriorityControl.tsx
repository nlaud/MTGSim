import type { ManaCost } from '../../generated/ManaCost';
import type { ManaPool } from '../../generated/ManaPool';

function formatManaCost(cost: ManaCost): string {
  const parts: string[] = [];
  if (cost.generic > 0) parts.push(`{${cost.generic.toString()}}`);
  if (cost.white > 0) parts.push(`{W}`.repeat(cost.white));
  if (cost.blue > 0) parts.push(`{U}`.repeat(cost.blue));
  if (cost.black > 0) parts.push(`{B}`.repeat(cost.black));
  if (cost.red > 0) parts.push(`{R}`.repeat(cost.red));
  if (cost.green > 0) parts.push(`{G}`.repeat(cost.green));
  if (cost.colorless > 0) parts.push(`{C}`.repeat(cost.colorless));
  return parts.join('') || '{0}';
}

interface PassPriorityControlProps {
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
  isDeclareAttackers?: boolean | undefined;
  attackCount?: number | undefined;
  onConfirmAttackers?: (() => void) | undefined;
  isDeclareBlockers?: boolean | undefined;
  blockCount?: number | undefined;
  onConfirmBlockers?: (() => void) | undefined;
  isTargeting?: boolean | undefined;
  targetCount?: number | undefined;
  totalTargets?: number | undefined;
}

export function PassPriorityControl({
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
  isDeclareAttackers = false,
  attackCount = 0,
  onConfirmAttackers,
  isDeclareBlockers = false,
  blockCount = 0,
  onConfirmBlockers,
  isTargeting = false,
  targetCount = 0,
  totalTargets = 1,
}: PassPriorityControlProps) {
  let status: string;
  if (gameOver) {
    status = 'Game over';
  } else if (waitingFor) {
    status = `Waiting for ${waitingFor}`;
  } else if (isPayMana) {
    status = `Pay mana cost ${payCost ? formatManaCost(payCost) : ''}`;
  } else if (isDeclareAttackers) {
    status = 'Declare attackers';
  } else if (isDeclareBlockers) {
    status = 'Declare blockers';
  } else if (isTargeting) {
    status = `Choose target (${(targetCount + 1).toString()}/${totalTargets.toString()})`;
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

      {isPayMana && (
        <div className="pay-panel-group">
          {payCost && <span className="pay-cost-badge">{formatManaCost(payCost)}</span>}
          <button
            type="button"
            className="auto-pay-btn"
            disabled={!canAutoPay}
            onClick={onAutoPay}
            aria-label="Auto pay"
          >
            Auto pay
          </button>
        </div>
      )}

      {isDeclareAttackers && (
        <button
          type="button"
          className="pass-btn combat-btn"
          onClick={onConfirmAttackers}
          aria-label={attackCount > 0 ? `Attack (${attackCount.toString()})` : 'No attackers'}
        >
          {attackCount > 0 ? `Attack (${attackCount.toString()})` : 'No Attackers'}
        </button>
      )}

      {isDeclareBlockers && (
        <button
          type="button"
          className="pass-btn combat-btn"
          onClick={onConfirmBlockers}
          aria-label={blockCount > 0 ? `Confirm Blocks (${blockCount.toString()})` : 'No blockers'}
        >
          {blockCount > 0 ? `Confirm Blocks (${blockCount.toString()})` : 'No Blockers'}
        </button>
      )}

      {!isPayMana && !isDeclareAttackers && !isDeclareBlockers && (
        <button
          type="button"
          className="pass-btn"
          disabled={!canPass}
          onClick={onPass}
          aria-label="Pass priority"
        >
          Pass priority
        </button>
      )}
    </div>
  );
}
