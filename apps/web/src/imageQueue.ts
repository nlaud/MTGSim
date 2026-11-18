/**
 * Card images load a few at a time.
 *
 * The browser opens at most six connections to the server, and the first view of a card
 * downloads its image from Scryfall, which can take a while. If every card of a deck asked
 * for its image at once, the images would hold every connection and the deck's own data
 * requests would wait behind them. This queue lets a few images load at once and keeps the
 * other connections free. A card asks for its image only when it is near the screen, so
 * the cards in view load first.
 */

/** How many images load at once. The rest of the browser's connections stay free. */
export const MAX_IMAGE_LOADS = 3;

let active = 0;
/** Images that were let through, so a second copy of the same image never waits. */
const started = new Set<string>();
/** Images that are loading now and hold a slot. */
const loading = new Set<string>();
const waiting: { src: string; grant: () => void }[] = [];

function pump() {
  while (active < MAX_IMAGE_LOADS && waiting.length > 0) {
    const next = waiting.shift();
    if (!next) {
      return;
    }
    if (!started.has(next.src)) {
      started.add(next.src);
      loading.add(next.src);
      active++;
    }
    next.grant();
  }
}

/**
 * Asks to load an image. `grant` runs when the image may load: at once when the same image
 * already loads or loaded, else when a slot is free. Returns a function that withdraws a
 * request that is still waiting.
 */
export function requestImage(src: string, grant: () => void): () => void {
  if (started.has(src)) {
    grant();
    return () => undefined;
  }
  const request = { src, grant };
  waiting.push(request);
  pump();
  return () => {
    const index = waiting.indexOf(request);
    if (index >= 0) {
      waiting.splice(index, 1);
    }
  };
}

/** Frees the slot of an image that finished loading or failed. */
export function imageSettled(src: string) {
  if (loading.delete(src)) {
    active--;
    pump();
  }
}

/** Clears the queue, for tests. */
export function resetImageQueue() {
  active = 0;
  started.clear();
  loading.clear();
  waiting.length = 0;
}
