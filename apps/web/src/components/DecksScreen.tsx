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
import type { DeckSummary } from '../generated/DeckSummary';
import type { FormatKey } from '../generated/FormatKey';
import type { ResolvedDeckEntry } from '../generated/ResolvedDeckEntry';
import type { ValidationProblem } from '../generated/ValidationProblem';
import type { ValidationReport } from '../generated/ValidationReport';
import { CardDataBanner } from './CardDataBanner';
import { CardImage, Spinner } from './CardImage';
import { CardViewer } from './CardViewer';
import type { CardDataContextValue } from '../hooks/useCardData';

/** A deck action that is waiting for the server. */
type PendingAction = 'create' | 'save' | 'duplicate' | 'delete';

/** The number of shimmering placeholder cards while the first report for a deck loads. */
const PLACEHOLDER_TILES = 8;

const ALL_FORMATS: FormatKey[] = [
  'standard',
  'pioneer',
  'modern',
  'legacy',
  'vintage',
  'pauper',
  'commander',
  'freeform',
];

const FORMAT_LABELS: Record<FormatKey, string> = {
  standard: 'Standard',
  pioneer: 'Pioneer',
  modern: 'Modern',
  legacy: 'Legacy',
  vintage: 'Vintage',
  pauper: 'Pauper',
  commander: 'Commander',
  freeform: 'Freeform',
};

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
  const [saveMessage, setSaveMessage] = useState<string | null>(null);
  // The slug whose deck text is in the editor. A different slug in the URL means a deck is loading.
  const [loadedDeckSlug, setLoadedDeckSlug] = useState<string | null>(null);

  const [validationReport, setValidationReport] = useState<ValidationReport | null>(null);
  // The input that produced the current report. A different input means the report is out of date.
  const [validatedInput, setValidatedInput] = useState<string | null>(null);
  const validationRequestRef = useRef(0);
  const [selectedEntry, setSelectedEntry] = useState<ResolvedDeckEntry | null>(null);
  const [cardDetail, setCardDetail] = useState<CardDetail | null>(null);

  const textareaRef = useRef<HTMLTextAreaElement | null>(null);
  const debounceTimerRef = useRef<number | null>(null);
  const loadedSlugRef = useRef<string | null>(null);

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
          setLoadedDeckSlug(slug);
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
        name: 'New Deck',
        format: 'modern',
        text: '',
      });
      loadedSlugRef.current = newDeck.slug;
      setLoadedDeckSlug(newDeck.slug);
      setCurrentDeckName(newDeck.name);
      setCurrentFormat(newDeck.format);
      setDeckText(newDeck.text);
      void navigate(`/decks/${newDeck.slug}`);
      await refreshDeckList();
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : 'Failed to create deck';
      alert(msg);
    } finally {
      setPendingAction(null);
    }
  };

  const handleSaveDeck = async () => {
    if (!slug || pendingAction) {
      return;
    }
    setPendingAction('save');
    setSaveMessage(null);
    try {
      const saved = await saveDeck(slug, {
        name: currentDeckName.trim() || 'Untitled Deck',
        format: currentFormat,
        text: deckText,
      });
      setSaveMessage('Saved');
      setTimeout(() => {
        setSaveMessage(null);
      }, 2000);
      await refreshDeckList();
      if (saved.slug !== slug) {
        loadedSlugRef.current = saved.slug;
        setLoadedDeckSlug(saved.slug);
        void navigate(`/decks/${saved.slug}`, { replace: true });
      }
    } catch (err: unknown) {
      const msg = err instanceof Error ? err.message : 'Failed to save deck';
      alert(msg);
    } finally {
      setPendingAction(null);
    }
  };

  const handleDuplicateDeck = async () => {
    if (!slug || pendingAction) {
      return;
    }
    setPendingAction('duplicate');
    try {
      const duplicated = await duplicateDeck(slug);
      loadedSlugRef.current = duplicated.slug;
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

  const handleSelectLine = (problem: ValidationProblem) => {
    if (problem.lineNumber === null || !textareaRef.current) {
      return;
    }
    const lineNum = problem.lineNumber;
    const lines = deckText.split('\n');
    let start = 0;
    for (let i = 0; i < lineNum - 1 && i < lines.length; i++) {
      const l = lines[i];
      start += (l ? l.length : 0) + 1;
    }
    const currentLine = lines[lineNum - 1];
    const end = start + (currentLine ? currentLine.length : 0);
    textareaRef.current.focus();
    textareaRef.current.setSelectionRange(start, end);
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
      return { commander: [], deck: [], sideboard: [] };
    }
    const commander: ResolvedDeckEntry[] = [];
    const deck: ResolvedDeckEntry[] = [];
    const sideboard: ResolvedDeckEntry[] = [];

    for (const entry of validationReport.entries) {
      if (entry.section === 'commander') {
        commander.push(entry);
      } else if (entry.section === 'sideboard' || entry.section === 'companion') {
        sideboard.push(entry);
      } else {
        deck.push(entry);
      }
    }

    // Largest piles first. The sort is stable, so equal quantities keep the decklist order.
    const byQuantity = (a: ResolvedDeckEntry, b: ResolvedDeckEntry) => b.quantity - a.quantity;
    return {
      commander: commander.sort(byQuantity),
      deck: deck.sort(byQuantity),
      sideboard: sideboard.sort(byQuantity),
    };
  }, [validationReport]);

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
                          {d.cardCount} cards -{' '}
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
              No decks saved yet. Click &quot;New deck&quot; to begin.
            </div>
          )}
        </nav>

        {/* Middle Column: Deck Editor */}
        <main className="ed">
          <div className="fields">
            <input
              type="text"
              className="inp grow"
              value={currentDeckName}
              onChange={(e) => {
                setCurrentDeckName(e.target.value);
              }}
              placeholder="Deck name"
              aria-label="Deck name"
            />

            <select
              className="inp"
              value={currentFormat}
              onChange={(e) => {
                setCurrentFormat(e.target.value as FormatKey);
              }}
              aria-label="Format selection"
            >
              {ALL_FORMATS.map((fmt) => (
                <option key={fmt} value={fmt}>
                  {FORMAT_LABELS[fmt]}
                </option>
              ))}
            </select>

            <button
              type="button"
              className="btn2 pri"
              onClick={() => {
                void handleSaveDeck();
              }}
              disabled={pendingAction !== null || !slug}
              aria-label="Save deck"
              aria-busy={pendingAction === 'save'}
            >
              {pendingAction === 'save' ? (
                <>
                  <Spinner />
                  Saving
                </>
              ) : (
                (saveMessage ?? 'Save')
              )}
            </button>

            <button
              type="button"
              className="btn2"
              onClick={() => {
                void handleDuplicateDeck();
              }}
              disabled={pendingAction !== null || !slug}
              aria-label="Duplicate deck"
              aria-busy={pendingAction === 'duplicate'}
            >
              {pendingAction === 'duplicate' ? (
                <>
                  <Spinner />
                  Duplicating
                </>
              ) : (
                'Duplicate'
              )}
            </button>

            <button
              type="button"
              className="btn2 quiet danger"
              onClick={() => {
                void handleDeleteDeck();
              }}
              disabled={pendingAction !== null || !slug}
              aria-label="Delete deck"
              aria-busy={pendingAction === 'delete'}
            >
              {pendingAction === 'delete' ? (
                <>
                  <Spinner />
                  Deleting
                </>
              ) : (
                'Delete'
              )}
            </button>
          </div>

          <div className="two">
            <div>
              <p className="lab" style={{ marginBottom: '6px' }}>
                Decklist
              </p>
              <textarea
                ref={textareaRef}
                className="paste-textarea"
                value={deckText}
                onChange={(e) => {
                  setDeckText(e.target.value);
                }}
                placeholder="Paste decklist here (e.g. 4 Card name)&#10;Sideboard&#10;2 Card name"
                aria-label="Decklist input"
                spellCheck={false}
              />
            </div>

            <div>
              <p className="lab" style={{ marginBottom: '6px' }}>
                Validation - {FORMAT_LABELS[currentFormat]}
                {isReportStale && <Spinner />}
              </p>
              <div
                className={isReportStale ? 'rep stale' : 'rep'}
                role="region"
                aria-label="Deck validation report"
                aria-busy={isReportStale}
              >
                {validationReport && (
                  <>
                    <div
                      className={
                        validationReport.problems.length > 0 ? 'sum has-problems' : 'sum legal'
                      }
                    >
                      {validationReport.problems.length > 0
                        ? `${validationReport.problems.length.toString()} ${
                            validationReport.problems.length === 1 ? 'problem' : 'problems'
                          }`
                        : 'Deck is legal'}
                    </div>

                    <div style={{ display: 'flex', flexDirection: 'column', gap: '6px' }}>
                      {validationReport.problems.map((prob, idx) => (
                        <div
                          key={idx}
                          className="iss"
                          onClick={() => {
                            handleSelectLine(prob);
                          }}
                        >
                          <button
                            type="button"
                            className="iss-target"
                            aria-label={`Select ${prob.target} in the decklist`}
                            onClick={(e) => {
                              e.stopPropagation();
                              handleSelectLine(prob);
                            }}
                          >
                            {prob.target}
                          </button>
                          <div className="iss-msg">
                            <span>{prob.message}</span>
                            {prob.isUnknown && prob.unknownName && (
                              <button
                                type="button"
                                className="action-link"
                                disabled={lookupName !== null}
                                aria-busy={lookupName === prob.unknownName}
                                onClick={(e) => {
                                  e.stopPropagation();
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
                          </div>
                        </div>
                      ))}
                    </div>

                    <div className="tot">
                      <span>
                        Deck <b>{validationReport.totals.deckCount}</b>
                      </span>
                      <span>
                        Sideboard <b>{validationReport.totals.sideboardCount}</b>
                      </span>
                      {validationReport.totals.commanderCount > 0 && (
                        <span>
                          Commander <b>{validationReport.totals.commanderCount}</b>
                        </span>
                      )}
                      <span>
                        Unknown <b>{validationReport.totals.unknownCount}</b>
                      </span>
                      <span>
                        Illegal <b>{validationReport.totals.illegalCount}</b>
                      </span>
                      <span>
                        Not implemented{' '}
                        <b>
                          {validationReport.totals.notImplementedDistinct} of{' '}
                          {validationReport.totals.totalDistinctCards}
                        </b>
                      </span>
                    </div>
                  </>
                )}
              </div>
            </div>
          </div>

          {/* Card Grid Sections */}
          <div className={isReportStale && !showPlaceholderGrid ? 'grid-area stale' : 'grid-area'}>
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
              <p className="lab" style={{ marginBottom: '8px' }}>
                Deck - {groupedEntries.deck.reduce((acc, c) => acc + c.quantity, 0)} cards
              </p>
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

/** The most copies a tile draws. A pile with more copies shows its count in a corner. */
const MAX_STACKED_COPIES = 4;
/** How far each copy behind the front card shows above it, in pixels. */
const STACK_STEP_PX = 13;

function CardTile({ entry, isSelected, onSelect }: CardTileProps) {
  const name = entry.resolvedName ?? entry.typedName;
  const layers = Math.max(1, Math.min(entry.quantity, MAX_STACKED_COPIES));
  const isIllegal = entry.flags.some((f) => f.toLowerCase() === 'illegal');
  const isUnknown = entry.flags.some((f) => f.toLowerCase() === 'unknown');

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
      <div
        className="stack"
        style={{ paddingTop: `${((layers - 1) * STACK_STEP_PX).toString()}px` }}
      >
        {Array.from({ length: layers - 1 }, (_, i) =>
          entry.printingId ? (
            <div
              key={i}
              className="stack-back"
              style={{ top: `${(i * STACK_STEP_PX).toString()}px` }}
            >
              <CardImage src={cardImageUrl(entry.printingId, 0, 'grid')} alt="" ariaHidden />
            </div>
          ) : (
            <div
              key={i}
              className="ph stack-back"
              style={{ top: `${(i * STACK_STEP_PX).toString()}px` }}
              aria-hidden="true"
            />
          ),
        )}
        <div className="stack-front">
          {entry.printingId ? (
            <CardImage src={cardImageUrl(entry.printingId, 0, 'grid')} alt={name} />
          ) : (
            <div className="ph">{entry.typedName}</div>
          )}
          {entry.quantity > MAX_STACKED_COPIES && (
            <span className="stack-count" aria-hidden="true">
              {entry.quantity}
            </span>
          )}
        </div>
      </div>

      <div className="capn">
        <div className="flags">
          {isUnknown && <span className="flag bad">Unknown</span>}
          {isIllegal && <span className="flag bad">Illegal</span>}
          <span className="flag">Not impl.</span>
        </div>
      </div>
    </div>
  );
}

/** The deck text and format that a validation report belongs to. */
function validationInputKey(text: string, format: FormatKey): string {
  return `${format}\n${text}`;
}
