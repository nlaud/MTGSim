import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { KeyboardEvent, PointerEvent as ReactPointerEvent } from 'react';
import { moveKey } from './handOrder';

/** How far the pointer must move before a press on a card becomes a drag. */
const DRAG_THRESHOLD_PX = 5;
/** How long the other cards take to slide into their new places. */
const SLIDE_MS = 150;
/** How far above the open hand the pointer must be for the card to count as out of it. */
const OUT_MARGIN_PX = 8;
/**
 * How long a card let go of outside the hand waits there for the game to take it. A card the
 * game does not take, such as one that asks a question first, goes back to its place.
 */
const DROPPED_MS = 500;

interface DragState {
  key: string;
  /** The order while dragging. It becomes the hand order on release. */
  draft: string[];
  /** Whether the card is out of the hand, where letting go of it plays it. */
  out: boolean;
}

interface PressState {
  key: string;
  startX: number;
  startY: number;
  /** Distance from the card's top left corner to the pointer when the press started. */
  grabX: number;
  grabY: number;
  /** The top of the open hand. Above it the card is out of the hand. */
  handTop: number;
}

interface HandDragOptions {
  /** The cards, one key per card. Null turns dragging off. */
  order: string[] | null;
  /** The player dragged the cards into a new order. Without it the cards keep their places. */
  onReorder?: ((order: string[]) => void) | undefined;
  onDragStart: () => void;
  /** The player let go of a card outside the hand: the same as a click on it. */
  onDropOut: (key: string, timeStamp: number) => void;
}

/** The top of the hand that holds `card` when it is open, also while it still opens. */
function openHandTop(card: HTMLElement): number {
  const wrapper = card.closest<HTMLElement>('.hand-wrapper');
  const dock = wrapper?.parentElement;
  return wrapper && dock ? dock.getBoundingClientRect().bottom - wrapper.offsetHeight : 0;
}

/**
 * Drag to rearrange the cards of a hand, or to play one.
 *
 * A press becomes a drag after a few pixels of movement, so a plain click still plays
 * a card. While dragging, the card follows the pointer and the other cards slide aside
 * to show where it will land. A card dragged up out of the hand is played where it is let go,
 * as in MTG Arena; the hand folds meanwhile so the table shows. Escape cancels. Alt+Left and Alt+Right move a focused card.
 *
 * The pointer is followed on the window, not through pointer capture: the live reorder
 * moves the dragged card's element, and moving an element drops its capture.
 */
