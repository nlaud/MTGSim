import type { Cost } from '../../generated/Cost';
import { describeCost } from './describeCost';
import { TableDialog } from './TableDialog';

export interface RevealDrawnDialogProps {
  cardName: string;
  miracle?: Cost[] | undefined;
  onAnswer: (reveal: boolean) => void;
}

export function RevealDrawnDialog({ cardName, miracle = [], onAnswer }: RevealDrawnDialogProps) {
  const isMiracle = miracle.length > 0;
  return (
    <TableDialog
      title={isMiracle ? `Miracle: ${cardName}` : 'Reveal the card you drew?'}
      subtitle={
        isMiracle
          ? `Reveal the card you drew to cast it for ${describeCost(miracle)}.`
          : `You drew ${cardName}. Revealing it shows it to every player.`
      }
      className="reveal-drawn-dialog"
    >
      <div className="modal-foot">
        <span className="modal-hint" role="status" />
        <span className="table-dialog-buttons">
          <button
            type="button"
            className="btn2"
            data-sound="confirm"
            onClick={() => {
              onAnswer(false);
            }}
          >
            Keep hidden
          </button>
          <button
            type="button"
            className="btn2 pri"
            data-space-primary=""
            data-sound="confirm"
            data-autofocus
            onClick={() => {
              onAnswer(true);
            }}
          >
            Reveal
            <kbd>Space</kbd>
          </button>
        </span>
      </div>
    </TableDialog>
  );
}
