import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { useNavigate, useParams } from 'react-router-dom';
import {
  cardImageUrl,
  createDeck,
  deleteDeck,
  duplicateDeck,
  fetchCardDetail,
  getDeck,
  listDecks,
  lookupCard,
  saveDeck,
  validateDeck,
} from '../api';
import type { CardDetail } from '../generated/CardDetail';
import type { DeckDetail } from '../generated/DeckDetail';
import type { DeckSummary } from '../generated/DeckSummary';
import type { FormatKey } from '../generated/FormatKey';
import { ALL_FORMATS, FORMAT_LABELS } from '../formats';
import type { ResolvedDeckEntry } from '../generated/ResolvedDeckEntry';
import type { ValidationReport } from '../generated/ValidationReport';
import { newDeckName } from './deckNames';
import { CardDataBanner } from './CardDataBanner';
import { CardImage, Spinner } from './CardImage';
import { CardStack } from './CardStack';
import { MAX_STACKED_COPIES, STACK_STEP_PX, formatCards } from './cardStackUtils';
import { CardViewer } from './CardViewer';
import { DecklistEditor } from './DecklistEditor';
import { EditableTitle } from './EditableTitle';
import { supportFlag } from './supportFlag';
import { DeleteIcon, DuplicateIcon, EditIcon, ExportIcon } from './Icons';
import type { CardDataContextValue } from '../hooks/useCardData';

/** A deck action that is waiting for the server. */
type PendingAction = 'create' | 'duplicate' | 'delete';

/** The state of the automatic save of the open deck. */
type SaveState =
  | { status: 'idle' }
  | { status: 'saving' }
  | { status: 'saved' }
  | { status: 'error'; message: string };

/** The parts of a deck that the user edits and the server stores. */
interface DeckContent {
  name: string;
  format: FormatKey;
  text: string;
}

/** How long the "Saved" note stays after a save, in milliseconds. */
const SAVED_NOTE_MS = 2000;

/** The number of shimmering placeholder cards while the first report for a deck loads. */
const PLACEHOLDER_TILES = 8;

interface DeckGroup {
  format: FormatKey;
  decks: DeckSummary[];
}

/** Groups decks by format, in the order of the format list, and sorts each group by name. */
function groupDecksByFormat(decks: DeckSummary[]): DeckGroup[] {
  return ALL_FORMATS.map((format) => ({
    format,
    decks: decks
      .filter((d) => d.format === format)
      .sort((a, b) => a.name.localeCompare(b.name, undefined, { sensitivity: 'base' })),
  })).filter((group) => group.decks.length > 0);
}

/** The deck at the top of the deck list. */
function firstDeckInList(decks: DeckSummary[]): DeckSummary | undefined {
  return groupDecksByFormat(decks)[0]?.decks[0];
}

interface DecksScreenProps {
  cardData: CardDataContextValue;
}

