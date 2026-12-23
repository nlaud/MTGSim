import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import type { Locator, Page } from '@playwright/test';
import {
  EVIDENCE_ROOT,
  FRAMES_DIR,
  REMOVE,
  readManifest,
  writeManifest,
  type Capture,
  type Evidence,
} from './files.ts';

const RUN = process.env.VERIFY_RUN ?? 'manual';
const FRAME_LIST = 'frames.txt';

export const EVIDENCE_DIR = path.join(EVIDENCE_ROOT, RUN);

export function featureDir(feature: string): string {
  const dir = path.join(EVIDENCE_DIR, feature);
  fs.mkdirSync(dir, { recursive: true });
  return dir;
}

export function record(feature: string, capture: Evidence): void {
  const dir = featureDir(feature);
  const kept = readManifest(dir).filter((c) => c.file !== capture.file);
  writeManifest(dir, [...kept, capture]);
}

export async function settle(page: Page): Promise<void> {
  await page.waitForTimeout(300);
  await page.waitForFunction(
    () =>
      document
        .getAnimations()
        .every(
          (a) => a.playState !== 'running' || a.effect?.getComputedTiming().iterations === Infinity,
        ),
    undefined,
    { timeout: 10_000 },
  );
  const notices = await page.getByRole('alert').allInnerTexts();
  if (notices.some((text) => text.includes('It is not your turn to decide'))) {
    throw new Error('The table shows a refused decision: something answered a request twice');
  }
}

export async function shot(
  page: Page,
  feature: string,
  name: string,
  caption: string,
  part?: Locator,
): Promise<void> {
  await capture(page, feature, name, caption, 'screenshot', part);
}

async function capture(
  page: Page,
  feature: string,
  name: string,
  caption: string,
  kind: Capture['kind'],
  part?: Locator,
): Promise<void> {
  await settle(page);
  const file = `${name}.png`;
  const out = path.join(featureDir(feature), file);
  if (part) {
    const box = await part.boundingBox();
    if (!box) throw new Error(`${name}: the part to capture is not on screen`);
    const view = page.viewportSize() ?? { width: 1600, height: 900 };
    const pad = 24;
    const x = Math.max(0, box.x - pad);
    const y = Math.max(0, box.y - pad);
    await page.screenshot({
      path: out,
      clip: {
        x,
        y,
        width: Math.min(view.width - x, box.width + pad * 2),
        height: Math.min(view.height - y, box.height + pad * 2),
      },
    });
  } else {
    await page.screenshot({ path: out });
  }
  record(feature, { file, caption, kind });
}

export async function hoverShot(
  page: Page,
  feature: string,
  name: string,
  caption: string,
  target: Locator,
  part?: Locator,
): Promise<void> {
  await target.hover();
  await capture(page, feature, name, caption, 'hover', part ?? target);
}

function ffmpeg(): string | null {
  const candidates = [process.env.FFMPEG, 'ffmpeg'].filter((c): c is string => Boolean(c));
  for (const program of candidates) {
    try {
      execFileSync(program, ['-version'], { stdio: 'ignore' });
      return program;
    } catch {}
  }
  return null;
}

export interface Recording {
  dir: string;
  seconds: number;
  /** The place in the recording, in seconds, of a moment of `Date.now()`. */
  at: (moment: number) => number;
}

/** Runs an action that the recording leaves out. */
export type Skip = (action: () => Promise<unknown>) => Promise<void>;

