import { useState } from 'react';
import type { SyntheticEvent } from 'react';
import type { Cost } from '../../generated/Cost';
import type { FaceOption } from '../../generated/FaceOption';
import type { KeywordCast } from '../../generated/KeywordCast';
import type { KeywordId } from '../../generated/KeywordId';
import { formatCardText } from './abilitySummary';
import { costAction, isMoreThanMana } from './describeCost';
import { isChapterChoice } from './faceChoice';
import { KEYWORD_NAMES } from './keywordNames';
import { formatManaCost } from './manaCost';
import { TableDialog } from './TableDialog';

const WHAT_IT_DOES: Partial<Record<KeywordId, string>> = {
  awaken: 'A land you control becomes a creature as well.',
  bestow: 'It becomes an Aura on a creature. When that creature is gone, it is a creature.',
  blitz: 'It has haste, draws you a card when it dies, and is sacrificed at the next end step.',
  dash: 'It has haste and returns to your hand at the next end step.',
  impending: 'It is not a creature until its last time counter is gone.',
  sneak: 'A creature enters tapped and attacking.',
  warp: 'It is exiled at the next end step, and you may cast it again on a later turn.',
  emerge: 'The mana value of that permanent lowers this cost.',
};

function wholeCost(cast: KeywordCast): Cost[] {
  return cast.sacrifice === null
    ? cast.cost
    : [...cast.cost, { sacrifice: { filter: cast.sacrifice, count: { fixed: '1' } } }];
}

export interface FaceChoiceDialogProps {
  options: FaceOption[];
  sourceName?: string | undefined;
  onConfirm: (choiceIndex: number) => void;
  onCancel?: (() => void) | undefined;
}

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

  const chapters = isChapterChoice(options);
  const mergeSide =
    options.length === 2 && options[0]?.name === 'Over' && options[1]?.name === 'Under';
  const arrangement = options.length > 1 && options.every((opt) => opt.isArrangement);
  const timestamps = arrangement && options.every((opt) => opt.isTimestampOrder);
  const keeper = options.length > 0 && options.every((opt) => opt.isStickerKeeper);
  const ways =
    options.length > 1 &&
    options.some((opt) => opt.keywordCast) &&
    options.every((opt) => opt.name === options[0]?.name);
  const noun = chapters ? 'chapter' : 'face';
  const plainTitle = mergeSide
    ? sourceName
      ? `Merge: ${sourceName}`
      : 'Merge'
    : arrangement
      ? timestamps
        ? 'Order the exiled cards'
        : 'Arrange the cards'
      : ways && sourceName
        ? `Cast ${sourceName}`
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
        : ways
          ? 'Choose the cost to pay for it.'
          : 'Choose which face or characteristics to cast or play.';
  const subtitle = keeper
    ? 'The permanent became several cards. Choose the one that keeps its stickers.'
    : plainSubtitle;
  const listName = chapters
    ? 'Chapters'
    : mergeSide
      ? 'Sides'
      : ways
        ? 'Costs'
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
            const cost = opt.costNow ?? opt.manaCost;
            const costStr = cost ? formatManaCost(cost) : opt.isLand ? 'Land' : null;
            const deeds =
              opt.keywordCast && isMoreThanMana(wholeCost(opt.keywordCast))
                ? costAction(wholeCost(opt.keywordCast))
                : null;
            const note = opt.keywordCast && WHAT_IT_DOES[opt.keywordCast.keyword];
            const printed = opt.manaCost ? formatManaCost(opt.manaCost) : null;
            const printedStr = printed !== null && printed !== costStr ? printed : null;
            return (
              <button
                key={index}
                type="button"
                className={isSelected ? 'choice-card selected' : 'choice-card'}
                role="radio"
                aria-checked={isSelected}
                disabled={opt.unaffordable}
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
                    {opt.keywordCast ? ` - ${KEYWORD_NAMES[opt.keywordCast.keyword]}` : ''}
                  </span>
                  {deeds ? (
                    <span className="face-option-cost">{deeds}</span>
                  ) : (
                    costStr && (
                      <span className="face-option-cost">
                        {printedStr && (
                          <s className="face-option-printed" aria-label={`printed ${printedStr}`}>
                            {printedStr}
                          </s>
                        )}
                        {costStr}
                      </span>
                    )
                  )}
                  {note && <span className="optional-cost-note">{note}</span>}
                  {opt.unaffordable && (
                    <span className="face-option-cost">You cannot pay this now.</span>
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
