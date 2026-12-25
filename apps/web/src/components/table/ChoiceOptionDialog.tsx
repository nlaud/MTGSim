import { TableDialog } from './TableDialog';

interface ChoiceOptionDialogProps {
  title: string;
  sourceName: string;
  text: string;
  options: readonly string[];
  onCancel?: (() => void) | undefined;
  onAnswer: (choice: number) => void;
}

export function ChoiceOptionDialog({
  title,
  sourceName,
  text,
  options,
  onCancel,
  onAnswer,
}: ChoiceOptionDialogProps) {
  return (
    <TableDialog
      title={sourceName ? `${title}: ${sourceName}` : title}
      subtitle={text && text !== title ? text : 'Choose one option.'}
      className="card-pick-dialog vote-dialog choice-option-dialog"
      onCancel={onCancel}
    >
      <div className="vote-options" role="group" aria-label={title}>
        {options.map((label, index) => (
          <button
            key={`${label}-${index.toString()}`}
            type="button"
            className="vote-option-btn"
            onClick={() => {
              onAnswer(index);
            }}
          >
            {label.charAt(0).toUpperCase() + label.slice(1)}
          </button>
        ))}
      </div>
      {onCancel && (
        <div className="modal-foot">
          <span className="table-dialog-buttons">
            <button type="button" className="btn2" onClick={onCancel}>
              Cancel
              <kbd>Esc</kbd>
            </button>
          </span>
        </div>
      )}
    </TableDialog>
  );
}
