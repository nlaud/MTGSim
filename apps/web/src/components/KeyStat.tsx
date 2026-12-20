/** A key value with its interval: the value in the text color, then "± X" in muted type. */
export function KeyStat({ value, plusMinus }: { value: string; plusMinus: string | null }) {
  return (
    <span className="key-stat">
      <span className="key-rate">{value}</span>
      <span className="key-interval">{plusMinus}</span>
    </span>
  );
}
