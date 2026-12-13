export interface TileLayer {
  el: HTMLElement;
  size: DOMRect;
}

export function copyTileFace(tile: HTMLElement): TileLayer | null {
  const face = tile.querySelector<HTMLElement>('.face');
  if (!face) return null;
  const size = face.getBoundingClientRect();
  const layer = document.createElement('div');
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
