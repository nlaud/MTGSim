import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import type { Locator, Page } from '@playwright/test';

/*
 * Evidence for the verification journeys. Each capture goes to
 * target/verify-evidence/<run>/<feature>/ with a line in that folder's manifest.json, which the
 * publish helper turns into the Markdown for a pull request.
 */

const ROOT = path.resolve(import.meta.dirname, '../../..');
const RUN = process.env.VERIFY_RUN ?? 'manual';

export const EVIDENCE_DIR = path.join(ROOT, 'target', 'verify-evidence', RUN);

export interface Capture {
  file: string;
  caption: string;
  kind: 'screenshot' | 'hover' | 'clip';
}

function featureDir(feature: string): string {
  const dir = path.join(EVIDENCE_DIR, feature);
  fs.mkdirSync(dir, { recursive: true });
  return dir;
}

function record(feature: string, capture: Capture): void {
  const manifest = path.join(featureDir(feature), 'manifest.json');
  const list: Capture[] = fs.existsSync(manifest)
    ? (JSON.parse(fs.readFileSync(manifest, 'utf8')) as Capture[])
    : [];
  const kept = list.filter((c) => c.file !== capture.file);
  kept.push(capture);
  fs.writeFileSync(manifest, JSON.stringify(kept, null, 2));
}

/**
 * Waits for dialogs, cards and hover effects to finish their fades and moves. A refusal of an
 * answer to a request that is gone is never a state to show: it means the journey, or the app,
 * sent a decision twice.
 */
async function settle(page: Page): Promise<void> {
  // A short wait lets an action start its animations, then every animation that ends (a card
  // flight, a dialog fading in) must end, so no capture shows a state on its way. Animations
  // that loop, such as a glow, never end and do not count.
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

/**
 * A screenshot of the page, or of one part of it with some room around it. The caption says
 * what the picture proves, in the words the pull request uses.
 */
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

/**
 * Moves the real pointer over an element and captures the hover state: the element with room
 * around it, or the part given (a tooltip or a zoom that shows somewhere else).
 */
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

/** The ffmpeg program: FFMPEG when set, else ffmpeg on the PATH. Null when there is none. */
function ffmpeg(): string | null {
  const candidates = [process.env.FFMPEG, 'ffmpeg'].filter((c): c is string => Boolean(c));
  for (const program of candidates) {
    try {
      execFileSync(program, ['-version'], { stdio: 'ignore' });
      return program;
    } catch {
      // Try the next one.
    }
  }
  return null;
}

/**
 * Records an animation as a GIF. It captures every frame the browser paints while `action`
 * runs and for `tailMs` after it, with the real time of each frame, so the GIF plays at the
 * speed a player sees. Without ffmpeg the frames stay in a folder and the run fails, since a
 * pull request needs the GIF.
 *
 * With `part`, the GIF shows only that part of the page, with some room around it, at its real
 * size when it fits: a small detail, such as a thin scroll bar, stays visible.
 */
export async function clip(
  page: Page,
  feature: string,
  name: string,
  caption: string,
  action: () => Promise<void>,
  tailMs = 600,
  part?: Locator,
): Promise<void> {
  // The crop, as fractions of the page, since the frames can be larger than the window.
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
  const dir = featureDir(feature);
  const framesDir = path.join(dir, `${name}-frames`);
  fs.rmSync(framesDir, { recursive: true, force: true });
  fs.mkdirSync(framesDir, { recursive: true });

  const cdp = await page.context().newCDPSession(page);
  const frames: { file: string; time: number }[] = [];
  cdp.on('Page.screencastFrame', (frame) => {
    const file = `f${frames.length.toString().padStart(5, '0')}.jpg`;
    fs.writeFileSync(path.join(framesDir, file), Buffer.from(frame.data, 'base64'));
    frames.push({ file, time: frame.metadata.timestamp ?? Date.now() / 1000 });
    void cdp.send('Page.screencastFrameAck', { sessionId: frame.sessionId }).catch(() => undefined);
  });
  await cdp.send('Page.startScreencast', { format: 'jpeg', quality: 90, everyNthFrame: 1 });
  try {
    await action();
    await page.waitForTimeout(tailMs);
  } finally {
    await cdp.send('Page.stopScreencast').catch(() => undefined);
    await cdp.detach().catch(() => undefined);
  }
  if (frames.length < 2) throw new Error(`${name}: the page painted no frames to record`);

  // The concat list holds each frame for as long as the browser showed it.
  const list = frames
    .map((f, i) => {
      const next = frames[i + 1]?.time ?? f.time + 0.1;
      return `file '${f.file}'\nduration ${Math.max(0.01, next - f.time).toFixed(3)}`;
    })
    .join('\n');
  const last = frames[frames.length - 1]?.file ?? '';
  fs.writeFileSync(path.join(framesDir, 'frames.txt'), `${list}\nfile '${last}'\n`);

  const program = ffmpeg();
  if (!program) {
    throw new Error(
      `${name}: ffmpeg was not found (set FFMPEG or put it on the PATH). The frames are in ${framesDir}`,
    );
  }
  const file = `${name}.gif`;
  execFileSync(
    program,
    [
      '-y',
      '-loglevel',
      'error',
      '-f',
      'concat',
      '-safe',
      '0',
      '-i',
      'frames.txt',
      '-vf',
      `fps=30,${crop}scale='min(960,iw)':-2:flags=lanczos,split[a][b];[a]palettegen=stats_mode=diff[p];[b][p]paletteuse=dither=bayer:bayer_scale=4`,
      path.join(dir, file),
    ],
    { cwd: framesDir },
  );
  fs.rmSync(framesDir, { recursive: true, force: true });
  record(feature, { file, caption, kind: 'clip' });
}
