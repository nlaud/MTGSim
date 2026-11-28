import { useEffect, useLayoutEffect, useState } from 'react';
import type { CSSProperties } from 'react';
import type { ZoomState } from './types';

interface CardZoomProps {
  zoomState: ZoomState | null;
  fieldRef: React.RefObject<HTMLDivElement | null>;
  onDismiss: () => void;
}

/** The gap between the zoom and the piles or card it sits beside. */
const GAP_PX = 8;
/** A card is 672 by 936, so its width is this part of its height. */
const CARD_RATIO = 672 / 936;
const MAX_ZOOM_WIDTH_PX = 260;

/**
 * A large copy of the card under the pointer.
 * It sits just to the left of the library and graveyard piles of the seat that holds the card.
 * When that spot would cover the card being looked at, it moves just to the left of that card.
 * It never goes under the hand: a card in the hand shows in the middle of the battlefield
 * above the open hand, and any other card stays above the folded hand.
 */
export function CardZoom({ zoomState, fieldRef, onDismiss }: CardZoomProps) {
  const [style, setStyle] = useState<CSSProperties | null>(null);
  // The spot depends on the size of the window, so a resize places the zoom again.
  const [resizeTick, setResizeTick] = useState(0);

  useEffect(() => {
    const onResize = () => {
      setResizeTick((n) => n + 1);
    };
    window.addEventListener('resize', onResize);
    return () => {
      window.removeEventListener('resize', onResize);
    };
  }, []);
  const pinned = zoomState?.pinned ?? false;

  useLayoutEffect(() => {
    const field = fieldRef.current;
    if (!zoomState || !field) {
      setStyle(null);
      return;
    }
    const fieldRect = field.getBoundingClientRect();
    const zones = field.querySelector(`[data-seat="${zoomState.seat.toString()}"] .zones`);
    const zonesRect = zones?.getBoundingClientRect();
    // The part of the field the hand leaves free. Its size comes from the layout, so a hand
    // that is still opening counts as open.
    const hand = field.querySelector<HTMLElement>('.hand-wrapper');
    const target = zoomState.targetRect;
    const handHeight = hand?.offsetHeight ?? 0;
    const fromHand = zoomState.fromHand === true;
    const folded = parseFloat(getComputedStyle(field).paddingBottom) || 0;
    const freeBottom = fieldRect.bottom - (fromHand ? handHeight : folded);
    const free = freeBottom - fieldRect.top;
    // Both faces of a double-faced card sit side by side, so they may use more of the width.
    const faces = Math.max(1, zoomState.srcs.length);
    const widthCap = faces > 1 ? fieldRect.width * 0.6 : fieldRect.width * 0.4 * CARD_RATIO;
    const height = Math.min(
      free - 2 * GAP_PX,
      MAX_ZOOM_WIDTH_PX / CARD_RATIO,
      (widthCap - (faces - 1) * GAP_PX) / faces / CARD_RATIO,
    );
    const width = faces * height * CARD_RATIO + (faces - 1) * GAP_PX;

    // Default spot: just left of the piles, centered on the seat. A card from the hand shows
    // in the middle of the battlefield above the hand.
    let left = (zonesRect ? zonesRect.left : fieldRect.right) - GAP_PX - width;
    const centerY =
      zonesRect && !fromHand ? zonesRect.top + zonesRect.height / 2 : fieldRect.top + free / 2;
    let top = centerY - height / 2;
    top = Math.max(fieldRect.top + GAP_PX, Math.min(top, freeBottom - GAP_PX - height));

    // Slide left of the target card when the default spot would cover it.
    if (target && !fromHand) {
      const overlapsX = left < target.right && left + width > target.left;
      const overlapsY = top < target.bottom && top + height > target.top;
      if (overlapsX && overlapsY) {
        left = target.left - GAP_PX - width;
      }
    }
    const maxAllowedLeft = Math.min(
      (zonesRect ? zonesRect.left : fieldRect.right) - GAP_PX - width,
      fieldRect.right - GAP_PX - width,
    );
    left = Math.min(left, maxAllowedLeft);
    left = Math.max(fieldRect.left + GAP_PX, left);

    setStyle({
      left: `${(left - fieldRect.left).toString()}px`,
      top: `${(top - fieldRect.top).toString()}px`,
      width: `${width.toString()}px`,
      height: `${height.toString()}px`,
    });
  }, [zoomState, fieldRef, resizeTick]);

  useLayoutEffect(() => {
    if (!pinned) {
      return;
    }
    const handleClickOutside = () => {
      onDismiss();
    };
    // A click anywhere closes a pinned zoom. The click that pinned it has already finished.
    window.addEventListener('click', handleClickOutside);
    return () => {
      window.removeEventListener('click', handleClickOutside);
    };
  }, [pinned, onDismiss]);

  if (!zoomState || (zoomState.srcs.length === 0 && zoomState.notes.length === 0) || !style) {
    return null;
  }

  return (
    <div className="zoom-wrap" style={style} data-seat={zoomState.seat}>
      {zoomState.srcs.map((src, index) => (
        <img
          key={src}
          className={index === 0 ? 'zoom show' : 'zoom show zoom-other-face'}
          src={src}
          alt={
            zoomState.srcs.length > 1
              ? index === 0
                ? 'Card zoom'
                : 'Card zoom, other face'
              : 'Card zoom'
          }
        />
      ))}
      {zoomState.notes.length > 0 && (
        <ul className="zoom-notes" aria-label="In effect">
          {zoomState.notes.map((note) => (
            <li key={note}>{note}</li>
          ))}
        </ul>
      )}
    </div>
  );
}
