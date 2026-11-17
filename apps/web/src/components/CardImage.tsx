import { useState } from 'react';

interface CardImageProps {
  src: string;
  alt: string;
  className?: string;
  ariaHidden?: boolean;
}

/**
 * A card image that shows a shimmer in the card shape until the image arrives.
 * The first view of a card downloads the image from Scryfall, which can take a moment.
 */
export function CardImage({ src, alt, className, ariaHidden }: CardImageProps) {
  const [loadedSrc, setLoadedSrc] = useState<string | null>(null);
  const isLoaded = loadedSrc === src;
  const classes = ['card-img', isLoaded ? 'loaded' : 'loading', className]
    .filter(Boolean)
    .join(' ');

  return (
    <img
      src={src}
      alt={alt}
      aria-hidden={ariaHidden}
      className={classes}
      onLoad={() => {
        setLoadedSrc(src);
      }}
    />
  );
}

/** A small spinning ring for buttons and labels while a request runs. */
export function Spinner() {
  return <span className="spinner" aria-hidden="true" />;
}
