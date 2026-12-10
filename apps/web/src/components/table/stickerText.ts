import type { StickerDef } from '../../generated/StickerDef';

/** The words a sticker shows on the sheet (rule 123.1). */
export function describeSticker(sticker: StickerDef): string {
  const { kind } = sticker;
  if ('name' in kind) return `Name sticker: ${kind.name}`;
  if ('ability' in kind) return `Ability sticker: ${kind.ability}`;
  if ('powerToughness' in kind) {
    return `Power and toughness sticker: ${kind.powerToughness[0].toString()}/${kind.powerToughness[1].toString()}`;
  }
  return `Art sticker: ${kind.art}`;
}
