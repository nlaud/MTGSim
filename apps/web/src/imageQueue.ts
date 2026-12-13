// The browser opens at most six connections to one server, so images loading all at once would
// make the deck's own data requests wait behind them.
export const MAX_IMAGE_LOADS = 3;

let active = 0;
const started = new Set<string>();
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

export function imageSettled(src: string) {
  if (loading.delete(src)) {
    active--;
    pump();
  }
}

export function resetImageQueue() {
  active = 0;
  started.clear();
  loading.clear();
  waiting.length = 0;
}
