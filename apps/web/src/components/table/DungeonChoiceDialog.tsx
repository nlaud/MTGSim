import { TableDialog } from './TableDialog';

interface DungeonChoiceDialogProps {
  /** The dungeon cards the player owns outside the game, as card ids with their names. */
  options: readonly { cardId: string; name: string }[];
  onAnswer: (cardId: string) => void;
}

/**
 * Asks which dungeon card to bring into the command zone (rule 309.2a). The cards are outside
 * the game, so they have no tile on the table and the choice is a dialog.
 */
export function DungeonChoiceDialog({ options, onAnswer }: DungeonChoiceDialogProps) {
  return (
    <TableDialog
      title="Venture into the dungeon"
      subtitle="Choose a dungeon card from outside the game to put into the command zone."
      className="dungeon-choice-dialog"
    >
      <div className="modal-foot">
        <span className="table-dialog-buttons">
          {options.map((option, index) => (
            <button
              key={option.cardId}
              type="button"
              className="btn2 pri"
              data-autofocus={index === 0 ? '' : undefined}
              onClick={() => {
                onAnswer(option.cardId);
              }}
            >
              {option.name}
            </button>
          ))}
        </span>
      </div>
    </TableDialog>
  );
}
