import { CardChoice } from './CardChoice';
import { TableDialog } from './TableDialog';

export interface DungeonOption {
  cardId: string;
  name: string;
  imageUrl?: string | null | undefined;
}

interface DungeonChoiceDialogProps {
  /** The dungeon cards the player can bring into the game. */
  options: readonly DungeonOption[];
  onAnswer: (cardId: string) => void;
}

/**
 * Asks which dungeon card to bring into the command zone (rule 309.2a). The cards are outside
 * the game, so they have no tile on the table: the dialog shows the cards themselves, and a
 * click on one enters it.
 */
export function DungeonChoiceDialog({ options, onAnswer }: DungeonChoiceDialogProps) {
  return (
    <TableDialog
      title="Venture into the dungeon"
      subtitle="Click the dungeon to enter. You start in its top room."
      className="card-pick-dialog dungeon-choice-dialog"
    >
      <div className="card-choice-grid" role="group" aria-label="Dungeons">
        {options.map((option, index) => (
          <CardChoice
            key={option.cardId}
            name={option.name}
            imageUrl={option.imageUrl}
            autoFocus={index === 0}
            onClick={() => {
              onAnswer(option.cardId);
            }}
          />
        ))}
      </div>
    </TableDialog>
  );
}
