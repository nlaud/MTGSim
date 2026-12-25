import { useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { KeyboardEvent, PointerEvent as ReactPointerEvent } from 'react';
import { moveKey } from './handOrder';

const DRAG_THRESHOLD_PX = 5;
const SLIDE_MS = 150;
const OUT_MARGIN_PX = 8;
const DROPPED_MS = 500;
const SCROLL_EDGE_PX = 70;
const SCROLL_PX_PER_MS = 0.7;

interface DragState<K> {
  key: K;
  draft: K[];
  out: boolean;
}

interface PressState<K> {
  key: K;
  startX: number;
  startY: number;
  grabX: number;
  grabY: number;
  handTop: number;
  scrollMax: number;
}

interface HandDragOptions<K> {
  order: K[] | null;
  onReorder?: ((order: K[]) => void) | undefined;
  onDragStart?: (() => void) | undefined;
  onDropOut?: ((key: K, timeStamp: number) => void) | undefined;
}

function openHandTop(card: HTMLElement): number {
  const wrapper = card.closest<HTMLElement>('.hand-wrapper');
  const dock = wrapper?.parentElement;
  return wrapper && dock
    ? dock.getBoundingClientRect().bottom - wrapper.offsetHeight
    : Number.NEGATIVE_INFINITY;
}

function scrollRange(row: Element | null): number {
  if (!row) return 0;
  const scrolls = ['auto', 'scroll'].includes(getComputedStyle(row).overflowX);
  return scrolls ? row.scrollWidth - row.clientWidth : 0;
}

// The pointer is followed on the window, not through pointer capture: the live reorder
// moves the dragged card's element, and moving an element drops its capture.
export function useHandDrag<K extends string>({
  order,
  onReorder,
  onDragStart,
  onDropOut,
}: HandDragOptions<K>) {
  const [drag, setDragState] = useState<DragState<K> | null>(null);
  const dragRef = useRef<DragState<K> | null>(null);
  const orderRef = useRef(order);
  const onReorderRef = useRef(onReorder);
  const onDragStartRef = useRef(onDragStart);
  const onDropOutRef = useRef(onDropOut);
  const cardRefs = useRef(new Map<K, HTMLElement>());
  const press = useRef<PressState<K> | null>(null);
  const pointer = useRef({ x: 0, y: 0 });
  const ghost = useRef<HTMLElement | null>(null);
  const suppressClick = useRef(false);
  const firstLefts = useRef<Map<K, number> | null>(null);
  const slides = useRef(new Map<K, Animation>());
  const focusKey = useRef<K | null>(null);
  const stopListening = useRef<(() => void) | null>(null);
  const edgeScroll = useRef<number | null>(null);

  const snapshotPositions = () => {
    const lefts = new Map<K, number>();
    for (const [key, el] of cardRefs.current) {
      lefts.set(key, el.getBoundingClientRect().left);
    }
    firstLefts.current = lefts;
  };

  const layoutLeft = (el: HTMLElement) => {
    const container = el.offsetParent;
    return container instanceof HTMLElement
      ? container.getBoundingClientRect().left - container.scrollLeft + el.offsetLeft
      : el.offsetLeft;
  };

  const layoutTop = (el: HTMLElement) =>
    (el.offsetParent?.getBoundingClientRect().top ?? 0) + el.offsetTop;

  const removeGhost = () => {
    ghost.current?.remove();
    ghost.current = null;
  };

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

  const setDrag = (next: DragState<K> | null) => {
    dragRef.current = next;
    setDragState(next);
  };

  const placeDragged = (key: K) => {
    const el = cardRefs.current.get(key);
    if (!el || !press.current) {
      return;
    }
    const x = pointer.current.x - press.current.grabX;
    const y = pointer.current.y - press.current.grabY;
    const dx = x - layoutLeft(el);
    if (dragRef.current?.out) {
      placeGhost(el, x, y);
      const dy = y - layoutTop(el);
      el.style.transform = `translate(${dx.toString()}px, ${dy.toString()}px) scale(1.06)`;
      return;
    }
    removeGhost();
    el.style.transform = `translate(${dx.toString()}px, -10px) scale(1.06)`;
  };

  const stopEdgeScroll = () => {
    if (edgeScroll.current !== null) {
      cancelAnimationFrame(edgeScroll.current);
      edgeScroll.current = null;
    }
  };

  const endDrag = (commit: boolean, timeStamp = 0) => {
    stopListening.current?.();
    stopListening.current = null;
    stopEdgeScroll();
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
      onDropOutRef.current?.(current.key, timeStamp);
    } else if (commit) {
      onReorderRef.current?.(current.draft);
      // The release can still fire a click on the card. It must not play the card.
      suppressClick.current = true;
      window.setTimeout(() => {
        suppressClick.current = false;
      }, 0);
    }
  };

  const followPointer = () => {
    const p = press.current;
    const currentOrder = orderRef.current;
    if (!p || !currentOrder) {
      return;
    }
    const { x, y } = pointer.current;
    const current = dragRef.current;
    const draft = current ? current.draft : currentOrder;
    const out = y < p.handTop - OUT_MARGIN_PX;
    const container = cardRefs.current.get(p.key)?.offsetParent;
    const origin =
      container instanceof HTMLElement
        ? container.getBoundingClientRect().left - container.scrollLeft
        : 0;
    // Layout offsets ignore the slide animation, so a moving card counts where it ends.
    const others = draft.filter((k) => k !== p.key);
    let index = 0;
    for (const k of others) {
      const el = cardRefs.current.get(k);
      if (el && origin + el.offsetLeft + el.offsetWidth / 2 < x) {
        index++;
      }
    }
    const next =
      out || !onReorderRef.current
        ? currentOrder
        : [...others.slice(0, index), p.key, ...others.slice(index)];
    if (!current) {
      onDragStartRef.current?.();
    }
    if (current?.out !== out || next.some((k, i) => k !== draft[i])) {
      snapshotPositions();
      setDrag({ key: p.key, draft: next, out });
    } else {
      placeDragged(p.key);
    }
  };

  const scrollAtEdge = () => {
    if (edgeScroll.current !== null) {
      return;
    }
    let last = performance.now();
    const step = (now: number) => {
      edgeScroll.current = null;
      const p = press.current;
      const row = p && cardRefs.current.get(p.key)?.offsetParent;
      if (!p || !(row instanceof HTMLElement) || dragRef.current?.out !== false) {
        return;
      }
      const box = row.getBoundingClientRect();
      const past =
        Math.max(0, pointer.current.x - (box.right - SCROLL_EDGE_PX)) -
        Math.max(0, box.left + SCROLL_EDGE_PX - pointer.current.x);
      const pull = Math.max(-1, Math.min(1, past / SCROLL_EDGE_PX));
      const before = row.scrollLeft;
      // The dragged card can reach past the last card, so the scroll range of the press counts.
      const next = before + pull * SCROLL_PX_PER_MS * (now - last);
      last = now;
      if (pull === 0 || (pull < 0 && before <= 0) || (pull > 0 && before >= p.scrollMax)) {
        return;
      }
      row.scrollLeft = Math.max(0, Math.min(p.scrollMax, next));
      followPointer();
      edgeScroll.current = requestAnimationFrame(step);
    };
    edgeScroll.current = requestAnimationFrame(step);
  };

  const onWindowPointerMove = (e: PointerEvent) => {
    const p = press.current;
    if (!p || !orderRef.current) {
      return;
    }
    pointer.current = { x: e.clientX, y: e.clientY };
    if (
      !dragRef.current &&
      Math.hypot(e.clientX - p.startX, e.clientY - p.startY) < DRAG_THRESHOLD_PX
    ) {
      return;
    }
    followPointer();
    scrollAtEdge();
  };

  useLayoutEffect(() => {
    orderRef.current = order;
    onReorderRef.current = onReorder;
    onDragStartRef.current = onDragStart;
    onDropOutRef.current = onDropOut;
    if (drag) {
      placeDragged(drag.key);
    }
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

  useEffect(
    () => () => {
      stopListening.current?.();
      stopEdgeScroll();
      ghost.current?.remove();
    },
    [],
  );

  const cardProps = (key: K) => ({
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
        scrollMax: scrollRange(e.currentTarget.offsetParent),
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
    outKey: drag?.out ? drag.key : null,
    cardProps,
  };
}
