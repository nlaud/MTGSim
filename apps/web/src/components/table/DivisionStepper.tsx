export interface DivisionControl {
  name: string;
  amount: number;
  canLess: boolean;
  canMore: boolean;
  onLess: () => void;
  onMore: () => void;
}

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
