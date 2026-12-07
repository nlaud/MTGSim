import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import { formatCardText } from './abilitySummary';
import { modeRule } from './modeRule';
import { pawprintsLeft, pawprintsUsed } from './modeChoice';
import { TableDialog } from './TableDialog';

interface ModeChoiceDialogProps {
  /** What each mode does, in the order the card lists them. */
  modes: string[];
  minModes: number;
  maxModes: number;
  /** The modes with a legal target; the others cannot be chosen (rules 700.2a, 601.2c). */
  legalModes?: number[] | undefined;
  /** The name of the spell or ability that has the modes. */
  sourceName?: string | undefined;
  /** The same mode may be chosen more than once (rule 700.2d). */
  allowRepeat?: boolean | undefined;
  /** The most pawprint symbols the chosen modes add up to (rule 700.2i). */
  pawprintBudget?: number | null | undefined;
  /** The pawprint symbols of each mode, empty when no mode has any. */
  modePawprints?: number[] | undefined;
  /** The mana each mode adds to the cost of the spell, empty when none does (rule 700.2h). */
  modeCosts?: string[] | undefined;
  /** Says that the player chooses for another player's ability (rule 700.2e). */
  chooserNote?: string | undefined;
  onConfirm: (modes: number[]) => void;
  /** Stops casting the spell. */
  onCancel?: (() => void) | undefined;
}

/**
 * Asks which modes of a modal spell or ability to use (rule 700.2). The game waits for the
 * answer, so the dialog can only be left by cancelling the cast.
 */
export function ModeChoiceDialog({
  modes,
  minModes,
  maxModes,
  legalModes,
  sourceName,
  allowRepeat = false,
  pawprintBudget = null,
  modePawprints = [],
  modeCosts = [],
  chooserNote,
  onConfirm,
  onCancel,
}: ModeChoiceDialogProps) {
  const [picked, setPicked] = useState<number[]>([]);
  const single = maxModes === 1 && !allowRepeat;
  const ready = picked.length >= minModes && picked.length <= maxModes;
  const atMax = picked.length >= maxModes;
  const left = pawprintsLeft(pawprintBudget, modePawprints, picked);

  const toggle = (index: number) => {
    setPicked((prev) => {
      if (allowRepeat) return prev.length >= maxModes ? prev : [...prev, index];
      if (prev.includes(index)) return prev.filter((i) => i !== index);
      if (single) return [index];
      return prev.length >= maxModes ? prev : [...prev, index];
    });
  };
  const removeOne = (index: number) => {
    setPicked((prev) => {
      const at = prev.lastIndexOf(index);
      return at < 0 ? prev : prev.filter((_, i) => i !== at);
    });
  };

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    // The modes of a card are used in the order it lists them (rule 700.2d).
    if (ready) onConfirm([...picked].sort((a, b) => a - b));
  };

  const rule =
    pawprintBudget === null
      ? modeRule(minModes, maxModes, modes.length)
      : `Choose up to ${pawprintBudget.toString()} pawprints worth of modes`;
  return (
    <TableDialog
      title={sourceName ? `Modes: ${sourceName}` : 'Choose modes'}
      subtitle={rule}
      className="mode-choice-dialog"
      onCancel={onCancel}
    >
      <form onSubmit={submit}>
        {chooserNote && <p className="modal-hint">{chooserNote}</p>}
        <div className="choice-list" role={single ? 'radiogroup' : 'group'} aria-label="Modes">
          {modes.map((description, index) => {
            const times = picked.filter((i) => i === index).length;
            const on = times > 0;
            const illegal = legalModes !== undefined && !legalModes.includes(index);
            const prints = modePawprints[index] ?? 0;
            const tooBig = left !== null && prints > left;
            const addLocked = illegal || atMax || tooBig;
            const locked = allowRepeat
              ? addLocked
              : illegal || (!on && !single && atMax) || (!on && tooBig);
            const cost = modeCosts[index];
            return (
              <div key={index} className="choice-row">
                <button
                  type="button"
                  className={on ? 'choice-card selected' : 'choice-card'}
                  role={single ? 'radio' : 'checkbox'}
                  aria-checked={on}
                  disabled={locked && !(on && !allowRepeat)}
                  data-autofocus={index === 0 ? true : undefined}
                  onClick={() => {
                    toggle(index);
                  }}
                  onDoubleClick={() => {
                    if (single && minModes <= 1) onConfirm([index]);
                  }}
                >
                  <span className="choice-mark" aria-hidden="true">
                    {single ? (on ? '◉' : '○') : on ? '☑' : '☐'}
                  </span>
                  {prints > 0 && (
                    <span className="choice-pawprints" title={`${prints.toString()} pawprints`}>
                      {'P'.repeat(prints)}
                    </span>
                  )}
                  {cost && (
                    <span className="choice-cost" title="Adds to the cost of the spell">
                      + {cost}
                    </span>
                  )}
                  <span className="choice-text">{formatCardText(description, sourceName)}</span>
                  {allowRepeat && on && (
                    <span className="choice-times" aria-label={`Chosen ${times.toString()} times`}>
                      ×{times}
                    </span>
                  )}
                </button>
                {allowRepeat && on && (
                  <button
                    type="button"
                    className="btn2"
                    aria-label={`Remove one: ${description}`}
                    onClick={() => {
                      removeOne(index);
                    }}
                  >
                    −
                  </button>
                )}
              </div>
            );
          })}
        </div>
        <div className="modal-foot">
          <span className="modal-hint modal-note" role="status">
            {pawprintBudget !== null
              ? `${pawprintsUsed(modePawprints, picked).toString()} of ${pawprintBudget.toString()} pawprints used`
              : ready
                ? ''
                : `${rule}.`}
          </span>
          <span className="table-dialog-buttons">
            {onCancel && (
              <button type="button" className="btn2" onClick={onCancel}>
                Cancel
              </button>
            )}
            <button
              type="submit"
              className="btn2 pri"
              data-space-primary=""
              data-sound="confirm"
              disabled={!ready}
            >
              Confirm
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}
