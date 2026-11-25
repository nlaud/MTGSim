import { beforeEach, describe, expect, it, vi } from 'vitest';
import { MAX_IMAGE_LOADS, imageSettled, requestImage, resetImageQueue } from './imageQueue';

describe('imageQueue', () => {
  beforeEach(() => {
    resetImageQueue();
  });

  it('loads a few images at once and lets the next one through when one settles', () => {
    const grants = Array.from({ length: MAX_IMAGE_LOADS + 2 }, () => vi.fn());
    grants.forEach((grant, i) => requestImage(`/img/${i.toString()}`, grant));
    expect(grants.filter((g) => g.mock.calls.length > 0)).toHaveLength(MAX_IMAGE_LOADS);

    imageSettled('/img/0');
    expect(grants[MAX_IMAGE_LOADS]).toHaveBeenCalledOnce();
    expect(grants[MAX_IMAGE_LOADS + 1]).not.toHaveBeenCalled();

    // A failed image frees its slot too.
    imageSettled('/img/1');
    expect(grants[MAX_IMAGE_LOADS + 1]).toHaveBeenCalledOnce();
  });

  it('lets a second copy of an image through at once, with no extra slot', () => {
    const first = vi.fn();
    const copy = vi.fn();
    requestImage('/img/a', first);
    requestImage('/img/a', copy);
    expect(copy).toHaveBeenCalledOnce();

    const others = Array.from({ length: MAX_IMAGE_LOADS }, () => vi.fn());
    others.forEach((grant, i) => requestImage(`/img/o${i.toString()}`, grant));
    // The copy took no slot, so all but one of the others got one.
    expect(others.filter((g) => g.mock.calls.length > 0)).toHaveLength(MAX_IMAGE_LOADS - 1);
  });

  it('drops a request that is withdrawn before its turn', () => {
    Array.from({ length: MAX_IMAGE_LOADS }, (_, i) =>
      requestImage(`/img/${i.toString()}`, vi.fn()),
    );
    const late = vi.fn();
    const withdraw = requestImage('/img/late', late);
    withdraw();
    imageSettled('/img/0');
    expect(late).not.toHaveBeenCalled();
  });

  it('grants each request for its own image, whatever the order they settle in', () => {
    const granted: string[] = [];
    const srcs = Array.from({ length: 20 }, (_, i) => `/img/${i.toString()}`);
    for (const src of srcs) {
      requestImage(src, () => granted.push(src));
    }
    // Settle the loading images, last requested first, until every request was granted.
    for (let round = 0; round < srcs.length && granted.length < srcs.length; round++) {
      for (const src of [...granted].reverse()) {
        imageSettled(src);
      }
    }
    expect(new Set(granted).size).toBe(granted.length);
    expect(granted.sort()).toEqual([...srcs].sort());
  });
});
