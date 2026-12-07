import type { ChosenValue } from '../../generated/ChosenValue';
import type { AskerText } from './askerText';
import { namedChoiceTitle, namedOptionLabel } from './namedChoice';
import { TableDialog } from './TableDialog';

const COLOR_LETTER: Record<string, string> = {
  white: 'W',
  blue: 'U',
  black: 'B',
  red: 'R',
  green: 'G',
};

interface NamedChoiceDialogProps {
  options: ChosenValue[];
  /** The name of the permanent that enters, whose other abilities refer to the choice. */
  sourceName?: string | undefined;
  /** The ability that asks, with its rules text. */
  ability?: AskerText | undefined;
  playerNames: string[];
  /** The words of a choice between words, in the order of the options (rule 607.2f). */
  words?: readonly string[] | undefined;
  onChoose: (index: number) => void;
}

/**
 * Asks for the value a permanent chooses as it enters the battlefield (rule 607.2d).
 * A color, a card type or an opponent has no tile on the table, so it is picked here.
 * The game waits for the answer, so the dialog has no cancel.
 */
export function NamedChoiceDialog({
  options,
  sourceName,
  ability,
  playerNames,
  words,
  onChoose,
}: NamedChoiceDialogProps) {
  return (
    <TableDialog
      title={namedChoiceTitle(options)}
      {...(sourceName === undefined ? {} : { subtitle: sourceName })}
      ability={ability}
      className="named-choice-dialog"
    >
      <div className="color-pick-row" role="group" aria-label="Options">
        {options.map((option, index) => (
          <button
            key={index}
            type="button"
            className="color-pick"
            data-sound="confirm"
            data-autofocus={index === 0 ? true : undefined}
            onClick={() => {
              onChoose(index);
            }}
          >
            {option.kind === 'color' && (
              <span className={`mana-pip mana-pip-${option.color}`} aria-hidden="true">
                {COLOR_LETTER[option.color]}
              </span>
            )}
            {namedOptionLabel(option, playerNames, words)}
          </button>
        ))}
      </div>
    </TableDialog>
  );
}
