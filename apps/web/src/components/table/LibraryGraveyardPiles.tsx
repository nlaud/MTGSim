import { useState } from 'react';
import type { MouseEvent } from 'react';
import { cardImageUrl } from '../../api';
import type { CardDetail } from '../../generated/CardDetail';
import type { CounterKind } from '../../generated/CounterKind';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import type { Qty } from '../../generated/Qty';
import { formatQty, sumQty, formatCards } from '../cardStackUtils';
import { counterName } from './abilitySummary';
import { getGroupCardInfo, zoomUrls } from './types';

interface LibraryGraveyardPilesProps {
  seatName: string;
  libraryCount: Qty;
  libraryShuffles?: number | undefined;
  libraryTop?: GroupView | Group | null | undefined;
  graveyard: (GroupView | Group)[];
  exile?: (GroupView | Group)[] | undefined;
  cardCache: Record<string, CardDetail>;
  onHoverCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
}

type PileKind = 'graveyard' | 'exile';

function isHiddenFaceDown(group: GroupView | Group): boolean {
  return group.state.faceDown && group.state.kind === null;
}

function pileNote(
  top: boolean,
  faceDown: boolean,
  counters: GroupView['state']['counters'],
): string {
  const notes = [
    top ? 'top' : null,
    faceDown ? 'face down' : null,
    ...Object.entries(counters).map(([kind, count]) =>
      count === undefined
        ? null
        : `${formatQty(count)} ${counterName(kind as CounterKind)} ${count === '1' ? 'counter' : 'counters'}`,
    ),
  ].filter(Boolean);
  return notes.length > 0 ? ` (${notes.join(', ')})` : '';
}

function popoverStyle(pile: HTMLElement): { left: number; top: number } {
  const rect = pile.getBoundingClientRect();
  const width = 210;
  const maxHeight = 250;
  const preferLeft = rect.left - width - 10;
  const left =
    preferLeft >= 8 ? preferLeft : Math.min(rect.right + 10, window.innerWidth - width - 8);
  return {
    left: Math.max(8, left),
    top: Math.max(8, Math.min(rect.top, window.innerHeight - maxHeight - 8)),
  };
}

interface CardPileProps {
  kind: PileKind;
  seatName: string;
  groups: (GroupView | Group)[];
  open: boolean;
  listPos: { left: number; top: number };
  cardCache: Record<string, CardDetail>;
  onToggle: (pile: HTMLElement) => void;
  onClose: () => void;
  onHoverCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: ((displayUrls: string[], targetRect: DOMRect | null) => void) | undefined;
}

