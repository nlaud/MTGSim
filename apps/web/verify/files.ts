import fs from 'node:fs';
import path from 'node:path';

export const ROOT = path.resolve(import.meta.dirname, '../../..');
export const EVIDENCE_ROOT = path.join(ROOT, 'target', 'verify-evidence');
export const FRAMES_DIR = path.join(ROOT, 'target', 'verify-frames');
export const REMOVE = { recursive: true, force: true, maxRetries: 10, retryDelay: 200 } as const;

const HOUR_MS = 3_600_000;
const FRAMES_KEPT_MS = HOUR_MS;
const VIDEOS_KEPT_MS = 24 * HOUR_MS;
export const VIDEO_SUFFIX = '.avif';

export interface Capture {
  file: string;
  caption: string;
  kind: 'screenshot' | 'hover' | 'clip';
}

export interface VideoCapture {
  file: string;
  rule: string;
  title: string;
  caption: string;
  kind: 'video';
}

export type Evidence = Capture | VideoCapture;

function removeOlderThan(ageMs: number, files: string[]): void {
  for (const file of files) {
    if (Date.now() - fs.statSync(file).mtimeMs > ageMs) fs.rmSync(file, REMOVE);
  }
}

function list(dir: string, recursive = false): string[] {
  if (!fs.existsSync(dir)) return [];
  return fs.readdirSync(dir, { recursive, encoding: 'utf8' }).map((name) => path.join(dir, name));
}

/** Deletes the frames and videos that an interrupted or unpublished run left on the disk. */
export function sweepOldRecordings(): void {
  removeOlderThan(FRAMES_KEPT_MS, list(FRAMES_DIR));
  removeOlderThan(
    VIDEOS_KEPT_MS,
    list(EVIDENCE_ROOT, true).filter((file) => file.endsWith(VIDEO_SUFFIX)),
  );
}

export function readManifest(dir: string): Evidence[] {
  const manifest = path.join(dir, 'manifest.json');
  if (!fs.existsSync(manifest)) return [];
  return (JSON.parse(fs.readFileSync(manifest, 'utf8')) as Evidence[]).filter(
    (capture) => capture.kind !== 'video' || fs.existsSync(path.join(dir, capture.file)),
  );
}

export function writeManifest(dir: string, captures: Evidence[]): void {
  fs.writeFileSync(path.join(dir, 'manifest.json'), JSON.stringify(captures, null, 2));
}
