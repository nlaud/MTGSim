import type { FaceOption } from '../../generated/FaceOption';

/**
 * Whether a face choice asks for the chapter a Saga with read ahead starts on. Its options are
 * the chapters, named by Roman numerals (rule 715.3b).
 */
export function isChapterChoice(options: readonly FaceOption[]): boolean {
  return options.length > 1 && options.every((opt) => /^[IVX]+$/.test(opt.name));
}
