import { useLayoutEffect, useRef } from 'react';
import type { RefObject } from 'react';

export const PART_RETURN_MS = 320;

interface ShownPart {
  el: HTMLElement;
  rect: DOMRect;
  qty: bigint;
}

const partsIn = (root: HTMLElement) =>
  new Map(
    [...root.querySelectorAll<HTMLElement>('.bf-tile[data-part]')].map((el) => [
      `${el.dataset.groupId ?? ''}|${el.dataset.partKey ?? ''}`,
      { el, rect: el.getBoundingClientRect(), qty: BigInt(el.dataset.qty ?? '0') },
    ]),
  );

const restOf = (root: HTMLElement, group: string) =>
  root.querySelector<HTMLElement>(`.bf-tile[data-group-id="${group}"]:not([data-part])`);

export function usePartReturn(rootRef: RefObject<HTMLElement | null>): void {
  const shown = useRef(new Map<string, ShownPart>());
  const restQty = useRef(new Map<string, bigint>());

  useLayoutEffect(() => {
    const root = rootRef.current;
    if (!root) return;
    const now = partsIn(root);
    for (const [key, part] of shown.current) {
      if (now.has(key)) continue;
      const group = key.split('|')[0] ?? '';
      const rest = restOf(root, group);
      const grew = rest ? BigInt(rest.dataset.qty ?? '0') - (restQty.current.get(group) ?? 0n) : 0n;
      if (!rest || rest.dataset.engaged || grew < part.qty) continue;
      flyBack(part, rest);
    }
    shown.current = now;
    restQty.current = new Map(
      [...root.querySelectorAll<HTMLElement>('.bf-tile[data-group-id]:not([data-part])')].map(
        (el) => [el.dataset.groupId ?? '', BigInt(el.dataset.qty ?? '0')],
      ),
    );
  });
}

function flyBack(part: ShownPart, rest: HTMLElement): void {
  const rot = part.el.querySelector('.rot');
  const restRot = rest.querySelector('.rot');
  if (!rot || !restRot) return;
  const ghost = document.createElement('div');
  ghost.className = 'bf-tile tap-ghost';
  const style = getComputedStyle(rest);
  ghost.style.setProperty('--tile-w', style.getPropertyValue('--tile-w'));
  ghost.style.setProperty('--tile-h', style.getPropertyValue('--tile-h'));
  ghost.style.width = `${rest.offsetWidth.toString()}px`;
  ghost.style.fontSize = style.fontSize;
  const card = rot.cloneNode(true) as HTMLElement;
  for (const layer of card.querySelectorAll('.ly')) layer.remove();
  ghost.appendChild(card);
  const start = part.el.classList.contains('tapped') ? '90deg' : '0deg';
  const end =
    getComputedStyle(restRot).rotate === 'none' ? '0deg' : getComputedStyle(restRot).rotate;
  ghost.style.left = `${(part.rect.left + part.rect.width / 2 - rest.offsetWidth / 2).toString()}px`;
  ghost.style.top = `${(part.rect.top + part.rect.height / 2 - rest.offsetHeight / 2).toString()}px`;
  document.body.appendChild(ghost);
  const to = rest.getBoundingClientRect();
  const dx = to.left + to.width / 2 - (part.rect.left + part.rect.width / 2);
  const dy = to.top + to.height / 2 - (part.rect.top + part.rect.height / 2);
  const timing = { duration: PART_RETURN_MS, easing: 'cubic-bezier(0.2, 0.8, 0.2, 1)' };
  card.animate([{ rotate: start }, { rotate: end }], { ...timing, fill: 'both' });
  const flight = ghost.animate(
    [
      { translate: '0 0', opacity: 1 },
      { translate: `${dx.toFixed(1)}px ${dy.toFixed(1)}px`, opacity: 1, offset: 0.85 },
      { translate: `${dx.toFixed(1)}px ${dy.toFixed(1)}px`, opacity: 0 },
    ],
    timing,
  );
  void flight.finished.finally(() => {
    ghost.remove();
  });
}