export function useHandDrag({ order, onReorder, onDragStart, onDropOut }: HandDragOptions) {
  const [drag, setDragState] = useState<DragState | null>(null);
  // Window handlers outlive a render, so they read everything through refs.
  const dragRef = useRef<DragState | null>(null);
  const orderRef = useRef(order);
  const onReorderRef = useRef(onReorder);
  const onDragStartRef = useRef(onDragStart);
  const onDropOutRef = useRef(onDropOut);
  const cardRefs = useRef(new Map<string, HTMLElement>());
  const press = useRef<PressState | null>(null);
  const pointer = useRef({ x: 0, y: 0 });
  // The hand cuts off what leaves it, so a card out of the hand shows as a copy over the table.
  const ghost = useRef<HTMLElement | null>(null);
  const suppressClick = useRef(false);
  // Where each card showed on screen just before a reorder, mid-slide included.
  const firstLefts = useRef<Map<string, number> | null>(null);
  const slides = useRef(new Map<string, Animation>());
  const focusKey = useRef<string | null>(null);
  const stopListening = useRef<(() => void) | null>(null);

  /** Records where every card shows now, so the next layout can slide from there. */
  const snapshotPositions = () => {
    const lefts = new Map<string, number>();
    for (const [key, el] of cardRefs.current) {
      lefts.set(key, el.getBoundingClientRect().left);
    }
    firstLefts.current = lefts;
  };

  /** Where a card sits in the layout, ignoring any slide or drag transform. */
  const layoutLeft = (el: HTMLElement) => {
    const container = el.offsetParent;
    return container instanceof HTMLElement
      ? container.getBoundingClientRect().left - container.scrollLeft + el.offsetLeft
      : el.offsetLeft;
  };

  /** Where a card sits in the layout from top to bottom. The hand does not scroll that way. */
  const layoutTop = (el: HTMLElement) =>
    (el.offsetParent?.getBoundingClientRect().top ?? 0) + el.offsetTop;

  const removeGhost = () => {
    ghost.current?.remove();
    ghost.current = null;
  };

  /** Shows the copy of a card out of the hand at the pointer. */
  const placeGhost = (el: HTMLElement, x: number, y: number) => {
    if (!ghost.current) {
      const copy = el.cloneNode(true) as HTMLElement;
      for (const name of ['data-group-id', 'data-card-key', 'data-kind', 'role', 'tabindex']) {
        copy.removeAttribute(name);
      }
      copy.className = 'hand-card hand-drag-ghost';
      copy.setAttribute('aria-hidden', 'true');
      const dock = el.closest('.hand-wrapper')?.parentElement;
      (dock?.parentElement ?? document.body).appendChild(copy);
      ghost.current = copy;
    }
    ghost.current.style.transform = `translate(${x.toString()}px, ${y.toString()}px) scale(1.06)`;
  };

  const setDrag = (next: DragState | null) => {
    dragRef.current = next;
    setDragState(next);
  };

  /** Keeps the dragged card under the pointer, wherever its slot is now. */
  const placeDragged = (key: string) => {
    const el = cardRefs.current.get(key);
    if (!el || !press.current) {
      return;
    }
    const x = pointer.current.x - press.current.grabX;
    const y = pointer.current.y - press.current.grabY;
    const dx = x - layoutLeft(el);
    if (dragRef.current?.out) {
      placeGhost(el, x, y);
      // The card itself goes along, so it flies on from there when the game takes it.
      const dy = y - layoutTop(el);
      el.style.transform = `translate(${dx.toString()}px, ${dy.toString()}px) scale(1.06)`;
      return;
    }
    removeGhost();
    el.style.transform = `translate(${dx.toString()}px, -10px) scale(1.06)`;
  };

  const endDrag = (commit: boolean, timeStamp = 0) => {
    stopListening.current?.();
    stopListening.current = null;
    const current = dragRef.current;
    press.current = null;
    if (!current) {
      return;
    }
    const el = cardRefs.current.get(current.key);
    const dropped = commit && current.out;
    removeGhost();
    if (el && dropped) {
      window.setTimeout(() => {
        if (dragRef.current?.key !== current.key) el.style.transform = '';
      }, DROPPED_MS);
    } else if (el) {
      el.style.transform = '';
    }
    setDrag(null);
    if (dropped) {
      onDropOutRef.current(current.key, timeStamp);
    } else if (commit) {
      onReorderRef.current?.(current.draft);
      // The release can still fire a click on the card. It must not play the card.
      suppressClick.current = true;
      window.setTimeout(() => {
        suppressClick.current = false;
      }, 0);
    }
  };

  const onWindowPointerMove = (e: PointerEvent) => {
    const p = press.current;
    const currentOrder = orderRef.current;
    if (!p || !currentOrder) {
      return;
    }
    pointer.current = { x: e.clientX, y: e.clientY };
    const current = dragRef.current;
    if (!current && Math.hypot(e.clientX - p.startX, e.clientY - p.startY) < DRAG_THRESHOLD_PX) {
      return;
    }
    const draft = current ? current.draft : currentOrder;
    const out = e.clientY < p.handTop - OUT_MARGIN_PX;
    const container = cardRefs.current.get(p.key)?.offsetParent;
    const origin =
      container instanceof HTMLElement
        ? container.getBoundingClientRect().left - container.scrollLeft
        : 0;
    // The card lands after every other card whose center is left of the pointer.
    // Layout offsets ignore the slide animation, so a moving card counts where it ends.
    const others = draft.filter((k) => k !== p.key);
    let index = 0;
    for (const k of others) {
      const el = cardRefs.current.get(k);
      if (el && origin + el.offsetLeft + el.offsetWidth / 2 < e.clientX) {
        index++;
      }
    }
    // A card out of the hand leaves the order as it was before the drag.
    const next =
      out || !onReorderRef.current
        ? currentOrder
        : [...others.slice(0, index), p.key, ...others.slice(index)];
    if (!current) {
      onDragStartRef.current();
    }
    if (current?.out !== out || next.some((k, i) => k !== draft[i])) {
      snapshotPositions();
      setDrag({ key: p.key, draft: next, out });
    } else {
      placeDragged(p.key);
    }
  };

  // Keep the refs current, and after each layout keep the dragged card under the
  // pointer, slide the other cards from their old places, and restore keyboard focus.
  useLayoutEffect(() => {
    orderRef.current = order;
    onReorderRef.current = onReorder;
    onDragStartRef.current = onDragStart;
    onDropOutRef.current = onDropOut;
    if (drag) {
      placeDragged(drag.key);
    }
    // Slide each card from where it showed before the reorder to its new slot. A slide
    // still running is replaced, starting from where the card is on screen right now.
    const first = firstLefts.current;
    firstLefts.current = null;
    if (first) {
      for (const [key, el] of cardRefs.current) {
        const before = first.get(key);
        if (before === undefined || key === drag?.key) {
          continue;
        }
        slides.current.get(key)?.cancel();
        const delta = before - layoutLeft(el);
        if (Math.abs(delta) > 1) {
          const slide = el.animate(
            [{ translate: `${delta.toString()}px 0` }, { translate: '0 0' }],
            { duration: SLIDE_MS, easing: 'ease-out' },
          );
          slides.current.set(key, slide);
        }
      }
    }
    if (focusKey.current) {
      cardRefs.current.get(focusKey.current)?.focus();
      focusKey.current = null;
    }
  });

  // Stop following the pointer if the hand goes away mid-drag.
  useEffect(
    () => () => {
      stopListening.current?.();
      ghost.current?.remove();
    },
    [],
  );

  const cardProps = (key: string) => ({
    ref: (el: HTMLElement | null) => {
      if (el) {
        cardRefs.current.set(key, el);
      } else {
        cardRefs.current.delete(key);
      }
    },
    onPointerDown: (e: ReactPointerEvent<HTMLElement>) => {
      if (e.button !== 0 || !order) {
        return;
      }
      const box = e.currentTarget.getBoundingClientRect();
      press.current = {
        key,
        startX: e.clientX,
        startY: e.clientY,
        grabX: e.clientX - box.left,
        grabY: e.clientY - box.top,
        handTop: openHandTop(e.currentTarget),
      };
      const onUp = (event: PointerEvent) => {
        endDrag(true, event.timeStamp);
      };
      const onCancel = () => {
        endDrag(false);
      };
      const onKey = (event: globalThis.KeyboardEvent) => {
        if (event.key === 'Escape' && dragRef.current) {
          endDrag(false);
        }
      };
      stopListening.current?.();
      window.addEventListener('pointermove', onWindowPointerMove);
      window.addEventListener('pointerup', onUp);
      window.addEventListener('pointercancel', onCancel);
      window.addEventListener('keydown', onKey);
      stopListening.current = () => {
        window.removeEventListener('pointermove', onWindowPointerMove);
        window.removeEventListener('pointerup', onUp);
        window.removeEventListener('pointercancel', onCancel);
        window.removeEventListener('keydown', onKey);
      };
    },
    onClickCapture: (e: { stopPropagation: () => void; preventDefault: () => void }) => {
      if (suppressClick.current) {
        suppressClick.current = false;
        e.stopPropagation();
        e.preventDefault();
      }
    },
    onKeyDown: (e: KeyboardEvent<HTMLElement>) => {
      if (!order || !onReorder || !e.altKey || (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight')) {
        return;
      }
      e.preventDefault();
      const from = order.indexOf(key);
      const to = from + (e.key === 'ArrowLeft' ? -1 : 1);
      if (from >= 0 && to >= 0 && to < order.length) {
        focusKey.current = key;
        snapshotPositions();
        onReorder(moveKey(order, from, to));
      }
    },
  });

  return {
    shown: drag ? drag.draft : order,
    draggingKey: drag?.key ?? null,
    /** The card that is out of the hand, where letting go of it plays it. */
    outKey: drag?.out ? drag.key : null,
    cardProps,
  };
}
