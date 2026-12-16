import type { LifeChangeEvent } from '../../generated/LifeChangeEvent';
import { formatQty } from '../cardStackUtils';

export const LIFE_FLOAT_MS = 1000;
const STAGGER_MS = 140;
const CHAR_WIDTH_PX = 28;
const SIDE_GAP_PX = 10;
const RISE_PX = 72;
const EDGE_MARGIN_PX = 8;
const MOST_FLOATS = 12;

export interface LifeFloat {
  player: number;
  text: string;
  loss: boolean;
  delayMs: number;
  sideShiftPx: number;
}

export function lifeFloats(changes: readonly LifeChangeEvent[]): LifeFloat[] {
  const reach = new Map<number, { left: number; right: number; next: number }>();
  const floats: LifeFloat[] = [];
  for (const change of changes) {
    const loss = change.delta.startsWith('-');
    const amount = loss ? change.delta.slice(1) : change.delta;
    if (/^0*$/.test(amount)) continue;
    const text = `${loss ? '-' : '+'}${formatQty(amount)}`;
    const half = (text.length * CHAR_WIDTH_PX) / 2;
    const used = reach.get(change.player) ?? { left: 0, right: 0, next: 0 };
    let sideShiftPx = 0;
    if (used.next === 0) {
      used.left = -half;
      used.right = half;
    } else if (used.next % 2 === 1) {
      sideShiftPx = used.right + SIDE_GAP_PX + half;
      used.right = sideShiftPx + half;
    } else {
      sideShiftPx = used.left - SIDE_GAP_PX - half;
      used.left = sideShiftPx - half;
    }
    used.next += 1;
    reach.set(change.player, used);
    floats.push({
      player: change.player,
      text,
      loss,
      delayMs: floats.length * STAGGER_MS,
      sideShiftPx,
    });
  }
  return floats.slice(0, MOST_FLOATS);
}

export function playLifeFloats(changes: readonly LifeChangeEvent[]): void {
  const table = document.querySelector<HTMLElement>('.table-screen')?.getBoundingClientRect();
  for (const float of lifeFloats(changes)) {
    const life = document.querySelector<HTMLElement>(
      `.seat[data-seat="${float.player.toString()}"] .life`,
    );
    if (!life) continue;
    const rect = life.getBoundingClientRect();
    const centerY = rect.top + rect.height / 2;
    const down = table !== undefined && centerY < table.top + table.height / 2;
    const rise = down ? RISE_PX : -RISE_PX;
    const half = (float.text.length * CHAR_WIDTH_PX) / 2;
    const left = Math.min(
      Math.max(rect.left + rect.width / 2 + float.sideShiftPx, half + EDGE_MARGIN_PX),
      window.innerWidth - half - EDGE_MARGIN_PX,
    );
    const label = document.createElement('div');
    label.className = float.loss ? 'life-float loss' : 'life-float gain';
    label.setAttribute('aria-hidden', 'true');
    label.textContent = float.text;
    label.style.left = `${left.toFixed(1)}px`;
    label.style.top = `${centerY.toFixed(1)}px`;
    document.body.appendChild(label);
    const at = (fraction: number) =>
      `translate(-50%, calc(-50% + ${(rise * fraction).toFixed(1)}px))`;
    const anim = label.animate(
      [
        { transform: `${at(0)} scale(0.3)`, opacity: 0 },
        { transform: `${at(0.05)} scale(1.5)`, opacity: 1, offset: 0.12 },
        { transform: `${at(0.12)} scale(1)`, opacity: 1, offset: 0.24 },
        { transform: `${at(0.45)} scale(1)`, opacity: 1, offset: 0.6 },
        { transform: `${at(1)} scale(0.9)`, opacity: 0 },
      ],
      { duration: LIFE_FLOAT_MS, delay: float.delayMs, easing: 'ease-out', fill: 'both' },
    );
    void anim.finished.finally(() => {
      label.remove();
    });
  }
}