export async function recordFrames(
  page: Page,
  name: string,
  action: (skip: Skip) => Promise<void>,
  tailMs: number,
): Promise<Recording> {
  if (!ffmpeg()) {
    throw new Error(`${name}: ffmpeg was not found (set FFMPEG or put it on the PATH)`);
  }
  fs.mkdirSync(FRAMES_DIR, { recursive: true });
  const dir = fs.mkdtempSync(path.join(FRAMES_DIR, `${name}-`));
  const cdp = await page.context().newCDPSession(page);
  const frames: { file: string; time: number }[] = [];
  cdp.on('Page.screencastFrame', (frame) => {
    const file = `f${frames.length.toString().padStart(5, '0')}.jpg`;
    fs.writeFileSync(path.join(dir, file), Buffer.from(frame.data, 'base64'));
    frames.push({ file, time: frame.metadata.timestamp ?? Date.now() / 1000 });
    void cdp.send('Page.screencastFrameAck', { sessionId: frame.sessionId }).catch(() => undefined);
  });
  await cdp.send('Page.startScreencast', { format: 'jpeg', quality: 90, everyNthFrame: 1 });
  const skipped: { from: number; to: number }[] = [];
  const skip: Skip = async (hidden) => {
    const from = Date.now() / 1000;
    await hidden();
    skipped.push({ from, to: Date.now() / 1000 });
  };
  const played = (time: number) =>
    skipped.reduce((left, { from, to }) => left - Math.max(0, Math.min(time, to) - from), time);
  let end = 0;
  try {
    await action(skip);
    await page.waitForTimeout(tailMs);
    end = Date.now() / 1000;
  } finally {
    await cdp.send('Page.stopScreencast').catch(() => undefined);
    await cdp.detach().catch(() => undefined);
    if (end === 0) fs.rmSync(dir, REMOVE);
  }
  const first = frames[0];
  if (!first || frames.length < 2) {
    fs.rmSync(dir, REMOVE);
    throw new Error(`${name}: the page painted no frames to record`);
  }
  const list = frames.flatMap(({ file, time }, i) => {
    const next = frames[i + 1]?.time ?? end;
    const hidden = skipped.some(({ from, to }) => time > from && next < to);
    const seconds = Math.max(0.01, played(next) - played(time));
    return hidden ? [] : [`file '${file}'\nduration ${seconds.toFixed(3)}`];
  });
  const last = frames[frames.length - 1]?.file ?? '';
  fs.writeFileSync(path.join(dir, FRAME_LIST), `${list.join('\n')}\nfile '${last}'\n`);
  const at = (moment: number) => played(moment / 1000) - played(first.time);
  return { dir, seconds: at(end * 1000), at };
}

export function encode({ dir, seconds }: Recording, args: string[]): void {
  try {
    execFileSync(
      ffmpeg() ?? 'ffmpeg',
      [
        ...['-y', '-loglevel', 'error', '-threads', '4', '-filter_threads', '4'],
        ...['-f', 'concat', '-safe', '0', '-i', FRAME_LIST],
        ...['-t', seconds.toFixed(3)],
        ...args,
      ],
      { cwd: dir, env: { ...process.env, SVT_LOG: '1' } },
    );
  } finally {
    fs.rmSync(dir, REMOVE);
  }
}

export async function clip(
  page: Page,
  feature: string,
  name: string,
  caption: string,
  action: () => Promise<void>,
  tailMs = 600,
  part?: Locator,
): Promise<void> {
  let crop = '';
  if (part) {
    const box = await part.boundingBox();
    if (!box) throw new Error(`${name}: the part to record is not on screen`);
    const view = page.viewportSize() ?? { width: 1600, height: 900 };
    const pad = 24;
    const x = Math.max(0, box.x - pad);
    const y = Math.max(0, box.y - pad);
    const w = Math.min(view.width - x, box.width + pad * 2);
    const h = Math.min(view.height - y, box.height + pad * 2);
    const f = (n: number, of: number) => (n / of).toFixed(5);
    crop =
      `crop=iw*${f(w, view.width)}:ih*${f(h, view.height)}:` +
      `iw*${f(x, view.width)}:ih*${f(y, view.height)},`;
  }
  const recording = await recordFrames(page, name, action, tailMs);
  const file = `${name}.gif`;
  encode(recording, [
    '-vf',
    `fps=30,${crop}scale='min(960,iw)':-2:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4`,
    path.join(featureDir(feature), file),
  ]);
  record(feature, { file, caption, kind: 'clip' });
}
