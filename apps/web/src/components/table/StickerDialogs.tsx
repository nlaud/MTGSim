import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { StickerDef } from '../../generated/StickerDef';
import type { StickerOption } from '../../generated/StickerOption';
import { describeSticker } from './stickerText';
import { TableDialog } from './TableDialog';

export interface StickerSheetDialogProps {
  options: StickerOption[];
  onConfirm: (stickerId: number) => void;
  onDecline?: (() => void) | undefined;
}

export function StickerSheetDialog({ options, onConfirm, onDecline }: StickerSheetDialogProps) {
  const [selected, setSelected] = useState<number | null>(null);

  const submit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (selected !== null) onConfirm(selected);
  };

  return (
    <TableDialog
      title="Choose a sticker"
      subtitle={
        onDecline
          ? 'Pick a sticker from your sheet for this spell, or cast it without one.'
          : 'Pick a sticker from your sheet, then click the permanent that gets it.'
      }
      className="sticker-sheet-dialog"
    >
      <form onSubmit={submit}>
        <div className="choice-list" role="radiogroup" aria-label="Sticker sheet">
          {options.map(({ sticker, affordable }) => {
            const isSelected = selected === sticker.id;
            return (
              <button
                key={sticker.id}
                type="button"
                className={isSelected ? 'choice-card selected' : 'choice-card'}
                role="radio"
                aria-checked={isSelected}
                disabled={!affordable}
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
            {onDecline && (
              <button type="button" className="btn2" onClick={onDecline}>
                No sticker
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

export interface StickerPositionDialogProps {
  sticker: StickerDef;
  names: string[];
  onConfirm: (position: number) => void;
}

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
                key={index}
                type="button"
                className={isSelected ? 'choice-card selected' : 'choice-card'}
                role="radio"
                aria-checked={isSelected}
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
