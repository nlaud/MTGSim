import { useState } from 'react';
import { cardImageUrl } from '../api';
import type { CardDetail } from '../generated/CardDetail';
import type { FormatKey } from '../generated/FormatKey';
import type { ResolvedDeckEntry } from '../generated/ResolvedDeckEntry';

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
  const printingId = entry.printingId;

  // Active face info
  const activeFace = cardDetail?.faces[faceIndex] ?? null;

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
        <img
          src={cardImageUrl(printingId, faceIndex, 'display')}
          alt={`${displayName}, large view`}
          className="viewer-img"
        />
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

      {hasMultipleFaces && (
        <button
          type="button"
          className="turn-btn"
          onClick={handleTurnOver}
          aria-label="Turn over two-sided card"
        >
          Turn over (face {faceIndex + 1} of {entry.faceCount})
        </button>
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
        <span>{supportLabel}</span>
      </div>
      {supportReason && (
        <div className="muted" style={{ fontSize: '11px', lineHeight: 1.4 }}>
          {supportReason}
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
