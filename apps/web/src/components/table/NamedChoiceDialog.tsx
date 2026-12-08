import { useEffect, useState } from 'react';
import type { SyntheticEvent } from 'react';
import { searchCards } from '../../api';
import type { CardNameSearchResult } from '../../generated/CardNameSearchResult';
import type { ChosenValue } from '../../generated/ChosenValue';
import type { Filter } from '../../generated/Filter';
import type { NamedChoiceKind } from '../../generated/NamedChoiceKind';
import type { AskerText } from './askerText';
import { namedChoiceTitle, namedOptionLabel } from './namedChoice';
import { TableDialog } from './TableDialog';

const COLOR_LETTER: Record<string, string> = {
  white: 'W',
  blue: 'U',
  black: 'B',
  red: 'R',
  green: 'G',
};

/** How many card names the search lists at once. */
const SUGGESTION_LIMIT = 15;

interface NamedChoiceDialogProps {
  options: ChosenValue[];
  /** The name of the permanent that asks, whose other abilities refer to the choice. */
  sourceName?: string | undefined;
  /** The ability that asks, with its rules text. */
  ability?: AskerText | undefined;
  playerNames: readonly string[];
  /** The words of a choice between words, in the order of the options (rule 607.2f). */
  words?: readonly string[] | undefined;
  /** Set when the answer can be typed: a card name or a creature type. */
  choiceKind?: NamedChoiceKind | null;
  /** Why the server refused the last answer. */
  errorMessage?: string | null;
  /** `name` is a typed answer; without it, `choice` is the place of an option. */
  onChoose: (choice: number, name?: string) => void;
}

/**
 * Asks for a value that a permanent chooses (rules 607.2d, 201.4, 205.3e, 208.2b).
 * None of these values has a tile on the table, so it is picked here.
 * The game waits for the answer, so the dialog has no cancel.
 */
export function NamedChoiceDialog({
  options,
  sourceName,
  ability,
  playerNames,
  words,
  choiceKind = null,
  errorMessage = null,
  onChoose,
}: NamedChoiceDialogProps) {
  // A refusal is about the answer that was sent, so it goes away once the player types again.
  const [answered, setAnswered] = useState<string | null>(null);
  const shownError = errorMessage === answered ? null : errorMessage;
  const choose = (choice: number, name?: string) => {
    setAnswered(null);
    if (name === undefined) onChoose(choice);
    else onChoose(choice, name);
  };

  return (
    <TableDialog
      title={namedChoiceTitle(options, choiceKind)}
      {...(sourceName === undefined ? {} : { subtitle: sourceName })}
      ability={ability}
      className="named-choice-dialog"
    >
      {shownError && (
        <p className="named-choice-error" role="alert">
          {shownError}
        </p>
      )}
      {choiceKind?.kind === 'cardName' ? (
        <CardNameSearch
          filter={choiceKind.filter ?? null}
          refused={shownError !== null}
          onType={() => {
            setAnswered(errorMessage);
          }}
          onChoose={choose}
        />
      ) : choiceKind?.kind === 'creatureType' ? (
        <CreatureTypeSearch options={options} onChoose={onChoose} />
      ) : (
        <div className="color-pick-row" role="group" aria-label="Options">
          {options.map((option, index) => (
            <button
              key={index}
              type="button"
              className="color-pick"
              data-sound="confirm"
              data-autofocus={index === 0 ? true : undefined}
              onClick={() => {
                onChoose(index);
              }}
            >
              {option.kind === 'color' && (
                <span className={`mana-pip mana-pip-${option.color}`} aria-hidden="true">
                  {COLOR_LETTER[option.color]}
                </span>
              )}
              {namedOptionLabel(option, playerNames, words)}
            </button>
          ))}
        </div>
      )}
    </TableDialog>
  );
}

/**
 * A search field for a card name (rule 201.4), with the names of the card database that the
 * choice accepts. A typed name can be sent as it is, and the server refuses one that is not a
 * card name.
 */
