import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';
import {
  EVIDENCE_ROOT,
  ROOT,
  readManifest,
  sweepOldRecordings,
  writeManifest,
  type Capture,
  type VideoCapture,
  VIDEO_SUFFIX,
} from './files.ts';

interface PublishedVideo extends Omit<VideoCapture, 'kind' | 'file'> {
  path: string;
}

interface FeatureRun {
  feature: string;
  captures: Capture[];
  videos: VideoCapture[];
}

const BRANCH = 'verification-evidence';
const BODY_LIMIT = 65_536;
const VIDEOS_START = '<!-- videos:start -->';
const VIDEOS_END = '<!-- videos:end -->';

function fail(message: string): never {
  console.error(message);
  process.exit(1);
}

function git(args: string[], env: NodeJS.ProcessEnv = {}, input?: Buffer): string {
  return execFileSync('git', args, {
    cwd: ROOT,
    env: { ...process.env, ...env },
    input,
    encoding: 'utf8',
    stdio: ['pipe', 'pipe', 'pipe'],
    maxBuffer: 64 * 1024 * 1024,
  }).trim();
}

function parseArgs(argv: string[]) {
  const run = argv.find((a) => !a.startsWith('--'));
  const prAt = argv.indexOf('--pr');
  const pr = Number(argv[prAt + 1]);
  if (!run || prAt < 0 || !Number.isInteger(pr) || pr <= 0) {
    fail('Usage: node verify/publish.ts <run> --pr <number> [--dry-run] [--describe-videos]');
  }
  return {
    run,
    pr,
    dryRun: argv.includes('--dry-run'),
    describeVideos: argv.includes('--describe-videos'),
  };
}

