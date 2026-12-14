import type { AskerText } from './askerText';

export function AbilityTextBlock({ asker }: { asker: AskerText }) {
  return (
    <div className="ability-text-block" aria-label="Rules text">
      <b>{asker.name}</b>
      <span className="ability-text-block-text">{asker.text}</span>
    </div>
  );
}
