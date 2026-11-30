import { useState } from 'react';
import { cardImageUrl } from '../api';
import { CardImage } from './CardImage';
import { TWO_SIDED_LAYOUTS } from './table/types';
import type { CardDetail } from '../generated/CardDetail';
import type { FormatKey } from '../generated/FormatKey';
import type { ResolvedDeckEntry } from '../generated/ResolvedDeckEntry';

function TurnOverIcon() {
  return (
    <svg
      viewBox="0 0 24 24"
      width="18"
      height="18"
      fill="none"
      stroke="currentColor"
      strokeWidth="2"
      strokeLinecap="round"
      strokeLinejoin="round"
      aria-hidden="true"
    >
      <path d="M3 12a9 9 0 0 1 15.5-6.2L21 8" />
      <path d="M21 3v5h-5" />
      <path d="M21 12a9 9 0 0 1-15.5 6.2L3 16" />
      <path d="M3 21v-5h5" />
    </svg>
  );
}

interface CardViewerProps {
  entry: ResolvedDeckEntry | null;
  cardDetail: CardDetail | null;
  currentFormat: FormatKey;
  isLoading: boolean;
}

export function CardViewer({ entry, cardDetail, currentFormat, isLoading }: CardViewerProps) {
  const [faceIndex, setFaceIndex] = useState<number>(0);
  const [showRulings, setShowRulings] = useState<boolean>(false);
  const [showAllFormats, setShowAllFormats] = useState<boolean>(false);

  if (!entry) {
    return (
      <aside className="view" aria-label="Card details inspector">
        <p className="muted" style={{ margin: 'auto 0', textAlign: 'center' }}>
          Select a card to view its details.
        </p>
      </aside>
    );
  }

  const hasMultipleFaces = entry.faceCount > 1;
  const isTwoSided =
    hasMultipleFaces && cardDetail !== null && TWO_SIDED_LAYOUTS.has(cardDetail.layout);
  const printingId = entry.printingId;

  // Only a two-sided card shows one face at a time. Other multi-face cards show the full name.
  const activeFace = isTwoSided ? (cardDetail.faces[faceIndex] ?? null) : null;
  const otherFaceName = isTwoSided ? cardDetail.faces[faceIndex === 0 ? 1 : 0]?.name : undefined;

  const displayName = activeFace
    ? activeFace.name
    : (cardDetail?.name ?? entry.resolvedName ?? entry.typedName);
  const displayManaCost = activeFace ? activeFace.manaCost : (cardDetail?.manaCost ?? '');
  const displayTypeLine = activeFace ? activeFace.typeLine : (cardDetail?.typeLine ?? '');
  const displayOracleText = activeFace ? activeFace.oracleText : (cardDetail?.oracleText ?? '');

  const formatLegality = cardDetail?.legalities[currentFormat] ?? 'unknown';

  let supportLabel = 'Not implemented';
  let supportReason = 'The rules engine does not exist yet.';
  if (entry.supportStatus.status === 'implemented') {
    supportLabel = 'Implemented';
    supportReason = '';
  } else if (entry.supportStatus.status === 'partial') {
    supportLabel = 'Partially implemented';
    supportReason = entry.supportStatus.reason;
  } else {
    supportLabel = 'Not implemented';
    supportReason = entry.supportStatus.reason;
  }

  const handleTurnOver = () => {
    setFaceIndex((prev) => (prev === 0 ? 1 : 0));
  };

  return (
    <aside className="view" aria-label={`Details for ${displayName}`}>
      {printingId ? (
        <div className={isTwoSided ? 'viewer-card two-sided' : 'viewer-card'}>
          <div className={faceIndex === 1 ? 'viewer-flipper flipped' : 'viewer-flipper'}>
            <CardImage
              src={cardImageUrl(printingId, 0, 'display')}
              alt={faceIndex === 0 ? `${displayName}, large view` : ''}
              ariaHidden={faceIndex !== 0}
              className="viewer-face front"
              priority
            />
            {isTwoSided && (
              <CardImage
                src={cardImageUrl(printingId, 1, 'display')}
                alt={faceIndex === 1 ? `${displayName}, large view` : ''}
                ariaHidden={faceIndex !== 1}
                className="viewer-face back"
                priority
              />
            )}
          </div>
          {isTwoSided && (
            <button
              type="button"
              className={faceIndex === 1 ? 'flip-btn flipped' : 'flip-btn'}
              onClick={handleTurnOver}
              aria-label={`Turn over to ${otherFaceName ?? 'the other face'}`}
              title="Turn over"
            >
              <TurnOverIcon />
            </button>
          )}
        </div>
      ) : (
        <div className="ph-view">
          <div>
            <b>{entry.typedName}</b>
            <div className="muted" style={{ marginTop: '8px' }}>
              Card not in database
            </div>
          </div>
        </div>
      )}

      <div className="view-header">
        <h5 className="view-name">{displayName}</h5>
        {displayManaCost && <span className="view-cost">{displayManaCost}</span>}
      </div>

      {displayTypeLine && <div className="view-type-line">{displayTypeLine}</div>}

      {hasMultipleFaces && cardDetail?.faces && cardDetail.faces.length > 0 ? (
        <div style={{ display: 'flex', flexDirection: 'column', gap: '8px' }}>
          {cardDetail.faces.map((f, idx) => (
            <div
              key={f.faceIndex}
              className={idx === faceIndex ? 'face-block active' : 'face-block'}
            >
              <div style={{ fontWeight: 600, fontSize: '11px', color: 'var(--t-muted)' }}>
                Face {idx + 1}: {f.name} {f.manaCost}
              </div>
              <div className="oracle-text">{f.oracleText || '(No Oracle text)'}</div>
            </div>
          ))}
        </div>
      ) : (
        <div className="oracle-text">
          {displayOracleText || (isLoading ? 'Loading...' : '(No Oracle text)')}
        </div>
      )}

      <div className="kv">
        <span className="muted" style={{ textTransform: 'capitalize' }}>
          {currentFormat}
        </span>
        <span style={{ textTransform: 'capitalize' }}>{formatLegality.replace('_', ' ')}</span>
      </div>

      <div className="kv">
        <span className="muted">Support</span>
        {entry.supportStatus.status === 'unimplemented' && (
          <span className="flag">{supportLabel}</span>
        )}
        {entry.supportStatus.status === 'partial' && (
          <span className="flag warn">{supportLabel}</span>
        )}
        {entry.supportStatus.status === 'implemented' && (
          <span className="flag ok">{supportLabel}</span>
        )}
      </div>
      {supportReason && (
        <div className="why-line" style={{ marginTop: '4px', fontSize: '11px', lineHeight: 1.4 }}>
          <span className="muted" style={{ fontWeight: 600 }}>
            Why:{' '}
          </span>
          <span>{supportReason}</span>
        </div>
      )}

      <div className="kv">
        <span className="muted">Rulings</span>
        <button
          type="button"
          className="toggle-link"
          aria-label="Toggle rulings"
          onClick={() => {
            setShowRulings(!showRulings);
          }}
        >
          {showRulings ? 'Hide' : 'Show'}
        </button>
      </div>

      {showRulings && (
        <div className="collapsible" aria-label="Card rulings list">
          {cardDetail && cardDetail.rulings.length > 0 ? (
            cardDetail.rulings.map((r, i) => (
              <div
                key={i}
                style={{ borderBottom: '1px solid rgba(44, 53, 64, 0.4)', paddingBottom: '4px' }}
              >
                <span style={{ color: 'var(--t-muted)', fontSize: '10px' }}>{r.publishedAt}: </span>
                <span>{r.comment}</span>
              </div>
            ))
          ) : (
            <div>No rulings recorded for this card.</div>
          )}
        </div>
      )}

      <div className="kv">
        <span className="muted">All formats</span>
        <button
          type="button"
          className="toggle-link"
          aria-label="Toggle all formats"
          onClick={() => {
            setShowAllFormats(!showAllFormats);
          }}
        >
          {showAllFormats ? 'Hide' : 'Show'}
        </button>
      </div>

      {showAllFormats && cardDetail && (
        <div className="collapsible" aria-label="Format legalities list">
          {Object.entries(cardDetail.legalities).map(([fmt, leg]) => (
            <div key={fmt} className="collapsible-row">
              <span style={{ textTransform: 'capitalize' }}>{fmt}</span>
              <span style={{ textTransform: 'capitalize' }}>{leg.replace('_', ' ')}</span>
            </div>
          ))}
        </div>
      )}
    </aside>
  );
}
