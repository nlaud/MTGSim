import path from 'node:path';
import { defineConfig, devices } from '@playwright/test';
import {
  buildServers,
  defaultWorkers,
  fakeScryfallServer,
  type ServerOptions,
} from './e2e/servers';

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
// The workers of a run listen on the ports from this one up, one for each worker.
const SERVER_PORT = Number(process.env.VERIFY_SERVER_PORT ?? (REAL_CARDS ? '7840' : '7800'));
const FAKE_SCRYFALL_PORT = Number(process.env.VERIFY_FAKE_SCRYFALL_PORT ?? '7889');

const rootDir = path.resolve(import.meta.dirname, '../..');

buildServers();

// Only the main process names the run, so the folders never go away under a running server.
// The evidence folder (target/verify-evidence) is never cleaned here: each run gets its own,
// and the workers get its name through their environment.
if (process.env.TEST_WORKER_INDEX === undefined) {
  const stamp = new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19);
  process.env.VERIFY_RUN ??= stamp;
  if (REAL_CARDS) process.env.VERIFY_RUN += '-local-real-cards';
  console.log(
    `Evidence: ${path.join(rootDir, 'target', 'verify-evidence', process.env.VERIFY_RUN)}`,
  );
}

const serverOptions: ServerOptions = {
  basePort: SERVER_PORT,
  // The real card data is made by `cargo xtask cards-update` and shared by every worker.
  scryfallPort: REAL_CARDS ? null : FAKE_SCRYFALL_PORT,
  folder: 'verify-servers',
  ...(REAL_CARDS ? { cacheDir: path.join(rootDir, '.cache') } : {}),
};

export default defineConfig<{ serverOptions: ServerOptions }>({
  testDir: REAL_CARDS ? './verify/real' : './verify',
  testIgnore: REAL_CARDS ? [] : ['real/**'],
  // The journeys of a file build on each other and write one evidence folder for the file.
  fullyParallel: false,
  workers: defaultWorkers(),
  retries: 0,
  reporter: 'list',
  outputDir: path.join(rootDir, 'target', 'verify-output'),
  use: {
    ...devices['Desktop Chrome'],
    serverOptions,
    viewport: { width: 1600, height: 900 },
    // Playwright hides scroll bars in headless Chromium. A player sees them, so the evidence
    // shows them too: a scroll bar that comes and goes is a bug to catch.
    launchOptions: { ignoreDefaultArgs: ['--hide-scrollbars'] },
    trace: 'off',
  },
  webServer: REAL_CARDS ? [] : [fakeScryfallServer(FAKE_SCRYFALL_PORT)],
});
