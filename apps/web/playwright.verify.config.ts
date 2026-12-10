import fs from 'node:fs';
import path from 'node:path';
import { defineConfig, devices } from '@playwright/test';

/*
 * The verification run: user journeys that capture screenshots, hover states and animation
 * clips as evidence for a pull request. The verify-mtgsim skill (.claude/skills/verify-mtgsim)
 * says how to run it and what to capture.
 *
 * It starts its own servers on its own ports and folders, so it never drives a dev server or
 * an e2e run. By default the server gets its cards from the fake Scryfall, so every card
 * picture in the evidence is invented and safe to publish.
 *
 * VERIFY_REAL_CARDS=1 runs the journeys in verify/real instead, against the real card data in
 * .cache (made by `cargo xtask cards-update`). That evidence shows real cards, which belong to
 * Wizards of the Coast: it stays on this computer and the publish helper refuses it.
 */
const REAL_CARDS = process.env.VERIFY_REAL_CARDS === '1';
const SERVER_PORT = process.env.VERIFY_SERVER_PORT ?? (REAL_CARDS ? '7886' : '7888');
const FAKE_SCRYFALL_PORT = process.env.VERIFY_FAKE_SCRYFALL_PORT ?? '7889';

const rootDir = path.resolve(import.meta.dirname, '../..');
const cacheDir = REAL_CARDS ? '.cache' : 'target/verify-cache';
// The real card data is never cleaned: it takes a long download to make again.
const scratch = [...(REAL_CARDS ? [] : ['verify-cache']), 'verify-data', 'verify-runs'].map((dir) =>
  path.join(rootDir, 'target', dir),
);

// Only the main process cleans, so the folders never go away under a running server. The
// evidence folder (target/verify-evidence) is never cleaned here: each run gets its own.
if (process.env.TEST_WORKER_INDEX === undefined) {
  for (const dir of scratch) {
    fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    fs.mkdirSync(dir, { recursive: true });
  }
  // One evidence folder for the whole run. The workers get it through their environment.
  const stamp = new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19);
  process.env.VERIFY_RUN ??= stamp;
  if (REAL_CARDS) process.env.VERIFY_RUN += '-local-real-cards';
  console.log(
    `Evidence: ${path.join(rootDir, 'target', 'verify-evidence', process.env.VERIFY_RUN)}`,
  );
}

const fakeScryfall = {
  command: `cargo run --profile e2e -p fake-scryfall -- --port ${FAKE_SCRYFALL_PORT}`,
  url: `http://127.0.0.1:${FAKE_SCRYFALL_PORT}/bulk-data`,
  cwd: '../..',
  reuseExistingServer: false,
  timeout: 600 * 1000,
};

export default defineConfig({
  testDir: REAL_CARDS ? './verify/real' : './verify',
  testIgnore: REAL_CARDS ? [] : ['real/**'],
  fullyParallel: false,
  workers: 1,
  retries: 0,
  reporter: 'list',
  outputDir: path.join(rootDir, 'target', 'verify-output'),
  use: {
    ...devices['Desktop Chrome'],
    baseURL: `http://127.0.0.1:${SERVER_PORT}`,
    viewport: { width: 1600, height: 900 },
    // Playwright hides scroll bars in headless Chromium. A player sees them, so the evidence
    // shows them too: a scroll bar that comes and goes is a bug to catch.
    launchOptions: { ignoreDefaultArgs: ['--hide-scrollbars'] },
    trace: 'off',
  },
  webServer: [
    ...(REAL_CARDS ? [] : [fakeScryfall]),
    {
      command:
        `cargo run --profile e2e -p mtg-server -- --port ${SERVER_PORT} --cache-dir ${cacheDir} ` +
        '--data-dir target/verify-data --runs-dir target/verify-runs' +
        (REAL_CARDS ? '' : ` --scryfall-api-base http://127.0.0.1:${FAKE_SCRYFALL_PORT}`),
      url: `http://127.0.0.1:${SERVER_PORT}/api/version`,
      cwd: '../..',
      reuseExistingServer: false,
      timeout: 600 * 1000,
    },
  ],
});