export function DecksScreen({ cardData }: DecksScreenProps) {
  const { slug } = useParams<{ slug?: string }>();
  const navigate = useNavigate();

  const [decks, setDecks] = useState<DeckSummary[]>([]);
  const [currentDeckName, setCurrentDeckName] = useState<string>('');
  const [currentFormat, setCurrentFormat] = useState<FormatKey>('modern');
  const [deckText, setDeckText] = useState<string>('');
  const [pendingAction, setPendingAction] = useState<PendingAction | null>(null);
  const [lookupName, setLookupName] = useState<string | null>(null);
  const [saveState, setSaveState] = useState<SaveState>({ status: 'idle' });
  // The decklist editor, and the 1-based line to select when it opens.
  const [editor, setEditor] = useState<{ open: boolean; line: number | null }>({
    open: false,
    line: null,
  });
  // The slug whose deck text is in the editor. A different slug in the URL means a deck is loading.
  const [loadedDeckSlug, setLoadedDeckSlug] = useState<string | null>(null);

  const [validationReport, setValidationReport] = useState<ValidationReport | null>(null);
  // The input that produced the current report. A different input means the report is out of date.
  const [validatedInput, setValidatedInput] = useState<string | null>(null);
  const validationRequestRef = useRef(0);
  const [selectedEntry, setSelectedEntry] = useState<ResolvedDeckEntry | null>(null);
  const [cardDetail, setCardDetail] = useState<CardDetail | null>(null);

  const editButtonRef = useRef<HTMLButtonElement | null>(null);
  const debounceTimerRef = useRef<number | null>(null);
  const loadedSlugRef = useRef<string | null>(null);
  // What the server holds for the open deck, so that a save only runs when something changed.
  const savedContentRef = useRef<DeckContent | null>(null);
  // The last validation and the exact input it checked, so a save can update its deck's
  // list entry without loading the whole list again.
  const lastValidationRef = useRef<{ input: string; report: ValidationReport } | null>(null);
  // Saves run one after another, so that a later save never finishes before an earlier one.
  const saveChainRef = useRef<Promise<void>>(Promise.resolve());
  const savedNoteTimerRef = useRef<number | null>(null);

  const refreshDeckList = useCallback(async () => {
    try {
      const list = await listDecks();
      setDecks(list);
      return list;
    } catch {
      return [];
    }
  }, []);

  // Initial load: fetch deck list
  useEffect(() => {
    let ignore = false;
    listDecks()
      .then((list) => {
        if (!ignore) {
          setDecks(list);
          const first = firstDeckInList(list);
          if (!slug && first) {
            void navigate(`/decks/${first.slug}`, { replace: true });
          }
        }
      })
      .catch(() => undefined);

    return () => {
      ignore = true;
    };
  }, [slug, navigate]);

  // Load specific deck when slug changes
  useEffect(() => {
    if (!slug) {
      loadedSlugRef.current = null;
      return;
    }

    if (loadedSlugRef.current === slug) {
      return;
    }
    loadedSlugRef.current = slug;

    let ignore = false;
    getDeck(slug)
      .then((deck) => {
        if (!ignore && deck) {
          setCurrentDeckName(deck.name);
          setCurrentFormat(deck.format);
          setDeckText(deck.text);
          savedContentRef.current = { name: deck.name, format: deck.format, text: deck.text };
          setLoadedDeckSlug(slug);
          setSaveState({ status: 'idle' });
        }
      })
      .catch(() => {
        // Deck not found or server error
      });

    return () => {
      ignore = true;
    };
  }, [slug]);

  // Debounced validation (300 ms after typing stops)
  useEffect(() => {
    if (debounceTimerRef.current !== null) {
      window.clearTimeout(debounceTimerRef.current);
    }

    debounceTimerRef.current = window.setTimeout(() => {
      const requestId = ++validationRequestRef.current;
      const input = validationInputKey(deckText, currentFormat);
      validateDeck({ text: deckText, format: currentFormat })
        .then((report) => {
          // A reply to an older request must not replace the report of a newer one.
          if (requestId !== validationRequestRef.current) {
            return;
          }
          setValidationReport(report);
          setValidatedInput(input);
          lastValidationRef.current = { input, report };
          // If no entry is currently selected or current selection is gone, select first
          setSelectedEntry((prev) => {
            if (!prev) {
              return report.entries[0] ?? null;
            }
            const match = report.entries.find(
              (e: ResolvedDeckEntry) =>
                e.typedName === prev.typedName && e.lineNumber === prev.lineNumber,
            );
            return match ?? report.entries[0] ?? null;
          });
        })
        .catch(() => {
          // ignore validation fetch error while typing
        });
    }, 300);

    return () => {
      if (debounceTimerRef.current !== null) {
        window.clearTimeout(debounceTimerRef.current);
      }
    };
  }, [deckText, currentFormat]);

  // Fetch card detail for selected entry if it has an oracle_id
  useEffect(() => {
    const oracleId = selectedEntry?.oracleId;
    if (!oracleId) {
      return;
    }

    let ignore = false;
    fetchCardDetail(oracleId)
      .then((detail) => {
        if (!ignore) {
          setCardDetail(detail);
        }
      })
      .catch(() => {
        if (!ignore) {
          setCardDetail(null);
        }
      });

    return () => {
      ignore = true;
    };
  }, [selectedEntry?.oracleId]);

  const displayedCardDetail = selectedEntry?.oracleId ? cardDetail : null;
  const isLoadingDetail = Boolean(
    selectedEntry?.oracleId && cardDetail?.oracleId !== selectedEntry.oracleId,
  );

  const deckGroups = useMemo(() => groupDecksByFormat(decks), [decks]);
  const isLoadingDeck = Boolean(slug) && loadedDeckSlug !== slug;
  const isReportStale =
    validatedInput !== validationInputKey(deckText, currentFormat) || isLoadingDeck;
  const showPlaceholderGrid =
    validationReport === null && (deckText.trim() !== '' || isLoadingDeck);

  // Actions
  const handleNewDeck = async () => {
    if (pendingAction) {
      return;
    }
    setPendingAction('create');
    try {
      const newDeck = await createDeck({
        name: newDeckName(decks.map((d) => d.name)),
        format: 'modern',
        text: '',
      });
      loadedSlugRef.current = newDeck.slug;
      savedContentRef.current = { name: newDeck.name, format: newDeck.format, text: newDeck.text };
      setLoadedDeckSlug(newDeck.slug);
      setCurrentDeckName(newDeck.name);
      setCurrentFormat(newDeck.format);
      setDeckText(newDeck.text);
      setSaveState({ status: 'idle' });
      void navigate(`/decks/${newDeck.slug}`);
      await refreshDeckList();
      // A new deck is empty, so it starts in the decklist editor.
      setEditor({ open: true, line: null });
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : 'Failed to create deck';
      alert(msg);
    } finally {
      setPendingAction(null);
    }
  };

  /**
   * Saves the open deck when its content differs from what the server holds.
   * A rename can change the slug, and the URL follows it.
   */
  const persistDeck = (content: DeckContent) => {
    if (!slug) {
      return;
    }
    const deckSlug = slug;
    saveChainRef.current = saveChainRef.current.then(async () => {
      const saved = savedContentRef.current;
      if (
        saved?.name === content.name &&
        saved.format === content.format &&
        saved.text === content.text
      ) {
        return;
      }
      if (savedNoteTimerRef.current !== null) {
        window.clearTimeout(savedNoteTimerRef.current);
      }
      setSaveState({ status: 'saving' });
      try {
        const result = await saveDeck(deckSlug, content);
        savedContentRef.current = content;
        setSaveState({ status: 'saved' });
        savedNoteTimerRef.current = window.setTimeout(() => {
          setSaveState({ status: 'idle' });
        }, SAVED_NOTE_MS);
        // The list entry of the saved deck comes from the validation of the text it saved,
        // which is what the server computes too. Without one, the list reloads.
        const validated = lastValidationRef.current;
        if (validated?.input === validationInputKey(content.text, content.format)) {
          const summary = deckSummaryFromReport(result, validated.report);
          setDecks((list) => [
            ...list.filter((d) => d.slug !== deckSlug && d.slug !== summary.slug),
            summary,
          ]);
        } else {
          await refreshDeckList();
        }
        if (result.slug !== deckSlug) {
          loadedSlugRef.current = result.slug;
          setLoadedDeckSlug(result.slug);
          void navigate(`/decks/${result.slug}`, { replace: true });
        }
      } catch (err: unknown) {
        setSaveState({
          status: 'error',
          message: err instanceof Error ? err.message : 'The deck was not saved.',
        });
      }
    });
  };

  const handleRename = (name: string) => {
    setCurrentDeckName(name);
    persistDeck({ name, format: currentFormat, text: deckText });
  };

  const handleFormatChange = (format: FormatKey) => {
    setCurrentFormat(format);
    persistDeck({ name: currentDeckName, format, text: deckText });
  };

  const openEditor = (line: number | null) => {
    setEditor({ open: true, line });
  };

  const closeEditor = () => {
    setEditor({ open: false, line: null });
    persistDeck({ name: currentDeckName, format: currentFormat, text: deckText });
    editButtonRef.current?.focus();
  };

  const handleExportDeck = () => {
    if (!slug) {
      return;
    }
    const blob = new Blob([deckText], { type: 'text/plain;charset=utf-8' });
    const url = URL.createObjectURL(blob);
    const link = document.createElement('a');
    link.href = url;
    link.download = `${slug}.txt`;
    document.body.appendChild(link);
    link.click();
    link.remove();
    URL.revokeObjectURL(url);
  };

  const handleDuplicateDeck = async () => {
    if (!slug || pendingAction) {
      return;
    }
    setPendingAction('duplicate');
    try {
      const duplicated = await duplicateDeck(slug);
      loadedSlugRef.current = duplicated.slug;
      savedContentRef.current = {
        name: duplicated.name,
        format: duplicated.format,
        text: duplicated.text,
      };
      setLoadedDeckSlug(duplicated.slug);
      setCurrentDeckName(duplicated.name);
      setCurrentFormat(duplicated.format);
      setDeckText(duplicated.text);
      await refreshDeckList();
      void navigate(`/decks/${duplicated.slug}`);
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : 'Failed to duplicate deck';
      alert(msg);
    } finally {
      setPendingAction(null);
    }
  };

  const handleDeleteDeck = async () => {
    if (!slug || pendingAction) {
      return;
    }
    const confirmed = window.confirm(`Are you sure you want to delete "${currentDeckName}"?`);
    if (!confirmed) {
      return;
    }
    setPendingAction('delete');
    try {
      await deleteDeck(slug);
      const remaining = await refreshDeckList();
      const firstRemaining = firstDeckInList(remaining);
      if (firstRemaining) {
        void navigate(`/decks/${firstRemaining.slug}`);
      } else {
        void navigate('/decks');
      }
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : 'Failed to delete deck';
      alert(msg);
    } finally {
      setPendingAction(null);
    }
  };

  const handleScryfallLookup = async (cardName: string) => {
    if (lookupName) {
      return;
    }
    setLookupName(cardName);
    try {
      const result = await lookupCard({ name: cardName, set: null, number: null });
      if (result) {
        // Revalidate deck immediately
        const requestId = ++validationRequestRef.current;
        const report = await validateDeck({ text: deckText, format: currentFormat });
        if (requestId === validationRequestRef.current) {
          setValidationReport(report);
          setValidatedInput(validationInputKey(deckText, currentFormat));
        }
      } else {
        alert(`"${cardName}" was not found on Scryfall.`);
      }
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : 'Lookup failed';
      alert(msg);
    } finally {
      setLookupName(null);
    }
  };

  // Group resolved entries by section for grid
  const groupedEntries = useMemo(() => {
    if (!validationReport) {
      return { commander: [], deck: [], attractions: [], sideboard: [] };
    }
    const commander: ResolvedDeckEntry[] = [];
    const deck: ResolvedDeckEntry[] = [];
    const attractions: ResolvedDeckEntry[] = [];
    const sideboard: ResolvedDeckEntry[] = [];

    for (const entry of validationReport.entries) {
      if (entry.section === 'commander') {
        commander.push(entry);
      } else if (entry.section === 'sideboard' || entry.section === 'companion') {
        sideboard.push(entry);
      } else if (entry.attraction) {
        attractions.push(entry);
      } else {
        deck.push(entry);
      }
    }

    // Largest piles first. The sort is stable, so equal quantities keep the decklist order.
    const byQuantity = (a: ResolvedDeckEntry, b: ResolvedDeckEntry) => b.quantity - a.quantity;
    return {
      commander: commander.sort(byQuantity),
      deck: deck.sort(byQuantity),
      attractions: attractions.sort(byQuantity),
      sideboard: sideboard.sort(byQuantity),
    };
  }, [validationReport]);

  const circledEntries = useMemo(
    () => (validationReport?.entries ?? []).filter((entry) => Boolean(entry.circled)),
    [validationReport],
  );

  return (
    <div className="decks-container">
      <CardDataBanner
        cardStatus={cardData.cardStatus}
        isChecking={cardData.isChecking}
        onTriggerUpdate={() => {
          void cardData.startUpdate();
        }}
      />

      <div className="decks-layout">
        {/* Left Column: Deck Rail */}
        <nav className="rail" aria-label="Deck collection">
          <div className="rail-head">
            <h4 className="rail-title">Decks</h4>
            <button
              type="button"
              className="rail-new"
              onClick={() => {
                void handleNewDeck();
              }}
              disabled={pendingAction !== null}
              aria-label="Create new deck"
              aria-busy={pendingAction === 'create'}
            >
              {pendingAction === 'create' && <Spinner />}
              New deck
            </button>
          </div>
          {deckGroups.map((group) => {
            const headingId = `deck-group-${group.format}`;
            return (
              <section key={group.format} className="rail-group" aria-labelledby={headingId}>
                <h5 className="rail-group-head">
                  <span id={headingId}>{FORMAT_LABELS[group.format]}</span>
                  <span className="rail-group-count">{group.decks.length}</span>
                </h5>
                <div className="rail-list" role="list">
                  {group.decks.map((d) => {
                    const isSelected = d.slug === slug;
                    const hasProblems = d.problemCount > 0;
                    return (
                      <div
                        key={d.slug}
                        role="listitem"
                        className={isSelected ? 'deck-item on' : 'deck-item'}
                        onClick={() => {
                          void navigate(`/decks/${d.slug}`);
                        }}
                        tabIndex={0}
                        onKeyDown={(e) => {
                          if (e.key === 'Enter' || e.key === ' ') {
                            void navigate(`/decks/${d.slug}`);
                          }
                        }}
                        aria-current={isSelected ? 'true' : undefined}
                      >
                        <b>
                          {d.name}
                          {isSelected && isLoadingDeck && <Spinner />}
                        </b>
                        <small>
                          {formatCards(d.cardCount)} -{' '}
                          {hasProblems ? (
                            <i className="problems">
                              {d.problemCount} {d.problemCount === 1 ? 'problem' : 'problems'}
                            </i>
                          ) : (
                            'legal'
                          )}
                        </small>
                      </div>
                    );
                  })}
                </div>
              </section>
            );
          })}
          {decks.length === 0 && (
            <div style={{ padding: '16px', color: 'var(--t-muted)', fontSize: '12px' }}>
              No decks yet.
            </div>
          )}
        </nav>

        {/* Middle Column: Deck Editor */}
        <main className="ed">
          {/* With no deck open there is nothing to edit: no title, format, tools or problems. */}
          {!slug ? (
            <p className="ed-empty">
              {decks.length === 0
                ? 'No decks yet. Make one with New deck.'
                : 'Pick a deck on the left to see its cards.'}
            </p>
          ) : (
            <>
              <div className="deck-head">
                <EditableTitle
                  key={slug}
                  name={currentDeckName}
                  label="Deck name"
                  hint="Rename deck"
                  onRename={handleRename}
                />
                <span className="save-state" role="status">
                  {saveState.status === 'saving' && (
                    <>
                      <Spinner />
                      Saving
                    </>
                  )}
                  {saveState.status === 'saved' && 'Saved'}
                  {saveState.status === 'error' && (
                    <span className="save-error" title={saveState.message}>
                      Not saved
                    </span>
                  )}
                </span>

                <select
                  className="inp"
                  value={currentFormat}
                  onChange={(e) => {
                    handleFormatChange(e.target.value as FormatKey);
                  }}
                  aria-label="Format selection"
                  disabled={!slug}
                >
                  {ALL_FORMATS.map((fmt) => (
                    <option key={fmt} value={fmt}>
                      {FORMAT_LABELS[fmt]}
                    </option>
                  ))}
                </select>

                <div className="icon-group">
                  <button
                    ref={editButtonRef}
                    type="button"
                    className="icon-btn"
                    onClick={() => {
                      openEditor(null);
                    }}
                    disabled={!slug || isLoadingDeck}
                    aria-label="Edit decklist"
                    title="Edit decklist"
                  >
                    <EditIcon />
                  </button>

                  <button
                    type="button"
                    className="icon-btn"
                    onClick={handleExportDeck}
                    disabled={!slug || isLoadingDeck}
                    aria-label="Export decklist"
                    title="Export decklist"
                  >
                    <ExportIcon />
                  </button>

                  <button
                    type="button"
                    className="icon-btn"
                    onClick={() => {
                      void handleDuplicateDeck();
                    }}
                    disabled={pendingAction !== null || saveState.status === 'saving' || !slug}
                    aria-label="Duplicate deck"
                    title="Duplicate deck"
                    aria-busy={pendingAction === 'duplicate'}
                  >
                    {pendingAction === 'duplicate' ? <Spinner /> : <DuplicateIcon />}
                  </button>

                  <button
                    type="button"
                    className="icon-btn danger"
                    onClick={() => {
                      void handleDeleteDeck();
                    }}
                    disabled={pendingAction !== null || saveState.status === 'saving' || !slug}
                    aria-label="Delete deck"
                    title="Delete deck"
                    aria-busy={pendingAction === 'delete'}
                  >
                    {pendingAction === 'delete' ? <Spinner /> : <DeleteIcon />}
                  </button>
                </div>
              </div>

              {validationReport && validationReport.problems.length > 0 && (
                <ul
                  className={isReportStale ? 'deck-problems stale' : 'deck-problems'}
                  aria-label="Deck problems"
                >
                  {validationReport.problems.map((prob, idx) => {
                    const line = prob.lineNumber;
                    return (
                      <li key={idx} className="problem">
                        {line === null ? (
                          <span className="problem-target">{prob.target}</span>
                        ) : (
                          <button
                            type="button"
                            className="problem-target"
                            aria-label={`Edit ${prob.target} in the decklist`}
                            title="Edit this line"
                            onClick={() => {
                              openEditor(line);
                            }}
                          >
                            {prob.target}
                          </button>
                        )}
                        <span className="problem-msg">{prob.message}</span>
                        {prob.isUnknown && prob.unknownName && (
                          <button
                            type="button"
                            className="action-link"
                            disabled={lookupName !== null}
                            aria-busy={lookupName === prob.unknownName}
                            onClick={() => {
                              const name = prob.unknownName;
                              if (name) {
                                void handleScryfallLookup(name);
                              }
                            }}
                          >
                            {lookupName === prob.unknownName ? (
                              <>
                                <Spinner />
                                Looking up on Scryfall
                              </>
                            ) : (
                              'Look up on Scryfall'
                            )}
                          </button>
                        )}
                      </li>
                    );
                  })}
                </ul>
              )}

              {circledEntries.length > 0 && (
                <div
                  className={isReportStale ? 'deck-note stale' : 'deck-note'}
                  role="note"
                  aria-label="Circled colors notice"
                >
                  <span className="deck-note-label">Circled colors</span>
                  <span className="deck-note-msg">
                    {circledEntries
                      .map((e) => `${e.resolvedName ?? e.typedName} [${e.circled ?? ''}]`)
                      .join(', ')}
                    . Keep the [WB] suffix in the decklist to pick two colors; they also count
                    toward Commander color identity.
                  </span>
                </div>
              )}

              {editor.open && (
                <DecklistEditor
                  deckName={currentDeckName}
                  text={deckText}
                  problemCount={validationReport?.problems.length ?? 0}
                  selectLine={editor.line}
                  onChange={setDeckText}
                  onClose={closeEditor}
                />
              )}

              {/* Card Grid Sections */}
              <div
                className={isReportStale && !showPlaceholderGrid ? 'grid-area stale' : 'grid-area'}
              >
                {showPlaceholderGrid && (
                  <div className="grid6" aria-hidden="true">
                    {Array.from({ length: PLACEHOLDER_TILES }, (_, i) => (
                      <div key={i} className="tile placeholder">
                        <div className="card-img loading" />
                      </div>
                    ))}
                  </div>
                )}
                {groupedEntries.commander.length > 0 && (
                  <div style={{ marginBottom: '16px' }}>
                    <p className="lab" style={{ marginBottom: '8px' }}>
                      Commander - {groupedEntries.commander.reduce((acc, c) => acc + c.quantity, 0)}{' '}
                      cards
                    </p>
                    <div className="grid6">
                      {groupedEntries.commander.map((entry, idx) => (
                        <CardTile
                          key={`cmd-${idx.toString()}`}
                          entry={entry}
                          isSelected={
                            selectedEntry?.typedName === entry.typedName &&
                            selectedEntry.lineNumber === entry.lineNumber
                          }
                          onSelect={() => {
                            setSelectedEntry(entry);
                          }}
                        />
                      ))}
                    </div>
                  </div>
                )}

                <div hidden={showPlaceholderGrid}>
                  <p className="lab grid-lab">
                    <span>
                      Deck -{' '}
                      {formatCards(groupedEntries.deck.reduce((acc, c) => acc + c.quantity, 0))}
                      {isReportStale && <Spinner />}
                    </span>
                    {validationReport && validationReport.totals.totalDistinctCards > 0 && (
                      <span className="grid-lab-note">
                        {validationReport.totals.notImplementedDistinct} of{' '}
                        {validationReport.totals.totalDistinctCards} not implemented
                        {validationReport.totals.notPlannedDistinct > 0 && (
                          <>, {validationReport.totals.notPlannedDistinct} not planned</>
                        )}
                      </span>
                    )}
                  </p>
                  {validationReport?.entries.length === 0 && !isReportStale && (
                    <p className="empty-deck">
                      This deck has no cards yet.{' '}
                      <button
                        type="button"
                        className="action-link"
                        onClick={() => {
                          openEditor(null);
                        }}
                      >
                        Edit the decklist
                      </button>
                    </p>
                  )}
                  <div className="grid6">
                    {groupedEntries.deck.map((entry, idx) => (
                      <CardTile
                        key={`deck-${idx.toString()}`}
                        entry={entry}
                        isSelected={
                          selectedEntry?.typedName === entry.typedName &&
                          selectedEntry.lineNumber === entry.lineNumber
                        }
                        onSelect={() => {
                          setSelectedEntry(entry);
                        }}
                      />
                    ))}
                  </div>
                </div>

                {groupedEntries.attractions.length > 0 && (
                  <div style={{ marginTop: '16px' }}>
                    <p className="lab" style={{ marginBottom: '8px' }}>
                      Attraction deck -{' '}
                      {formatCards(
                        groupedEntries.attractions.reduce((acc, c) => acc + c.quantity, 0),
                      )}
                    </p>
                    <div className="grid6">
                      {groupedEntries.attractions.map((entry, idx) => (
                        <CardTile
                          key={`attraction-${idx.toString()}`}
                          entry={entry}
                          isSelected={
                            selectedEntry?.typedName === entry.typedName &&
                            selectedEntry.lineNumber === entry.lineNumber
                          }
                          onSelect={() => {
                            setSelectedEntry(entry);
                          }}
                        />
                      ))}
                    </div>
                  </div>
                )}

                {groupedEntries.sideboard.length > 0 && (
                  <div style={{ marginTop: '16px' }}>
                    <p className="lab" style={{ marginBottom: '8px' }}>
                      Sideboard - {groupedEntries.sideboard.reduce((acc, c) => acc + c.quantity, 0)}{' '}
                      cards
                    </p>
                    <div className="grid6">
                      {groupedEntries.sideboard.map((entry, idx) => (
                        <CardTile
                          key={`sb-${idx.toString()}`}
                          entry={entry}
                          isSelected={
                            selectedEntry?.typedName === entry.typedName &&
                            selectedEntry.lineNumber === entry.lineNumber
                          }
                          onSelect={() => {
                            setSelectedEntry(entry);
                          }}
                        />
                      ))}
                    </div>
                  </div>
                )}
              </div>
            </>
          )}
        </main>

        {/* Right Column: Card Inspector */}
        <CardViewer
          key={
            selectedEntry
              ? `${selectedEntry.typedName}-${selectedEntry.lineNumber.toString()}`
              : 'none'
          }
          entry={selectedEntry}
          cardDetail={displayedCardDetail}
          currentFormat={currentFormat}
          isLoading={isLoadingDetail}
        />
      </div>
    </div>
  );
}

