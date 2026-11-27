import type { AskerText } from './askerText';

/** The name and the rules text of the spell or ability that asks a question. */
export function AbilityTextBlock({ asker }: { asker: AskerText }) {
  return (
    <div className="ability-text-block" aria-label="Rules text">
      <b>{asker.name}</b>
      <span className="ability-text-block-text">{asker.text}</span>
    </div>
  );
}
