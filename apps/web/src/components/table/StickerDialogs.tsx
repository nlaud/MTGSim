import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { StickerDef } from '../../generated/StickerDef';
import type { StickerOption } from '../../generated/StickerOption';
import { describeSticker } from './stickerText';
import { TableDialog } from './TableDialog';

export interface StickerSheetDialogProps {
  /** The stickers of the player's sheet that fit and are not on an object yet. */
  options: StickerOption[];
  /** The number of ticket counters the player has. */
  onConfirm: (stickerId: number) => void;
}

/**
 * The player's sticker sheet. The player picks a sticker here, then clicks the permanent
 * that gets it on the table (rule 123.3).
 */
export function StickerSheetDialog({ options, onConfirm }: StickerSheetDialogProps) {
  const [selected, setSelected] = useState<number | null>(null);

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (selected !== null) onConfirm(selected);
  };

  return (
    <TableDialog
      title="Choose a sticker"
      subtitle="Pick a sticker from your sheet, then click the permanent that gets it."
      className="sticker-sheet-dialog"
    >
      <form onSubmit={submit}>
        <div className="choice-list" role="radiogroup" aria-label="Sticker sheet">
          {options.map(({ sticker, affordable }, index) => {
            const isSelected = selected === sticker.id;
            return (
              <button
                key={sticker.id}
                type="button"
                className={isSelected ? 'choice-card selected' : 'choice-card'}
                role="radio"
                aria-checked={isSelected}
                disabled={!affordable}
                data-autofocus={index === 0 ? true : undefined}
                onClick={() => {
                  setSelected(sticker.id);
                }}
                onDoubleClick={() => {
                  onConfirm(sticker.id);
                }}
              >
                <span className="choice-mark" aria-hidden="true">
                  {isSelected ? '◉' : '○'}
                </span>
                <span className="choice-text">
                  <span className="face-option-name">{describeSticker(sticker)}</span>
                  {sticker.ticketCost > 0 && (
                    <span className="face-option-cost">
                      {`${sticker.ticketCost.toString()} ticket${sticker.ticketCost === 1 ? '' : 's'}`}
                      {affordable ? '' : ' (not enough tickets)'}
                    </span>
                  )}
                </span>
              </button>
            );
          })}
        </div>
        <div className="modal-foot">
          <span className="modal-hint modal-note" role="status">
            {selected === null ? 'Select a sticker to confirm.' : ''}
          </span>
          <span className="table-dialog-buttons">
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

export interface StickerPositionDialogProps {
  /** The sticker that goes on the permanent. */
  sticker: StickerDef;
  /** The name the permanent gets for each position of the word. */
  names: string[];
  onConfirm: (position: number) => void;
}

/** Asks where the word of a name sticker goes in the name (rule 123.6a). */
export function StickerPositionDialog({ sticker, names, onConfirm }: StickerPositionDialogProps) {
  const [selected, setSelected] = useState<number | null>(null);

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (selected !== null) onConfirm(selected);
  };

  return (
    <TableDialog
      title="Place the sticker word"
      subtitle={`${describeSticker(sticker)}. Choose the new name.`}
      className="sticker-position-dialog"
    >
      <form onSubmit={submit}>
        <div className="choice-list" role="radiogroup" aria-label="Names">
          {names.map((name, index) => {
            const isSelected = selected === index;
            return (
              <button
                key={name}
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
                  <span className="face-option-name">{name}</span>
                </span>
              </button>
            );
          })}
        </div>
        <div className="modal-foot">
          <span className="modal-hint modal-note" role="status">
            {selected === null ? 'Select a name to confirm.' : ''}
          </span>
          <span className="table-dialog-buttons">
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
