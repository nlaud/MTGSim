import fs from 'node:fs';
import path from 'node:path';
import type { Locator, Page } from '@playwright/test';
import {
  encode,
  featureDir,
  record,
  recordFrames,
  settle,
  type Recording,
  type Skip,
} from './evidence';

const FRAME = { width: 1280, height: 720 };
const STRIP = 44;
const READ_MS = 1100;
const AIM_MS = 450;
const TAIL_MS = 2200;

export interface VideoSubject {
  rule: string;
  title: string;
  caption: string;
}

export type Step = (text: string, action?: () => Promise<unknown>) => Promise<void>;

interface Caption {
  text: string;
  moment: number;
}

async function showPointer(page: Page): Promise<void> {
  await page.evaluate((aimMs) => {
    const pointer = document.createElement('div');
    pointer.id = 'verify-pointer';
    pointer.style.cssText = `position:fixed;left:0;top:0;z-index:99999;pointer-events:none;
      transition:transform ${(aimMs * 0.7).toString()}ms ease-out;transform:translate(640px,360px)`;
    pointer.innerHTML = `<svg width="26" height="26" viewBox="0 0 24 24" style="display:block">
      <path d="M2 1l7 19 3-8 8-3z" fill="#fff" stroke="#111" stroke-width="1.6"/></svg>`;
    document.body.append(pointer);
    const follow = (event: MouseEvent) => {
      pointer.style.transform = `translate(${event.clientX.toString()}px,${event.clientY.toString()}px)`;
    };
    const press = (event: MouseEvent) => {
      const ring = document.createElement('div');
      ring.style.cssText = `position:fixed;z-index:99998;pointer-events:none;border-radius:50%;
        width:44px;height:44px;border:4px solid #ffd54a;box-sizing:border-box;
        left:${(event.clientX - 22).toString()}px;top:${(event.clientY - 22).toString()}px`;
      document.body.append(ring);
      void ring
        .animate([{ transform: 'scale(0.3)' }, { transform: 'scale(1.1)', opacity: 0 }], 550)
        .finished.then(() => {
          ring.remove();
        });
    };
    window.addEventListener('mousemove', follow, true);
    window.addEventListener('mousedown', press, true);
  }, AIM_MS);
}

interface Clickable {
  click: (this: Locator, options?: Parameters<Locator['click']>[0]) => Promise<void>;
}

/** Makes every click of the page aim first, so a viewer sees where it goes. */
function aimBeforeClicks(page: Page): () => void {
  const locator = Object.getPrototypeOf(page.locator('body')) as Clickable;
  const click = locator.click;
  locator.click = async function (options) {
    await this.hover(options);
    await page.waitForTimeout(AIM_MS);
    await click.call(this, options);
  };
  return () => {
    locator.click = click;
  };
}

function assTime(seconds: number): string {
  const whole = Math.max(0, seconds);
  const minutes = Math.floor(whole / 60).toString();
  return `0:${minutes.padStart(2, '0')}:${(whole % 60).toFixed(2).padStart(5, '0')}`;
}

function subtitles(subject: VideoSubject, captions: Caption[], { at, seconds }: Recording) {
  const { width, height } = FRAME;
  const middle = (height + STRIP / 2).toString();
  const line = (from: number, to: number, style: string, text: string) =>
    `Dialogue: 0,${assTime(from)},${assTime(to)},${style},,0,0,0,,${text}`;
  const lines = [
    line(0, seconds, 'Title', `{\\pos(16,${middle})}${subject.rule} ${subject.title}`),
    line(
      0,
      seconds,
      'Bar',
      `{\\pos(0,${height.toString()})\\fscx0\\t(\\fscx100)\\p1}m 0 0 l ${width.toString()} 0 ${width.toString()} 4 0 4`,
    ),
    ...captions.map(({ text, moment }, i) =>
      line(
        at(moment),
        captions[i + 1] ? at(captions[i + 1]?.moment ?? 0) : seconds,
        'Step',
        `{\\pos(${(width - 16).toString()},${middle})}${text.replace(/[{}]/g, '\\$&')}`,
      ),
    ),
  ];
  return `[Script Info]
ScriptType: v4.00+
PlayResX: ${width.toString()}
PlayResY: ${(height + STRIP).toString()}

[V4+ Styles]
Format: Name, Fontname, Fontsize, PrimaryColour, BackColour, Bold, BorderStyle, Outline, Shadow, Alignment, MarginL, MarginR, MarginV, Encoding
Style: Title,Segoe UI,21,&H004AD5FF,&H00000000,1,1,0,0,4,0,0,0,1
Style: Step,Segoe UI,21,&H00FFFFFF,&H00000000,0,1,0,0,6,0,0,0,1
Style: Bar,Segoe UI,20,&H004AD5FF,&H00000000,0,1,0,0,7,0,0,0,1

[Events]
Format: Layer, Start, End, Style, Name, MarginL, MarginR, MarginV, Effect, Text
${lines.join('\n')}
`;
}

/** Records a mechanic from start to finish as a video, with a caption for each step. */
export async function video(
  page: Page,
  subject: VideoSubject,
  play: (step: Step, skip: Skip) => Promise<void>,
): Promise<void> {
  const { rule, title, caption } = subject;
  const feature = `rule-${rule.split('.')[0] ?? rule}`;
  const name = `${rule}-${title.toLowerCase().replace(/[^a-z0-9]+/g, '-')}`;
  const captions: Caption[] = [];
  const step: Step = async (text, action) => {
    captions.push({ text, moment: Date.now() });
    await page.waitForTimeout(READ_MS);
    await action?.();
    await settle(page);
  };
  await page.setViewportSize(FRAME);
  await showPointer(page);
  await settle(page);
  const restore = aimBeforeClicks(page);
  let recording: Recording;
  try {
    recording = await recordFrames(page, name, (skip) => play(step, skip), TAIL_MS);
  } finally {
    restore();
  }
  fs.writeFileSync(path.join(recording.dir, 'steps.ass'), subtitles(subject, captions, recording));
  const file = `${name}.avif`;
  const { width, height } = FRAME;
  encode(recording, [
    ...[
      '-vf',
      `fps=25,scale=${width.toString()}:${height.toString()},pad=iw:ih+${STRIP.toString()}:0:0:color=0x15171c,subtitles=steps.ass`,
    ],
    ...['-c:v', 'libsvtav1', '-preset', '6', '-crf', '38', '-pix_fmt', 'yuv420p'],
    ...['-svtav1-params', 'lp=4', '-loop', '0'],
    path.join(featureDir(feature), file),
  ]);
  record(feature, { file, rule, title, caption, kind: 'video' });
}
