import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { FaceOption } from '../../generated/FaceOption';
import { formatCardText } from './abilitySummary';
import { formatManaCost } from './manaCost';
import { TableDialog } from './TableDialog';

export interface FaceChoiceDialogProps {
  /** The available face or casting options for the card. */
  options: FaceOption[];
  /** The name of the card or spell whose face is being chosen. */
  sourceName?: string | undefined;
  onConfirm: (choiceIndex: number) => void;
  /** Stops casting the spell or leaves the dialog. */
  onCancel?: (() => void) | undefined;
}

/**
 * Asks which face or characteristics of a multi-face, adventure, prototype,
 * or split card to cast or play (rule 709, 712, 715, 718).
 */
export function FaceChoiceDialog({
  options,
  sourceName,
  onConfirm,
  onCancel,
}: FaceChoiceDialogProps) {
  const [selected, setSelected] = useState<number | null>(null);

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (selected !== null) {
      onConfirm(selected);
    }
  };

  // A Saga with read ahead asks for its chapter, named by Roman numerals (rule 715.3b).
  const chapters = options.length > 1 && options.every((opt) => /^[IVX]+$/.test(opt.name));
  // A mutating creature spell goes over or under the creature it merges with (rule 702.140c).
  const mergeSide =
    options.length === 2 && options[0]?.name === 'Over' && options[1]?.name === 'Under';
  // The owner of a merged permanent that left puts its cards in order (rule 731.3a).
  const arrangement = options.length > 1 && options.every((opt) => opt.isArrangement);
  // The player who exiled it orders the timestamps of those cards instead (rule 731.3b).
  const timestamps = arrangement && options.every((opt) => opt.isTimestampOrder);
  // Only one card of a melded or merged permanent that left keeps its stickers (rule 123.5c).
  const keeper = options.length > 0 && options.every((opt) => opt.isStickerKeeper);
  const noun = chapters ? 'chapter' : 'face';
  const plainTitle = mergeSide
    ? sourceName
      ? `Merge: ${sourceName}`
      : 'Merge'
    : arrangement
      ? timestamps
        ? 'Order the exiled cards'
        : 'Arrange the cards'
      : sourceName
        ? `Choose ${noun}: ${sourceName}`
        : `Choose ${noun}`;
  const title = keeper ? 'Keep the stickers' : plainTitle;
  const plainSubtitle = mergeSide
    ? 'Put the spell over or under the creature. The top card gives the permanent its characteristics.'
    : arrangement
      ? timestamps
        ? 'Choose the card that goes next, from oldest to newest. A newer card applies after an older one.'
        : 'Choose the card that goes next, from the top down.'
      : chapters
        ? 'This Saga starts on the chapter you choose.'
        : 'Choose which face or characteristics to cast or play.';
  const subtitle = keeper
    ? 'The permanent became several cards. Choose the one that keeps its stickers.'
    : plainSubtitle;
  const listName = chapters
    ? 'Chapters'
    : mergeSide
      ? 'Sides'
      : arrangement || keeper
        ? 'Cards'
        : 'Faces';
  const label = (name: string) =>
    mergeSide ? (name === 'Over' ? 'Put it over the creature' : 'Put it under the creature') : name;
  return (
    <TableDialog
      title={title}
      subtitle={subtitle}
      className="face-choice-dialog"
      onCancel={onCancel}
    >
      <form onSubmit={submit}>
        <div className="choice-list" role="radiogroup" aria-label={listName}>
          {options.map((opt, index) => {
            const isSelected = selected === index;
            // The cost with the discounts and taxes in effect, and the printed cost beside it
            // when they differ, so the player sees what the choice costs now.
            const cost = opt.costNow ?? opt.manaCost;
            const costStr = cost ? formatManaCost(cost) : opt.isLand ? 'Land' : null;
            const printed = opt.manaCost ? formatManaCost(opt.manaCost) : null;
            const printedStr = printed !== null && printed !== costStr ? printed : null;
            return (
              <button
                key={index}
                type="button"
                className={isSelected ? 'choice-card selected' : 'choice-card'}
                role="radio"
                aria-checked={isSelected}
                data-autofocus={index === 0 ? true : undefined}
                onClick={() => {
                  setSelected(index);
                }}
                onDoubleClick={() => {
                  onConfirm(index);
                }}
              >
                <span className="choice-mark" aria-hidden="true">
                  {isSelected ? '◉' : '○'}
                </span>
                <span className="choice-text">
                  <span className="face-option-name">
                    {formatCardText(label(opt.name), sourceName)}
                  </span>
                  {costStr && (
                    <span className="face-option-cost">
                      {printedStr && (
                        <s className="face-option-printed" aria-label={`printed ${printedStr}`}>
                          {printedStr}
                        </s>
                      )}
                      {costStr}
                    </span>
                  )}
                </span>
              </button>
            );
          })}
        </div>
        <div className="modal-foot">
          <span className="modal-hint modal-note" role="status">
            {selected === null ? 'Select an option to confirm.' : ''}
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
              disabled={selected === null}
            >
              Confirm
              <kbd>Space</kbd>
            </button>
          </span>
        </div>
      </form>
    </TableDialog>
  );
}
