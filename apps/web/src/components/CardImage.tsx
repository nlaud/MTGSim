import { useEffect, useRef, useState } from 'react';
import { imageSettled, requestImage } from '../imageQueue';

interface CardImageProps {
  src: string;
  alt: string;
  className?: string;
  ariaHidden?: boolean;
  priority?: boolean;
}

const NEAR_SCREEN_MARGIN = '300px';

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
    let granted = false;
    const ask = () => {
      withdraw ??= requestImage(src, () => {
        granted = true;
        setGrantedSrc(src);
      });
    };
    const releaseUnsettledSlot = () => {
      if (granted && !img.complete) {
        imageSettled(src);
      }
    };
    const cancel = () => {
      withdraw?.();
      releaseUnsettledSlot();
    };
    if (typeof IntersectionObserver === 'undefined') {
      ask();
      return cancel;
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
      cancel();
    };
  }, [src, priority]);

  const classes = ['card-img', isLoaded ? 'loaded' : 'loading', className]
    .filter(Boolean)
    .join(' ');

  return (
    <img
      // A new element for each image, so the browser never shows the image of one card
      // while another card's image loads in the same element.
      key={src}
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

export function Spinner() {
  return <span className="spinner" aria-hidden="true" />;
}
