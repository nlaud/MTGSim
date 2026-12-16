import type { FullView } from '../../generated/FullView';

export const DRAW_FLIGHT_MS = 380;
const DRAW_STAGGER_MS = 90;
const MAX_FLYING_CARDS = 5;

export interface Draw {
  seat: number;
  count: number;
}

function total(groups: readonly { qty: string }[]): bigint {
  return groups.reduce((sum, group) => sum + BigInt(group.qty), 0n);
}

export function findDraws(before: FullView, after: FullView): Draw[] {
  const draws: Draw[] = [];
  for (const player of after.players) {
    const old = before.players.find((p) => p.seat === player.seat);
    if (!old) {
      continue;
    }
    const fromLibrary = total(old.library) - total(player.library);
    const intoHand = total(player.hand) - total(old.hand);
    if (fromLibrary > 0n && intoHand >= fromLibrary) {
      const count = fromLibrary > BigInt(MAX_FLYING_CARDS) ? MAX_FLYING_CARDS : Number(fromLibrary);
      draws.push({ seat: player.seat, count });
    }
  }
  return draws;
}

const MAX_REDEAL_CARDS = 7;
const REDEAL_STAGGER_MS = 40;

export interface Redeal {
  seat: number;
  count: number;
}

export function findRedeals(before: FullView, after: FullView): Redeal[] {
  const redeals: Redeal[] = [];
  for (const player of after.players) {
    const old = before.players.find((p) => p.seat === player.seat);
    const handSize = total(player.hand);
    if (
      !old ||
      handSize === 0n ||
      handSize !== total(old.hand) ||
      total(old.library) !== total(player.library)
    ) {
      continue;
    }
    const oldIds = new Set(old.hand.map((g) => g.id));
    if (player.hand.some((g) => oldIds.has(g.id))) {
      continue;
    }
    const count = handSize > BigInt(MAX_REDEAL_CARDS) ? MAX_REDEAL_CARDS : Number(handSize);
    redeals.push({ seat: player.seat, count });
  }
  return redeals;
}

export async function flyHandsOut(redeals: Redeal[]): Promise<void> {
  const flights: Promise<void>[] = [];
  for (const redeal of redeals) {
    const seatEl = document.querySelector<HTMLElement>(
      `.seat[data-seat="${redeal.seat.toString()}"]`,
    );
    const pile = seatEl?.querySelector<HTMLElement>('.library-zone .pile');
    if (!pile) {
      continue;
    }
    const to = pile.getBoundingClientRect();
    const cards = [
      ...document.querySelectorAll<HTMLElement>(
        `.hand-wrapper[data-seat="${redeal.seat.toString()}"] .hand-card`,
      ),
    ];
    if (cards.length > 0) {
      cards.slice(0, redeal.count).forEach((card, i) => {
        flights.push(flyFaceUpOut(card, to, i * REDEAL_STAGGER_MS));
      });
      continue;
    }
    const from = seatEl?.querySelector<HTMLElement>('.hand-count');
    if (from) {
      for (let i = 0; i < redeal.count; i++) {
        flights.push(flyFaceDownOut(from.getBoundingClientRect(), to, i * REDEAL_STAGGER_MS));
      }
    }
  }
  await Promise.all(flights);
}

export async function flyDraws(draws: Draw[], newKeys: Record<number, string[]>): Promise<void> {
  const flights: Promise<void>[] = [];
  for (const draw of draws) {
    const seatEl = document.querySelector<HTMLElement>(
      `.seat[data-seat="${draw.seat.toString()}"]`,
    );
    const pile = seatEl?.querySelector<HTMLElement>('.library-zone .pile');
    if (!pile) {
      continue;
    }
    const from = pile.getBoundingClientRect();
    const handCards = (newKeys[draw.seat] ?? [])
      .map((key) =>
        document.querySelector<HTMLElement>(
          `.hand-wrapper[data-seat="${draw.seat.toString()}"] .hand [data-card-key="${CSS.escape(key)}"]`,
        ),
      )
      .filter((el): el is HTMLElement => el !== null);

    for (let i = 0; i < draw.count; i++) {
      const delay = i * DRAW_STAGGER_MS;
      const card = handCards[i];
      if (card) {
        flights.push(flyFaceUp(card, from, delay));
      } else {
        const target =
          seatEl?.querySelector<HTMLElement>('.hand-count') ??
          document.querySelector<HTMLElement>('.hand');
        if (target) {
          flights.push(flyFaceDown(from, target.getBoundingClientRect(), delay));
        }
      }
    }
  }
  await Promise.all(flights);
}

