/**
 * A copy of a battlefield tile's face, with its art, name and power and toughness, for a
 * card that flies to or from the tile. The copy keeps the tile's own size and is scaled to
 * fit the flying box, so its text shows, sharp and in place, the whole way.
 */
export interface TileLayer {
  el: HTMLElement;
  /** The size of the tile's face, which the copy is drawn at. */
  size: DOMRect;
}

/** Copies the face of a tile while it shows, sized as it shows. */
export function copyTileFace(tile: HTMLElement): TileLayer | null {
  const face = tile.querySelector<HTMLElement>('.face');
  if (!face) return null;
  const size = face.getBoundingClientRect();
  const layer = document.createElement('div');
  // The tile class gives the copy the tile's styles, outside the table.
  layer.className = 'bf-tile flying-tile-face';
  layer.setAttribute('aria-hidden', 'true');
  const style = getComputedStyle(tile);
  layer.style.setProperty('--tile-w', style.getPropertyValue('--tile-w'));
  layer.style.setProperty('--tile-h', style.getPropertyValue('--tile-h'));
  layer.style.fontSize = style.fontSize;
  layer.style.width = `${face.offsetWidth.toString()}px`;
  layer.style.height = `${face.offsetHeight.toString()}px`;
  layer.appendChild(face.cloneNode(true));
  return { el: layer, size };
}

/**
 * Puts a tile copy in a flying box that moves from `from` to `to` with `timing`, scaled so
 * it fills the box at every moment. Both scale with the same easing, so they stay matched.
 */
export function flyTileLayer(
  box: HTMLElement,
  layer: TileLayer,
  from: DOMRect,
  to: DOMRect,
  timing: KeyframeAnimationOptions,
  below = false,
): Animation {
  if (below) box.insertBefore(layer.el, box.firstChild);
  else box.appendChild(layer.el);
  const w = layer.el.offsetWidth || layer.size.width;
  const h = layer.el.offsetHeight || layer.size.height;
  const scale = (r: DOMRect) => `${(r.width / w).toFixed(4)} ${(r.height / h).toFixed(4)}`;
  return layer.el.animate([{ scale: scale(from) }, { scale: scale(to) }], timing);
}