function readRun(runDir: string): FeatureRun[] {
  return fs
    .readdirSync(runDir, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort()
    .flatMap((feature) => {
      const evidence = readManifest(path.join(runDir, feature));
      for (const { file } of evidence) {
        if (!fs.existsSync(path.join(runDir, feature, file))) {
          fail(`${feature}/${file} is in the manifest but not in the folder`);
        }
      }
      const captures = evidence.filter((c) => c.kind !== 'video');
      const videos = evidence.filter((c) => c.kind === 'video');
      return evidence.length > 0 ? [{ feature, captures, videos }] : [];
    });
}

function repoSlug(): string {
  const url = git(['remote', 'get-url', 'origin']);
  const match = /github\.com[/:]([^/]+\/[^/]+?)(?:\.git)?$/.exec(url);
  if (!match?.[1]) fail(`origin is not a GitHub repository: ${url}`);
  return match[1];
}

function fetchParent(): string | null {
  try {
    git(['fetch', '--quiet', 'origin', `+refs/heads/${BRANCH}:refs/remotes/origin/${BRANCH}`]);
    return git(['rev-parse', `refs/remotes/origin/${BRANCH}`]);
  } catch {
    return null;
  }
}

function commitEvidence(
  parent: string | null,
  files: { repoPath: string; localPath: string }[],
  message: string,
): string {
  const index = path.join(os.tmpdir(), `verify-publish-${process.pid.toString()}.index`);
  const env = { GIT_INDEX_FILE: index };
  try {
    if (parent) git(['read-tree', parent], env);
    else git(['read-tree', '--empty'], env);
    for (const file of files) {
      const blob = git(['hash-object', '-w', '--', file.localPath]);
      git(['update-index', '--add', '--cacheinfo', `100644,${blob},${file.repoPath}`], env);
    }
    const tree = git(['write-tree'], env);
    const commit = git(['commit-tree', tree, ...(parent ? ['-p', parent] : []), '-m', message]);
    git(['push', '--quiet', 'origin', `${commit}:refs/heads/${BRANCH}`]);
    return commit;
  } finally {
    fs.rmSync(index, { force: true });
  }
}

function publishedVideos(parent: string | null, index: string): PublishedVideo[] {
  if (!parent || !git(['ls-tree', parent, index])) return [];
  return JSON.parse(git(['show', `${parent}:${index}`])) as PublishedVideo[];
}

function byRule(a: PublishedVideo, b: PublishedVideo): number {
  return (
    a.rule.localeCompare(b.rule, 'en', { numeric: true }) || a.title.localeCompare(b.title, 'en')
  );
}

// A phone gets slow when one open group plays many videos.
const RULES_IN_A_GROUP = 10;
const KEYWORD_CHAPTERS = ['701', '702'];

/** Only the chapters of the keywords have enough videos for groups of their own. */
function groupOf(rule: string): string {
  const [chapter = '', section = '0'] = rule.split('.');
  if (!KEYWORD_CHAPTERS.includes(chapter)) return 'Other rules';
  const place = (Number.parseInt(section, 10) - 1) % RULES_IN_A_GROUP;
  const first = Number.parseInt(section, 10) - place;
  const last = first + RULES_IN_A_GROUP - 1;
  return `Rules ${chapter}.${first.toString()} to ${chapter}.${last.toString()}`;
}

/** The video section of the description, with the videos folded in groups of rules. */
function videosMarkdown(videos: PublishedVideo[], url: (file: string) => string): string {
  const groups = new Map<string, PublishedVideo[]>();
  for (const video of videos) {
    const group = groupOf(video.rule);
    groups.set(group, [...(groups.get(group) ?? []), video]);
  }
  const lines = [
    '### Videos',
    '',
    'Each video plays in a loop, and the yellow line shows how far it is. Click a video for its full size.',
    '',
  ];
  for (const [group, list] of groups) {
    const titles = [...new Set(list.map((v) => v.title))].join(', ');
    lines.push(`<details><summary><b>${group}</b>: ${titles}</summary>`, '');
    for (const video of list) {
      // The line above the image names it, so the image has no text of its own.
      lines.push(`**${video.rule} ${video.title}.** ${video.caption}`);
      lines.push(`![](${url(video.path)})`, '');
    }
    lines.push('</details>', '');
  }
  return lines.join('\n');
}

function describeVideos(slug: string, pr: number, section: string): void {
  const endpoint = `repos/${slug}/pulls/${pr.toString()}`;
  const gh = (args: string[], input?: string) =>
    execFileSync('gh', ['api', endpoint, ...args], { input, encoding: 'utf8' });
  const { body } = JSON.parse(gh([])) as { body: string | null };
  const old = body ?? '';
  const start = old.indexOf(VIDEOS_START);
  const end = old.indexOf(VIDEOS_END);
  if (start < 0 !== end < 0 || end < start) {
    fail(`The description has only one of ${VIDEOS_START} and ${VIDEOS_END}`);
  }
  const block = `${VIDEOS_START}\n\n${section}\n${VIDEOS_END}`;
  const next =
    start < 0
      ? `${old.trimEnd()}\n\n${block}\n`
      : old.slice(0, start) + block + old.slice(end + VIDEOS_END.length);
  if (next.length > BODY_LIMIT) {
    fail(
      `The description would have ${next.length.toString()} characters, more than GitHub allows`,
    );
  }
  gh(['--method', 'PATCH', '--input', '-', '--silent'], JSON.stringify({ body: next }));
}

async function isOnline(url: string, localPath: string): Promise<boolean> {
  const local = fs.readFileSync(localPath);
  for (let attempt = 0; attempt < 5; attempt++) {
    const response = await fetch(url);
    if (response.ok && local.equals(Buffer.from(await response.arrayBuffer()))) return true;
    await new Promise((resolve) => {
      setTimeout(resolve, 2000);
    });
  }
  return false;
}

/** Deletes each local video once the published copy has the same bytes. */
async function deletePublishedVideos(
  runDir: string,
  features: FeatureRun[],
  url: (feature: string, file: string) => string,
): Promise<void> {
  for (const { feature, videos } of features) {
    const dir = path.join(runDir, feature);
    for (const { file } of videos) {
      if (!(await isOnline(url(feature, file), path.join(dir, file)))) {
        fail(`${feature}/${file} is not on GitHub as it is here, so the local file stays`);
      }
      fs.rmSync(path.join(dir, file));
    }
    writeManifest(dir, readManifest(dir));
  }
}

function markdown(features: FeatureRun[], url: (feature: string, file: string) => string): string {
  const lines: string[] = [];
  for (const { feature, captures } of features) {
    if (captures.length === 0) continue;
    lines.push(`#### ${feature}`, '');
    for (const capture of captures) {
      const label = capture.kind === 'clip' ? `${capture.caption} (animation)` : capture.caption;
      lines.push(label, '', `![${capture.caption}](${url(feature, capture.file)})`, '');
    }
  }
  return lines.join('\n');
}

const args = parseArgs(process.argv.slice(2));
const { run, dryRun } = args;
if (run.includes('local-real-cards')) {
  fail(`${run} shows real cards, which belong to Wizards of the Coast. It is never published.`);
}
sweepOldRecordings();
const runDir = path.join(EVIDENCE_ROOT, run);
if (!fs.existsSync(runDir)) fail(`There is no evidence folder ${runDir}`);
const features = readRun(runDir);
if (features.length === 0) fail(`${runDir} has no captures`);

const folder = `pr-${args.pr.toString()}`;
const repoPath = (feature: string, file: string) =>
  file.endsWith(VIDEO_SUFFIX) ? `${folder}/videos/${file}` : `${folder}/${run}/${feature}/${file}`;
const recorded = features.flatMap(({ feature, videos }) =>
  videos.map(({ file, rule, title, caption }) => ({
    rule,
    title,
    caption,
    path: repoPath(feature, file),
  })),
);
const videoIndex = `${folder}/videos/index.json`;
const parent = fetchParent();
const allVideos = [
  ...publishedVideos(parent, videoIndex).filter((v) => !recorded.some((r) => r.path === v.path)),
  ...recorded,
].sort(byRule);

let link = (file: string) => file;
if (!dryRun) {
  const files = features.flatMap(({ feature, captures, videos }) =>
    [...captures, ...videos].map(({ file }) => ({
      repoPath: repoPath(feature, file),
      localPath: path.join(runDir, feature, file),
    })),
  );
  if (recorded.length > 0) {
    const localPath = path.join(runDir, 'video-index.json');
    fs.writeFileSync(localPath, JSON.stringify(allVideos, null, 2));
    files.push({ repoPath: videoIndex, localPath });
  }
  const commit = commitEvidence(
    parent,
    files,
    `Evidence for pull request #${args.pr.toString()} (${run})`,
  );
  // GitHub limits the length of a description, so the links are as short as possible.
  const base = `https://github.com/${repoSlug()}/raw/${commit.slice(0, 10)}`;
  link = (file) => `${base}/${file}`;
  console.error(`Published ${files.length.toString()} files to ${BRANCH} at ${commit}`);
}
const body = markdown(features, (feature, file) => link(repoPath(feature, file)));
fs.writeFileSync(path.join(runDir, 'pr-evidence.md'), body);
console.log(body);
if (recorded.length > 0) {
  const section = videosMarkdown(allVideos, link);
  fs.writeFileSync(path.join(runDir, 'pr-videos.md'), section);
  if (dryRun) {
    console.log(section);
  } else {
    if (args.describeVideos) describeVideos(repoSlug(), args.pr, section);
    await deletePublishedVideos(runDir, features, (feature, file) => link(repoPath(feature, file)));
  }
}
