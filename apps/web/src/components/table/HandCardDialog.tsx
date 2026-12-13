import { CardFace } from './CardChoice';
import { TableDialog } from './TableDialog';

export type HandCardAction = 'discard' | 'cast' | 'play';

const LABEL: Record<HandCardAction, string> = {
  discard: 'Discard it',
  cast: 'Cast it',
  play: 'Play it',
};

interface HandCardDialogProps {
  cardName: string;
  imageUrl?: string | null | undefined;
  actions: HandCardAction[];
  onChoose: (action: HandCardAction, timeStamp: number) => void;
  onClose: () => void;
}

export function HandCardDialog({
  cardName,
  imageUrl,
  actions,
  onChoose,
  onClose,
}: HandCardDialogProps) {
  const main = actions.length > 1 ? actions.length - 1 : -1;
  return (
    <TableDialog
      title={cardName}
      subtitle="Choose what to do with this card."
      className="hand-card-dialog"
      onCancel={onClose}
    >
      <div className="card-choice-face">
        <CardFace name={cardName} imageUrl={imageUrl} />
      </div>
      <div className="modal-foot">
        <span className="table-dialog-buttons">
          <button type="button" className="btn2" onClick={onClose}>
            Not now
          </button>
          {actions.map((action, index) => (
            <button
              key={action}
              type="button"
              className={index === main ? 'btn2 pri' : 'btn2'}
              data-autofocus={index === main ? '' : undefined}
              data-space-primary={index === main ? '' : undefined}
              data-sound="confirm"
              onClick={(e) => {
                onChoose(action, e.timeStamp);
              }}
            >
              {LABEL[action]}
            </button>
          ))}
        </span>
      </div>
    </TableDialog>
  );
}