function CardNameSearch({
  filter,
  refused,
  onType,
  onChoose,
}: {
  filter: Filter | null;
  refused: boolean;
  onType: () => void;
  onChoose: (choice: number, name: string) => void;
}) {
  const [query, setQuery] = useState('');
  const [found, setFound] = useState<{ query: string; cards: CardNameSearchResult[] }>({
    query: '',
    cards: [],
  });
  const trimmed = query.trim();
  // The filter is compared by its content: a new view brings a new object with the same filter.
  const filterText = filter === null ? null : JSON.stringify(filter);

  useEffect(() => {
    if (!trimmed) return;
    let cancelled = false;
    const wanted = filterText === null ? null : (JSON.parse(filterText) as Filter);
    void searchCards(trimmed, SUGGESTION_LIMIT, wanted)
      .catch((): CardNameSearchResult[] => [])
      .then((cards) => {
        if (!cancelled) setFound({ query: trimmed, cards });
      });
    return () => {
      cancelled = true;
    };
  }, [trimmed, filterText]);

  const suggestions = trimmed ? found.cards : [];
  const nothingFits = trimmed !== '' && found.query === trimmed && found.cards.length === 0;

  const submit = (event: SyntheticEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (trimmed) onChoose(0, trimmed);
  };

  return (
    <form onSubmit={submit}>
      <div className="named-choice-input-row">
        <input
          type="text"
          className="table-dialog-input"
          aria-label="Card name"
          aria-invalid={refused || undefined}
          placeholder="Search card name..."
          autoComplete="off"
          spellCheck={false}
          data-autofocus=""
          value={query}
          onChange={(e) => {
            onType();
            setQuery(e.target.value);
          }}
        />
        <button type="submit" className="btn2 pri" data-sound="confirm" disabled={!trimmed}>
          Choose
        </button>
      </div>
      {suggestions.length > 0 && (
        <div className="choice-list named-choice-suggestions" role="group" aria-label="Card names">
          {suggestions.map((card) => (
            <button
              key={`${card.oracleId}-${card.name}`}
              type="button"
              className="choice-card named-suggestion"
              data-sound="confirm"
              onClick={() => {
                onChoose(0, card.name);
              }}
            >
              <span className="face-option-name">{card.name}</span>
              <span className="named-suggestion-type">{card.typeLine}</span>
            </button>
          ))}
        </div>
      )}
      {nothingFits && (
        <p className="named-choice-empty" role="status">
          No card name fits.
        </p>
      )}
    </form>
  );
}

/** The creature types (rule 205.3e), narrowed by what is typed. */
function CreatureTypeSearch({
  options,
  onChoose,
}: {
  options: ChosenValue[];
  onChoose: (choice: number) => void;
}) {
  const [query, setQuery] = useState('');
  const typed = query.trim().toLowerCase();
  const shown = options
    .map((option, index) => ({ index, label: namedOptionLabel(option, []) }))
    .filter((entry) => entry.label.toLowerCase().includes(typed));
  // Enter picks the type that was typed in full, or the only one left.
  const picked =
    shown.find((entry) => entry.label.toLowerCase() === typed) ??
    (shown.length === 1 ? shown[0] : undefined);

  const submit = (event: SyntheticEvent<HTMLFormElement>) => {
    event.preventDefault();
    if (picked) onChoose(picked.index);
  };

  return (
    <form onSubmit={submit}>
      <div className="named-choice-input-row">
        <input
          type="text"
          className="table-dialog-input"
          aria-label="Creature type"
          placeholder="Filter creature types..."
          autoComplete="off"
          spellCheck={false}
          data-autofocus=""
          value={query}
          onChange={(e) => {
            setQuery(e.target.value);
          }}
        />
        <button type="submit" className="btn2 pri" data-sound="confirm" disabled={!picked}>
          Choose
        </button>
      </div>
      <div className="color-pick-row named-choice-types" role="group" aria-label="Creature types">
        {shown.map((entry) => (
          <button
            key={entry.index}
            type="button"
            className="color-pick named-type"
            data-sound="confirm"
            onClick={() => {
              onChoose(entry.index);
            }}
          >
            {entry.label}
          </button>
        ))}
      </div>
      {shown.length === 0 && (
        <p className="named-choice-empty" role="status">
          No creature type fits.
        </p>
      )}
    </form>
  );
}