function flyingCard(box: DOMRect, image: HTMLImageElement | null): HTMLElement {
  const card = document.createElement('div');
  card.className = image ? 'flying-card' : 'flying-card flying-back';
  card.setAttribute('aria-hidden', 'true');
  Object.assign(card.style, {
    left: `${box.left.toString()}px`,
    top: `${box.top.toString()}px`,
    width: `${box.width.toString()}px`,
    height: `${box.height.toString()}px`,
  });
  if (image) {
    const copy = document.createElement('img');
    copy.src = image.currentSrc || image.src;
    copy.alt = '';
    card.appendChild(copy);
  }
  document.body.appendChild(card);
  return card;
}

async function flyFaceUp(card: HTMLElement, from: DOMRect, delay: number): Promise<void> {
  const face = card.querySelector<HTMLElement>('.hand-card-face') ?? card;
  const to = face.getBoundingClientRect();
  const clone = flyingCard(to, card.querySelector('img'));
  clone.style.transformOrigin = 'top left';
  card.style.visibility = 'hidden';
  const dx = from.left - to.left;
  const dy = from.top - to.top;
  try {
    await clone.animate(
      [
        {
          transform: `translate(${dx.toString()}px, ${dy.toString()}px) scale(${(from.width / to.width).toString()}, ${(from.height / to.height).toString()})`,
        },
        { transform: 'none' },
      ],
      { duration: DRAW_FLIGHT_MS, delay, easing: 'cubic-bezier(0.2, 0.7, 0.2, 1)', fill: 'both' },
    ).finished;
  } finally {
    clone.remove();
    card.style.visibility = '';
  }
}

async function flyFaceUpOut(card: HTMLElement, pile: DOMRect, delay: number): Promise<void> {
  const face = card.querySelector<HTMLElement>('.hand-card-face') ?? card;
  const from = face.getBoundingClientRect();
  const clone = flyingCard(from, card.querySelector('img'));
  clone.style.transformOrigin = 'top left';
  card.style.visibility = 'hidden';
  const dx = pile.left - from.left;
  const dy = pile.top - from.top;
  try {
    await clone.animate(
      [
        { transform: 'none' },
        {
          transform: `translate(${dx.toString()}px, ${dy.toString()}px) scale(${(pile.width / from.width).toString()}, ${(pile.height / from.height).toString()})`,
        },
      ],
      { duration: DRAW_FLIGHT_MS, delay, easing: 'cubic-bezier(0.4, 0, 0.2, 1)', fill: 'both' },
    ).finished;
  } finally {
    clone.remove();
    card.style.visibility = '';
  }
}

async function flyFaceDownOut(from: DOMRect, pile: DOMRect, delay: number): Promise<void> {
  const clone = flyingCard(pile, null);
  const dx = from.left + from.width / 2 - (pile.left + pile.width / 2);
  const dy = from.top + from.height / 2 - (pile.top + pile.height / 2);
  try {
    await clone.animate(
      [
        { transform: `translate(${dx.toString()}px, ${dy.toString()}px) scale(0.35)`, opacity: 0 },
        { transform: 'none', opacity: 1 },
      ],
      { duration: DRAW_FLIGHT_MS, delay, easing: 'cubic-bezier(0.4, 0, 0.2, 1)', fill: 'both' },
    ).finished;
  } finally {
    clone.remove();
  }
}

async function flyFaceDown(from: DOMRect, to: DOMRect, delay: number) {
  const clone = flyingCard(from, null);
  const dx = to.left + to.width / 2 - (from.left + from.width / 2);
  const dy = to.top + to.height / 2 - (from.top + from.height / 2);
  try {
    await clone.animate(
      [
        { transform: 'none', opacity: 1 },
        { transform: `translate(${dx.toString()}px, ${dy.toString()}px) scale(0.35)`, opacity: 0 },
      ],
      { duration: DRAW_FLIGHT_MS, delay, easing: 'cubic-bezier(0.4, 0, 0.2, 1)', fill: 'both' },
    ).finished;
  } finally {
    clone.remove();
  }
}

export function measureHand(): Map<string, number> {
  const lefts = new Map<string, number>();
  for (const el of document.querySelectorAll<HTMLElement>('.hand [data-card-key]')) {
    const key = el.dataset.cardKey;
    if (key) {
      lefts.set(key, el.getBoundingClientRect().left);
    }
  }
  return lefts;
}

export function slideHand(before: Map<string, number>): void {
  for (const el of document.querySelectorAll<HTMLElement>('.hand [data-card-key]')) {
    const old = el.dataset.cardKey ? before.get(el.dataset.cardKey) : undefined;
    if (old === undefined) {
      continue;
    }
    const delta = old - el.getBoundingClientRect().left;
    if (Math.abs(delta) > 1) {
      el.animate([{ translate: `${delta.toString()}px 0` }, { translate: '0 0' }], {
        duration: DRAW_FLIGHT_MS,
        easing: 'cubic-bezier(0.2, 0.7, 0.2, 1)',
      });
    }
  }
}
