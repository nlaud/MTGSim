import type { FaceOption } from '../../generated/FaceOption';

export function isChapterChoice(options: readonly FaceOption[]): boolean {
  return options.length > 1 && options.every((opt) => /^[IVX]+$/.test(opt.name));
}