function CardPile({
  kind,
  seatName,
  groups,
  open,
  listPos,
  cardCache,
  onToggle,
  onClose,
  onHoverCard,
  onLeaveCard,
  onContextMenuCard,
}: CardPileProps) {
  const label = kind === 'graveyard' ? 'Graveyard' : 'Exile';
  const zoneName = kind === 'graveyard' ? 'graveyard' : 'exile';
  const total = sumQty(groups);
  const hasCards = total !== '0';
  const topGroup = groups.length > 0 ? groups[0] : null;
  const topHidden = topGroup ? isHiddenFaceDown(topGroup) : false;
  const topInfo = topGroup && !topHidden ? getGroupCardInfo(topGroup, cardCache) : null;
  const topZoomSrcs = topInfo ? zoomUrls(topInfo) : [];
  const topGridUrl = topInfo?.printingId ? cardImageUrl(topInfo.printingId, 0, 'grid') : null;

  const showZoom = (srcs: string[], e: MouseEvent<HTMLElement>) => {
    if (srcs.length > 0 && onHoverCard) {
      onHoverCard(srcs, e.currentTarget.getBoundingClientRect());
    }
  };
  const showContextZoom = (srcs: string[], e: MouseEvent<HTMLElement>) => {
    e.preventDefault();
    if (srcs.length > 0 && onContextMenuCard) {
      onContextMenuCard(srcs, e.currentTarget.getBoundingClientRect());
    }
  };

  return (
    <div
      className={`zone ${kind}-zone`}
      data-zoom={topZoomSrcs[0] ?? undefined}
      title={`${seatName}'s ${zoneName}: ${formatCards(total)}. Click to see all.`}
    >
      <div
        className={hasCards ? 'pile' : 'pile empty-pile'}
        onClick={(e) => {
          if (hasCards) {
            onToggle(e.currentTarget);
          }
        }}
        onMouseEnter={(e) => {
          showZoom(topZoomSrcs, e);
        }}
        onMouseLeave={onLeaveCard}
        onContextMenu={(e) => {
          showContextZoom(topZoomSrcs, e);
        }}
        role={hasCards ? 'button' : undefined}
        tabIndex={hasCards ? 0 : undefined}
        onKeyDown={(e) => {
          if (hasCards && (e.key === 'Enter' || e.key === ' ')) {
            e.preventDefault();
            onToggle(e.currentTarget);
          }
        }}
        aria-expanded={hasCards ? open : undefined}
        aria-label={
          topHidden
            ? `${seatName}'s ${zoneName}, ${formatCards(total)}. Top card is face down.`
            : `${seatName}'s ${zoneName}, ${formatCards(total)}.`
        }
      >
        {!hasCards ? (
          <div className="empty-slot" aria-hidden="true" />
        ) : (
          <>
            <i aria-hidden="true" />
            {topHidden ? (
              <div className="back" aria-hidden="true" />
            ) : topGridUrl ? (
              <img src={topGridUrl} alt={`Top of ${zoneName}: ${topInfo?.name ?? 'card'}`} />
            ) : (
              <div className="art-ph">{topInfo?.name ?? '...'}</div>
            )}
          </>
        )}
      </div>
      <span>
        <span className="zone-word" data-short={kind === 'graveyard' ? 'GY' : undefined}>
          {label}
        </span>{' '}
        {formatQty(total)}
      </span>

      {open && (
        <div
          className={`gy-list ${kind}-list`}
          role="dialog"
          aria-label={`${seatName}'s ${zoneName} list`}
          style={{ left: `${listPos.left.toString()}px`, top: `${listPos.top.toString()}px` }}
        >
          <div className="gy-list-head">
            <h4>
              {seatName}&apos;s {zoneName}
            </h4>
            <button
              type="button"
              className="gy-close"
              onClick={onClose}
              aria-label={`Close ${zoneName} list`}
            >
              &times;
            </button>
          </div>
          {groups.length === 0 ? (
            <div className="gy-empty">Empty</div>
          ) : (
            <ol className="gy-items">
              {groups.map((g, idx) => {
                const hidden = isHiddenFaceDown(g);
                const card = hidden ? null : getGroupCardInfo(g, cardCache);
                const zoomSrcs = card ? zoomUrls(card) : [];
                return (
                  <li
                    key={g.id.toString() || idx}
                    className={hidden ? 'gy-item gy-item-facedown' : 'gy-item'}
                    data-zoom={zoomSrcs[0] ?? undefined}
                    onMouseEnter={(e) => {
                      showZoom(zoomSrcs, e);
                    }}
                    onMouseLeave={onLeaveCard}
                    onContextMenu={(e) => {
                      showContextZoom(zoomSrcs, e);
                    }}
                  >
                    <span className="gy-item-name">
                      {idx + 1}. {hidden ? 'Face-down card' : (card?.name ?? 'Card')}
                      {pileNote(idx === 0, !hidden && g.state.faceDown, g.state.counters)}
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
  );
}

function ShuffledCards({ shuffles }: { shuffles: number }) {
  const [seen] = useState(shuffles);
  if (shuffles === seen) return null;
  return (
    <div key={shuffles} className="shuffled-cards" aria-hidden="true">
      <div className="back" />
      <div className="back" />
      <div className="back" />
    </div>
  );
}

export function LibraryGraveyardPiles({
  seatName,
  libraryCount,
  libraryShuffles = 0,
  libraryTop,
  graveyard,
  exile = [],
  cardCache,
  onHoverCard,
  onLeaveCard,
  onContextMenuCard,
}: LibraryGraveyardPilesProps) {
  const [openPile, setOpenPile] = useState<PileKind | null>(null);
  const [listPos, setListPos] = useState<{ left: number; top: number }>({ left: 8, top: 8 });

  const togglePile = (which: PileKind, pile: HTMLElement) => {
    setListPos(popoverStyle(pile));
    setOpenPile((cur) => (cur === which ? null : which));
  };
  const closePile = () => {
    setOpenPile(null);
  };

  const libTopInfo = libraryTop ? getGroupCardInfo(libraryTop, cardCache) : null;
  const libTopZoom = libTopInfo ? zoomUrls(libTopInfo) : [];
  const libTopGridUrl = libTopInfo?.printingId
    ? cardImageUrl(libTopInfo.printingId, 0, 'grid')
    : null;

  const pileProps = {
    seatName,
    listPos,
    cardCache,
    onClose: closePile,
    onHoverCard,
    onLeaveCard,
    onContextMenuCard,
  };

  return (
    <div className="zones">
      <div
        className="zone library-zone"
        title={`${seatName}'s library: ${formatCards(libraryCount)}`}
        aria-label={`${seatName}'s library, ${formatCards(libraryCount)}`}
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
        <ShuffledCards shuffles={libraryShuffles} />
        <span>
          <span className="zone-word" data-short="Lib">
            Library
          </span>{' '}
          {formatQty(libraryCount)}
        </span>
      </div>

      <CardPile
        kind="graveyard"
        groups={graveyard}
        open={openPile === 'graveyard'}
        onToggle={(pile) => {
          togglePile('graveyard', pile);
        }}
        {...pileProps}
      />
      <CardPile
        kind="exile"
        groups={[...exile].reverse()}
        open={openPile === 'exile'}
        onToggle={(pile) => {
          togglePile('exile', pile);
        }}
        {...pileProps}
      />
    </div>
  );
}
