/*
 * Publishes the evidence of a verification run for a pull request, and prints the Markdown that
 * shows it in the pull request description.
 *
 *   node verify/publish.ts <run> --pr <number> [--dry-run]
 *
 * The files go to the orphan branch `verification-evidence` on origin, under
 * pr-<number>/<run>/<feature>/. The commit is made with git plumbing and a temporary index, so
 * the working tree, the index and the current branch do not change. The image links name the
 * commit, so they keep working when later runs add files.
 *
 * Only evidence made with the fake Scryfall is published. A run with real cards
 * (VERIFY_REAL_CARDS=1, named *-local-real-cards) shows card images that belong to Wizards of
 * the Coast, and this script refuses it.
 *
 * --dry-run prints the Markdown with placeholder links and publishes nothing.
 */
import { execFileSync } from 'node:child_process';
import fs from 'node:fs';
import os from 'node:os';
import path from 'node:path';

interface Capture {
  file: string;
  caption: string;
  kind: 'screenshot' | 'hover' | 'clip';
}

const BRANCH = 'verification-evidence';
const ROOT = path.resolve(import.meta.dirname, '../../..');
const EVIDENCE = path.join(ROOT, 'target', 'verify-evidence');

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
  }).trim();
}

function parseArgs(argv: string[]): { run: string; pr: number; dryRun: boolean } {
  const run = argv.find((a) => !a.startsWith('--'));
  const prAt = argv.indexOf('--pr');
  const pr = Number(argv[prAt + 1]);
  if (!run || prAt < 0 || !Number.isInteger(pr) || pr <= 0) {
    fail('Usage: node verify/publish.ts <run> --pr <number> [--dry-run]');
  }
  return { run, pr, dryRun: argv.includes('--dry-run') };
}

/** The features of a run, each with the captures its manifest lists, in the order taken. */
function readRun(runDir: string): { feature: string; captures: Capture[] }[] {
  return fs
    .readdirSync(runDir, { withFileTypes: true })
    .filter((entry) => entry.isDirectory())
    .map((entry) => entry.name)
    .sort()
    .flatMap((feature) => {
      const manifest = path.join(runDir, feature, 'manifest.json');
      if (!fs.existsSync(manifest)) return [];
      const captures = JSON.parse(fs.readFileSync(manifest, 'utf8')) as Capture[];
      for (const capture of captures) {
        if (!fs.existsSync(path.join(runDir, feature, capture.file))) {
          fail(`${feature}/${capture.file} is in the manifest but not in the folder`);
        }
      }
      return captures.length > 0 ? [{ feature, captures }] : [];
    });
}

/** owner/name of the GitHub repository of origin. */
function repoSlug(): string {
  const url = git(['remote', 'get-url', 'origin']);
  const match = /github\.com[/:]([^/]+\/[^/]+?)(?:\.git)?$/.exec(url);
  if (!match?.[1]) fail(`origin is not a GitHub repository: ${url}`);
  return match[1];
}

/** Commits the files on top of the evidence branch and pushes it. Returns the commit. */
function commitEvidence(files: { repoPath: string; localPath: string }[], message: string): string {
  let parent: string | null = null;
  try {
    git(['fetch', '--quiet', 'origin', `+refs/heads/${BRANCH}:refs/remotes/origin/${BRANCH}`]);
    parent = git(['rev-parse', `refs/remotes/origin/${BRANCH}`]);
  } catch {
    // The first run makes the branch.
  }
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

function markdown(
  features: { feature: string; captures: Capture[] }[],
  url: (feature: string, file: string) => string,
): string {
  const lines: string[] = [];
  for (const { feature, captures } of features) {
    lines.push(`#### ${feature}`, '');
    for (const capture of captures) {
      const label = capture.kind === 'clip' ? `${capture.caption} (animation)` : capture.caption;
      lines.push(label, '', `![${capture.caption}](${url(feature, capture.file)})`, '');
    }
  }
  return lines.join('\n');
}

const { run, pr, dryRun } = parseArgs(process.argv.slice(2));
if (run.includes('local-real-cards')) {
  fail(`${run} shows real cards, which belong to Wizards of the Coast. It is never published.`);
}
const runDir = path.join(EVIDENCE, run);
if (!fs.existsSync(runDir)) fail(`There is no evidence folder ${runDir}`);
const features = readRun(runDir);
if (features.length === 0) fail(`${runDir} has no captures`);

const base = `pr-${pr.toString()}/${run}`;
let link = (feature: string, file: string) => `${base}/${feature}/${file}`;
if (!dryRun) {
  const files = features.flatMap(({ feature, captures }) =>
    captures.map((c) => ({
      repoPath: `${base}/${feature}/${c.file}`,
      localPath: path.join(runDir, feature, c.file),
    })),
  );
  const commit = commitEvidence(files, `Evidence for pull request #${pr.toString()} (${run})`);
  const slug = repoSlug();
  link = (feature, file) =>
    `https://raw.githubusercontent.com/${slug}/${commit}/${base}/${feature}/${file}`;
  console.error(`Published ${files.length.toString()} files to ${BRANCH} at ${commit}`);
}
const body = markdown(features, link);
fs.writeFileSync(path.join(runDir, 'pr-evidence.md'), body);
console.log(body);
