/** The amount one target takes in a division, with the buttons that move it (rule 601.2d). */
export interface DivisionControl {
  name: string;
  amount: number;
  canLess: boolean;
  canMore: boolean;
  onLess: () => void;
  onMore: () => void;
}

/** Shown on the tile of a chosen target while a spell divides its amount among its targets. */
export function DivisionStepper({ control }: { control: DivisionControl }) {
  return (
    <div
      className="division-stepper"
      data-testid="division-stepper"
      onClick={(e) => {
        e.stopPropagation();
      }}
    >
      <button
        type="button"
        className="division-step"
        aria-label={`Less for ${control.name}`}
        disabled={!control.canLess}
        onClick={control.onLess}
      >
        -
      </button>
      <output className="division-amount" aria-label={`Amount for ${control.name}`}>
        {control.amount}
      </output>
      <button
        type="button"
        className="division-step"
        aria-label={`More for ${control.name}`}
        disabled={!control.canMore}
        onClick={control.onMore}
      >
        +
      </button>
    </div>
  );
}