interface CardTileProps {
  entry: ResolvedDeckEntry;
  isSelected: boolean;
  onSelect: () => void;
}

function CardTile({ entry, isSelected, onSelect }: CardTileProps) {
  const name = entry.resolvedName ?? entry.typedName;
  const isIllegal = entry.flags.some((f) => f.toLowerCase() === 'illegal');
  const isUnknown = entry.flags.some((f) => f.toLowerCase() === 'unknown');
  const support = supportFlag(entry.supportStatus);

  return (
    <div
      className={isSelected ? 'tile on' : 'tile'}
      onClick={onSelect}
      role="button"
      tabIndex={0}
      onKeyDown={(e) => {
        if (e.key === 'Enter' || e.key === ' ') {
          onSelect();
        }
      }}
      aria-label={`${entry.quantity.toString()} ${entry.quantity === 1 ? 'copy' : 'copies'} of ${name}`}
    >
      <CardStack
        count={entry.quantity}
        maxStackedCopies={MAX_STACKED_COPIES}
        stepPx={STACK_STEP_PX}
        backClassName={() => (entry.printingId ? 'stack-back' : 'ph stack-back')}
        renderBack={() =>
          entry.printingId ? (
            <CardImage src={cardImageUrl(entry.printingId, 0, 'grid')} alt="" ariaHidden />
          ) : null
        }
        front={
          entry.printingId ? (
            <CardImage src={cardImageUrl(entry.printingId, 0, 'grid')} alt={name} />
          ) : (
            <div className="ph" title={entry.typedName}>
              <span className="ph-name">{entry.typedName}</span>
            </div>
          )
        }
        countBadge={
          entry.quantity > MAX_STACKED_COPIES ? (
            <span className="stack-count" aria-hidden="true">
              {entry.quantity}
            </span>
          ) : null
        }
      />

      <div className="capn">
        <div className="flags">
          {entry.circled && (
            <span
              className="flag"
              title={`Circled colors: ${entry.circled} ([${entry.circled}] in decklist)`}
            >
              [{entry.circled}]
            </span>
          )}
          {isUnknown && (
            <span className="flag bad" title="Card not in database">
              Unknown
            </span>
          )}
          {isIllegal && (
            <span className="flag bad" title={entry.note ?? 'Not legal in this format'}>
              Illegal
            </span>
          )}
          <span
            className={`flag ${support.tone}`}
            title={support.reason ?? 'Supported by the engine'}
          >
            {support.short}
          </span>
        </div>
      </div>
    </div>
  );
}

/** The deck text and format that a validation report belongs to. */
/** The deck list entry for a saved deck, from the validation of the text it saved. */
function deckSummaryFromReport(deck: DeckDetail, report: ValidationReport): DeckSummary {
  const { deckCount, sideboardCount, commanderCount } = report.totals;
  return {
    slug: deck.slug,
    name: deck.name,
    format: deck.format,
    cardCount: deckCount + sideboardCount + commanderCount,
    problemCount: report.problems.length,
    isLegal: report.problems.length === 0,
  };
}

function validationInputKey(text: string, format: FormatKey): string {
  return `${format}\n${text}`;
}
