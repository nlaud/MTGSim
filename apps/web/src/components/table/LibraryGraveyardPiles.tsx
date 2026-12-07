import { useState } from 'react';
import type { MouseEvent } from 'react';
import { cardImageUrl } from '../../api';
import type { CardDetail } from '../../generated/CardDetail';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import type { Qty } from '../../generated/Qty';
import { formatQty, sumQty } from '../cardStackUtils';
import { getGroupCardInfo, zoomUrls } from './types';

interface LibraryGraveyardPilesProps {
  seatName: string;
  libraryCount: Qty;
  /** The revealed top card of the library, when an effect reveals it (rule 401.5). */
  libraryTop?: GroupView | Group | null | undefined;
  graveyard: (GroupView | Group)[];
  cardCache: Record<string, CardDetail>;
  onHoverCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
}

export function LibraryGraveyardPiles({
  seatName,
  libraryCount,
  libraryTop,
  graveyard,
  cardCache,
  onHoverCard,
  onLeaveCard,
  onContextMenuCard,
}: LibraryGraveyardPilesProps) {
  const [gyOpen, setGyOpen] = useState(false);
  const [gyPos, setGyPos] = useState<{ right: number; top: number }>({ right: 0, top: 0 });

  // The list floats at the left of the pile, kept inside the window.
  const toggleGy = (pile: HTMLElement) => {
    const rect = pile.getBoundingClientRect();
    setGyPos({
      right: window.innerWidth - rect.left + 10,
      top: Math.max(8, Math.min(rect.top, window.innerHeight - 260)),
    });
    setGyOpen((open) => !open);
  };

  // The first group of a graveyard is its top card.
  const topGroup = graveyard.length > 0 ? graveyard[0] : null;
  const topInfo = topGroup ? getGroupCardInfo(topGroup, cardCache) : null;
  const topZoomSrcs = topInfo ? zoomUrls(topInfo) : [];
  const topDisplayUrl = topZoomSrcs[0] ?? null;
  const topGridUrl = topInfo?.printingId ? cardImageUrl(topInfo.printingId, 0, 'grid') : null;

  const libTopInfo = libraryTop ? getGroupCardInfo(libraryTop, cardCache) : null;
  const libTopZoom = libTopInfo ? zoomUrls(libTopInfo) : [];
  const libTopGridUrl = libTopInfo?.printingId
    ? cardImageUrl(libTopInfo.printingId, 0, 'grid')
    : null;

  const totalGyCount = sumQty(graveyard);
  const gyHasCards = totalGyCount !== '0';

  const handleTopMouseEnter = (e: MouseEvent<HTMLDivElement>) => {
    if (topZoomSrcs.length > 0 && onHoverCard) {
      onHoverCard(topZoomSrcs, e.currentTarget.getBoundingClientRect());
    }
  };

  const handleTopContextMenu = (e: MouseEvent<HTMLDivElement>) => {
    e.preventDefault();
    if (topZoomSrcs.length > 0 && onContextMenuCard) {
      onContextMenuCard(topZoomSrcs, e.currentTarget.getBoundingClientRect());
    }
  };

  return (
    <div className="zones">
      {/* Library Pile */}
      <div
        className="zone library-zone"
        title={`${seatName}'s library: ${formatQty(libraryCount)} cards`}
        aria-label={`${seatName}'s library, ${formatQty(libraryCount)} cards`}
      >
        {libTopInfo ? (
          <div
            className="pile revealed-top"
            data-zoom={libTopZoom[0] ?? undefined}
            aria-label={`Top of ${seatName}'s library, revealed: ${libTopInfo.name}`}
            onMouseEnter={(e) => {
              if (libTopZoom.length > 0 && onHoverCard) {
                onHoverCard(libTopZoom, e.currentTarget.getBoundingClientRect());
              }
            }}
            onMouseLeave={onLeaveCard}
            onContextMenu={(e) => {
              e.preventDefault();
              if (libTopZoom.length > 0 && onContextMenuCard) {
                onContextMenuCard(libTopZoom, e.currentTarget.getBoundingClientRect());
              }
            }}
          >
            <i aria-hidden="true" />
            {libTopGridUrl ? (
              <img src={libTopGridUrl} alt={`Top of library: ${libTopInfo.name}`} />
            ) : (
              <div className="art-ph">{libTopInfo.name}</div>
            )}
          </div>
        ) : (
          <div className="pile">
            <i aria-hidden="true" />
            <div className="back" aria-hidden="true" />
          </div>
        )}
        <span>Library {formatQty(libraryCount)}</span>
      </div>

      {/* Graveyard Pile */}
      <div
        className="zone graveyard-zone"
        data-zoom={topDisplayUrl ?? undefined}
        title={`${seatName}'s graveyard: ${formatQty(totalGyCount)} cards. Click to see all.`}
      >
        <div
          className={gyHasCards ? 'pile' : 'pile empty-pile'}
          onClick={(e) => {
            if (gyHasCards) {
              toggleGy(e.currentTarget);
            }
          }}
          onMouseEnter={handleTopMouseEnter}
          onMouseLeave={onLeaveCard}
          onContextMenu={handleTopContextMenu}
          role={gyHasCards ? 'button' : undefined}
          tabIndex={gyHasCards ? 0 : undefined}
          onKeyDown={(e) => {
            if (gyHasCards && (e.key === 'Enter' || e.key === ' ')) {
              e.preventDefault();
              toggleGy(e.currentTarget);
            }
          }}
          aria-expanded={gyHasCards ? gyOpen : undefined}
          aria-label={`${seatName}'s graveyard, ${formatQty(totalGyCount)} cards.`}
        >
          {!gyHasCards ? (
            <div className="empty-slot" aria-hidden="true" />
          ) : (
            <>
              <i aria-hidden="true" />
              {topGridUrl ? (
                <img src={topGridUrl} alt={`Top of graveyard: ${topInfo?.name ?? 'card'}`} />
              ) : (
                <div className="art-ph">{topInfo?.name ?? '...'}</div>
              )}
            </>
          )}
        </div>
        <span>Graveyard {formatQty(totalGyCount)}</span>

        {/* Graveyard List Popup */}
        {gyOpen && (
          <div
            className="gy-list"
            role="dialog"
            aria-label={`${seatName}'s graveyard list`}
            style={{ right: `${gyPos.right.toString()}px`, top: `${gyPos.top.toString()}px` }}
          >
            <div className="gy-list-head">
              <h4>{seatName}&apos;s graveyard</h4>
              <button
                type="button"
                className="gy-close"
                onClick={() => {
                  setGyOpen(false);
                }}
                aria-label="Close graveyard list"
              >
                &times;
              </button>
            </div>
            {graveyard.length === 0 ? (
              <div className="gy-empty">Empty</div>
            ) : (
              <ol className="gy-items">
                {graveyard.map((g, idx) => {
                  const card = getGroupCardInfo(g, cardCache);
                  const zoomSrcs = zoomUrls(card);
                  const display = zoomSrcs[0] ?? null;
                  return (
                    <li
                      key={g.id.toString() || idx}
                      className="gy-item"
                      data-zoom={display ?? undefined}
                      onMouseEnter={(e) => {
                        if (zoomSrcs.length > 0 && onHoverCard) {
                          onHoverCard(zoomSrcs, e.currentTarget.getBoundingClientRect());
                        }
                      }}
                      onMouseLeave={onLeaveCard}
                      onContextMenu={(e) => {
                        e.preventDefault();
                        if (zoomSrcs.length > 0 && onContextMenuCard) {
                          onContextMenuCard(zoomSrcs, e.currentTarget.getBoundingClientRect());
                        }
                      }}
                    >
                      <span className="gy-item-name">
                        {idx + 1}. {card.name} {idx === 0 ? '(top)' : ''}
                        {g.qty !== '1' && ` (x${formatQty(g.qty)})`}
                      </span>
                    </li>
                  );
                })}
              </ol>
            )}
          </div>
        )}
      </div>
    </div>
  );
}
