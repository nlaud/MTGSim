import { useEffect, useRef, useState } from 'react';
import { imageSettled, requestImage } from '../imageQueue';

interface CardImageProps {
  src: string;
  alt: string;
  className?: string;
  ariaHidden?: boolean;
  /** Loads at once, ahead of the queue: the card the player is looking at. */
  priority?: boolean;
}

/** How far outside the screen a card asks for its image, so it is ready when it scrolls in. */
const NEAR_SCREEN_MARGIN = '300px';

/**
 * A card image that shows a shimmer in the card shape until the image arrives.
 * The first view of a card downloads the image from Scryfall, which can take a moment, so
 * images load a few at a time through the image queue, the cards near the screen first.
 */
export function CardImage({ src, alt, className, ariaHidden, priority = false }: CardImageProps) {
  const [loadedSrc, setLoadedSrc] = useState<string | null>(null);
  const [grantedSrc, setGrantedSrc] = useState<string | null>(priority ? src : null);
  const imgRef = useRef<HTMLImageElement | null>(null);
  const isLoaded = loadedSrc === src;
  const shownSrc = priority || grantedSrc === src ? src : undefined;

  useEffect(() => {
    const img = imgRef.current;
    if (priority || !img) {
      return;
    }
    let withdraw: (() => void) | null = null;
    const ask = () => {
      withdraw ??= requestImage(src, () => {
        setGrantedSrc(src);
      });
    };
    if (typeof IntersectionObserver === 'undefined') {
      ask();
      return () => withdraw?.();
    }
    const observer = new IntersectionObserver(
      (entries) => {
        if (entries.some((entry) => entry.isIntersecting)) {
          observer.disconnect();
          ask();
        }
      },
      { rootMargin: NEAR_SCREEN_MARGIN },
    );
    observer.observe(img);
    return () => {
      observer.disconnect();
      withdraw?.();
    };
  }, [src, priority]);

  const classes = ['card-img', isLoaded ? 'loaded' : 'loading', className]
    .filter(Boolean)
    .join(' ');

  return (
    <img
      ref={imgRef}
      src={shownSrc}
      alt={alt}
      aria-hidden={ariaHidden}
      className={classes}
      onLoad={() => {
        setLoadedSrc(src);
        imageSettled(src);
      }}
      onError={() => {
        imageSettled(src);
      }}
    />
  );
}

/** A small spinning ring for buttons and labels while a request runs. */
export function Spinner() {
  return <span className="spinner" aria-hidden="true" />;
}
