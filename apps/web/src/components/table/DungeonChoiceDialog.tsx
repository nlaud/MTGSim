import { CardChoice } from './CardChoice';
import { TableDialog } from './TableDialog';

export interface DungeonOption {
  cardId: string;
  name: string;
  imageUrl?: string | null | undefined;
}

interface DungeonChoiceDialogProps {
  options: readonly DungeonOption[];
  onAnswer: (cardId: string) => void;
}

export function DungeonChoiceDialog({ options, onAnswer }: DungeonChoiceDialogProps) {
  return (
    <TableDialog
      title="Venture into the dungeon"
      subtitle="Click the dungeon to enter. You start in its top room."
      className="card-pick-dialog dungeon-choice-dialog"
    >
      <div className="card-choice-grid" role="group" aria-label="Dungeons">
        {options.map((option) => (
          <CardChoice
            key={option.cardId}
            name={option.name}
            imageUrl={option.imageUrl}
            onClick={() => {
              onAnswer(option.cardId);
            }}
          />
        ))}
      </div>
    </TableDialog>
  );
}
