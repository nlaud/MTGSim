import { TableDialog } from './TableDialog';

interface VoteDialogProps {
  sourceName: string;
  text: string;
  options: readonly string[];
  optional?: boolean;
  votesSoFar: readonly (readonly [number, string])[];
  seatName: (seat: number) => string;
  onAnswer: (choice: number | null) => void;
}

export function VoteDialog({
  sourceName,
  text,
  options,
  optional = false,
  votesSoFar,
  seatName,
  onAnswer,
}: VoteDialogProps) {
  return (
    <TableDialog
      title={sourceName ? `Vote: ${sourceName}` : 'Vote'}
      subtitle={optional ? 'You may vote one more time.' : text || 'Choose one option to vote for.'}
      className="card-pick-dialog vote-dialog"
    >
      {votesSoFar.length > 0 && (
        <ul className="vote-tally" aria-label="Votes cast so far">
          {votesSoFar.map(([seat, label], index) => (
            <li key={`${seat.toString()}-${index.toString()}`} className="vote-tally-row">
              <span className="vote-tally-seat">{seatName(seat)}</span>
              <span className="vote-tally-choice">{label}</span>
            </li>
          ))}
        </ul>
      )}
      <div className="vote-options" role="group" aria-label="Vote options">
        {options.map((label, index) => (
          <button
            key={`${label}-${index.toString()}`}
            type="button"
            className="vote-option-btn"
            onClick={() => {
              onAnswer(index);
            }}
          >
            {label}
          </button>
        ))}
      </div>
      {optional && (
        <div className="modal-foot">
          <span className="table-dialog-buttons">
            <button
              type="button"
              className="btn2"
              onClick={() => {
                onAnswer(null);
              }}
            >
              Don't vote again
            </button>
          </span>
        </div>
      )}
    </TableDialog>
  );
}
