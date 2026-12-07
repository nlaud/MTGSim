import { useState } from 'react';
import type { CoinSide } from '../../generated/CoinSide';
import type { DieModifierOption } from '../../generated/DieModifierOption';
import type { AskerText } from './askerText';
import { TableDialog } from './TableDialog';

interface CoinCallDialogProps {
  sourceName?: string | undefined;
  ability?: AskerText | undefined;
  onCall: (side: CoinSide) => void;
}

/** Asks for the call of a coin flip: two coins to click (rule 705.2). */
export function CoinCallDialog({ sourceName, ability, onCall }: CoinCallDialogProps) {
  return (
    <TableDialog
      title={sourceName ? `Call the flip: ${sourceName}` : 'Call the flip'}
      subtitle="Click the side you call. The coin is flipped when you choose."
      ability={ability}
      className="coin-call-dialog"
    >
      <div className="coin-call-row">
        {(['heads', 'tails'] as const).map((side) => (
          <button
            key={side}
            type="button"
            className={`coin-face coin-${side}`}
            aria-label={`Call ${side}`}
            data-sound="confirm"
            onClick={() => {
              onCall(side);
            }}
          >
            <span className="coin-letter">{side === 'heads' ? 'H' : 'T'}</span>
            <span className="coin-caption">{side === 'heads' ? 'Heads' : 'Tails'}</span>
          </button>
        ))}
      </div>
    </TableDialog>
  );
}

interface DieTileProps {
  sides: number;
  value: number;
  selected?: boolean;
  label: string;
  onClick?: (() => void) | undefined;
}

/** One die, shown as a tile with its number. */
export function DieTile({ sides, value, selected, label, onClick }: DieTileProps) {
  const className = selected ? 'die-tile selected' : 'die-tile';
  const inner = (
    <>
      <span className="die-value">{value}</span>
      <span className="die-sides">d{sides}</span>
    </>
  );
  return onClick ? (
    <button type="button" className={className} aria-label={label} onClick={onClick}>
      {inner}
    </button>
  ) : (
    <span className={className} role="img" aria-label={label}>
      {inner}
    </span>
  );
}

function dieLabel(prefix: string, i: number, sides: number, value: number): string {
  return `${prefix} ${(i + 1).toString()}: d${sides.toString()} showing ${value.toString()}`;
}

interface ModifyDieRollDialogProps {
  rolls: [number, number][];
  options: DieModifierOption[];
  /** Whether permanents can be tapped for mana: the table stays clickable behind the dialog. */
  canTapMana?: boolean;
  sourceName?: string | undefined;
  ability?: AskerText | undefined;
  onChoose: (optionIndex: number | null, dieIndex: number) => void;
}

/** Offers die roll modifiers: click a die, then the effect to use on it (rule 706.2). */
export function ModifyDieRollDialog({
  rolls,
  options,
  canTapMana = false,
  sourceName,
  ability,
  onChoose,
}: ModifyDieRollDialogProps) {
  const [die, setDie] = useState(0);
  return (
    <TableDialog
      title={sourceName ? `Modify the roll: ${sourceName}` : 'Modify the roll'}
      subtitle={
        canTapMana
          ? 'Click a die, then the effect to use on it, or keep the roll as it is. Click a land to tap it for mana.'
          : 'Click a die, then the effect to use on it, or keep the roll as it is.'
      }
      ability={ability}
      className="die-roll-dialog"
      passThrough={canTapMana}
    >
      <div className="die-row">
        {rolls.map(([sides, value], i) => (
          <DieTile
            key={i}
            sides={sides}
            value={value}
            selected={die === i}
            label={dieLabel('Die', i, sides, value)}
            onClick={() => {
              setDie(i);
            }}
          />
        ))}
      </div>
      <div className="die-options">
        {options.map((option, i) => (
          <button
            key={i}
            type="button"
            className="choice-card"
            disabled={!option.canPay}
            onClick={() => {
              onChoose(i, die);
            }}
          >
            <span className="choice-text">
              {option.isReroll ? 'Reroll: ' : ''}
              {option.description}
              {option.sourceName ? ` (${option.sourceName})` : ''}
            </span>
          </button>
        ))}
      </div>
      <div className="modal-foot">
        <span className="table-dialog-buttons">
          <button
            type="button"
            className="btn2 pri"
            data-space-primary=""
            data-sound="confirm"
            onClick={() => {
              onChoose(null, die);
            }}
          >
            Keep the roll
            <kbd>Space</kbd>
          </button>
        </span>
      </div>
    </TableDialog>
  );
}

interface IgnoreDieRollDialogProps {
  rolls: [number, number][];
  tiedIndices: number[];
  sourceName?: string | undefined;
  ability?: AskerText | undefined;
  onChoose: (dieIndex: number) => void;
}

/** Asks which of the tied lowest dice to ignore: click that die (rule 706.6). */
export function IgnoreDieRollDialog({
  rolls,
  tiedIndices,
  sourceName,
  ability,
  onChoose,
}: IgnoreDieRollDialogProps) {
  return (
    <TableDialog
      title={sourceName ? `Ignore a roll: ${sourceName}` : 'Ignore a roll'}
      subtitle="Click one of the tied lowest dice to ignore it."
      ability={ability}
      className="die-roll-dialog"
    >
      <div className="die-row">
        {rolls.map(([sides, value], i) => (
          <DieTile
            key={i}
            sides={sides}
            value={value}
            label={dieLabel('Die', i, sides, value)}
            onClick={
              tiedIndices.includes(i)
                ? () => {
                    onChoose(i);
                  }
                : undefined
            }
          />
        ))}
      </div>
    </TableDialog>
  );
}

interface StoredDieRollsDialogProps {
  rolls: [number, number][];
  sourceName?: string | undefined;
  ability?: AskerText | undefined;
  onConfirm: (indices: number[]) => void;
}

/** Asks which of the die results stored on a permanent to reroll (rule 706.8b). */
export function StoredDieRollsDialog({
  rolls,
  sourceName,
  ability,
  onConfirm,
}: StoredDieRollsDialogProps) {
  const [picked, setPicked] = useState<Set<number>>(new Set());
  const toggle = (i: number) => {
    setPicked((prev) => {
      const next = new Set(prev);
      if (next.has(i)) next.delete(i);
      else next.add(i);
      return next;
    });
  };
  return (
    <TableDialog
      title={sourceName ? `Reroll stored dice: ${sourceName}` : 'Reroll stored dice'}
      subtitle="Click the dice to reroll, then confirm."
      ability={ability}
      className="die-roll-dialog"
    >
      <div className="die-row">
        {rolls.map(([sides, value], i) => (
          <DieTile
            key={i}
            sides={sides}
            value={value}
            selected={picked.has(i)}
            label={dieLabel('Stored die', i, sides, value)}
            onClick={() => {
              toggle(i);
            }}
          />
        ))}
      </div>
      <div className="modal-foot">
        <span className="table-dialog-buttons">
          <button
            type="button"
            className="btn2 pri"
            data-space-primary=""
            data-sound="confirm"
            onClick={() => {
              onConfirm([...picked].sort((a, b) => a - b));
            }}
          >
            Reroll {picked.size} {picked.size === 1 ? 'die' : 'dice'}
            <kbd>Space</kbd>
          </button>
        </span>
      </div>
    </TableDialog>
  );
}
