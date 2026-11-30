import type { ZoneId } from '../../generated/ZoneId';
import { TableDialog } from './TableDialog';

interface CommandZoneDialogProps {
  /** The name of the commander. */
  cardName: string;
  /** The zone the commander is in, or is about to go to from the battlefield or the stack. */
  zone: ZoneId;
  /** Whether the seat always puts its commander into the command zone. */
  alwaysMove: boolean;
  onAlwaysMoveChange: (always: boolean) => void;
  /** True puts the commander into the command zone. */
  onAnswer: (moveIt: boolean) => void;
}

/** The zone as it reads in "goes to ..." and "stays in ...", and the label of the other button. */
function zoneWords(zone: ZoneId): { place: string; staying: string } {
  switch (zone.kind) {
    case 'hand':
      return { place: 'your hand', staying: 'Put it into your hand' };
    case 'library':
      return { place: 'your library', staying: 'Put it into your library' };
    case 'graveyard':
      return { place: 'your graveyard', staying: 'Leave it in the graveyard' };
    case 'exile':
      return { place: 'exile', staying: 'Leave it in exile' };
    default:
      return { place: 'another zone', staying: 'Leave it' };
  }
}

/**
 * Asks whether a commander goes to the command zone instead of a graveyard, exile, a hand or a
 * library (rules 903.9a and 903.9b).
 */
export function CommandZoneDialog({
  cardName,
  zone,
  alwaysMove,
  onAlwaysMoveChange,
  onAnswer,
}: CommandZoneDialogProps) {
  const { place, staying } = zoneWords(zone);
  const leaving = zone.kind === 'hand' || zone.kind === 'library';
  return (
    <TableDialog
      title={`Commander: ${cardName}`}
      subtitle={
        leaving
          ? `${cardName} would go to ${place}. You may put it into the command zone instead.`
          : `${cardName} is in ${place}. You may put it into the command zone.`
      }
      className="command-zone-dialog"
    >
      <label className="command-zone-always">
        <input
          type="checkbox"
          checked={alwaysMove}
          onChange={(e) => {
            onAlwaysMoveChange(e.target.checked);
          }}
        />
        <span>Always move it to the command zone</span>
      </label>
      <div className="modal-foot">
        <span className="modal-hint modal-note" role="status">
          Casting it from the command zone later costs more for each earlier cast.
        </span>
        <span className="table-dialog-buttons">
          <button
            type="button"
            className="btn2"
            onClick={() => {
              onAnswer(false);
            }}
          >
            {staying}
          </button>
          <button
            type="button"
            className="btn2 pri"
            data-autofocus
            data-space-primary=""
            data-sound="confirm"
            onClick={() => {
              onAnswer(true);
            }}
          >
            Move to the command zone
          </button>
        </span>
      </div>
    </TableDialog>
  );
}
