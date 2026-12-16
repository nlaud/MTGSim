import type { LifeChangeEvent } from '../../generated/LifeChangeEvent';
import { formatQty } from '../cardStackUtils';

export const LIFE_FLOAT_MS = 1000;
const STAGGER_MS = 140;
const SIDE_STEP_PX = 26;
const RISE_PX = 56;
const MOST_FLOATS = 12;

export interface LifeFloat {
  player: number;
  text: string;
  loss: boolean;
  delayMs: number;
  sideShiftPx: number;
}

export function lifeFloats(changes: readonly LifeChangeEvent[]): LifeFloat[] {
  const perPlayer = new Map<number, number>();
  const floats: LifeFloat[] = [];
  for (const change of changes) {
    const loss = change.delta.startsWith('-');
    const amount = loss ? change.delta.slice(1) : change.delta;
    if (/^0*$/.test(amount)) continue;
    const nth = perPlayer.get(change.player) ?? 0;
    perPlayer.set(change.player, nth + 1);
    const side = nth === 0 ? 0 : Math.ceil(nth / 2) * (nth % 2 === 1 ? 1 : -1);
    floats.push({
      player: change.player,
      text: `${loss ? '-' : '+'}${formatQty(amount)}`,
      loss,
      delayMs: floats.length * STAGGER_MS,
      sideShiftPx: side * SIDE_STEP_PX,
    });
  }
  return floats.slice(0, MOST_FLOATS);
}

export function playLifeFloats(changes: readonly LifeChangeEvent[]): void {
  for (const float of lifeFloats(changes)) {
    const life = document.querySelector<HTMLElement>(
      `.seat[data-seat="${float.player.toString()}"] .life`,
    );
    if (!life) continue;
    const rect = life.getBoundingClientRect();
    const label = document.createElement('div');
    label.className = float.loss ? 'life-float loss' : 'life-float gain';
    label.setAttribute('aria-hidden', 'true');
    label.textContent = float.text;
    label.style.left = `${(rect.left + rect.width / 2 + float.sideShiftPx).toFixed(1)}px`;
    label.style.top = `${(rect.top + rect.height / 2).toFixed(1)}px`;
    document.body.appendChild(label);
    const anim = label.animate(
      [
        { transform: 'translate(-50%, -50%) scale(0.6)', opacity: 0 },
        { transform: 'translate(-50%, -80%) scale(1.2)', opacity: 1, offset: 0.2 },
        { transform: 'translate(-50%, -100%) scale(1)', opacity: 1, offset: 0.55 },
        { transform: `translate(-50%, calc(-50% - ${RISE_PX.toString()}px)) scale(1)`, opacity: 0 },
      ],
      { duration: LIFE_FLOAT_MS, delay: float.delayMs, easing: 'ease-out', fill: 'both' },
    );
    void anim.finished.finally(() => {
      label.remove();
    });
  }
}
