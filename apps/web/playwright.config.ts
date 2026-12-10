import fs from 'node:fs';
import path from 'node:path';
import { defineConfig, devices } from '@playwright/test';

// The tests use environment ports when set to avoid clashes with other worktrees.
const SERVER_PORT = process.env.E2E_SERVER_PORT ?? '7898';
const FAKE_SCRYFALL_PORT = process.env.E2E_FAKE_SCRYFALL_PORT ?? '7899';

// Clean temporary e2e cache and data folders before starting servers.
const rootDir = path.resolve(import.meta.dirname, '../..');
const cacheDir = path.join(rootDir, 'target', 'e2e-cache');
const dataDir = path.join(rootDir, 'target', 'e2e-data');
const runsDir = path.join(rootDir, 'target', 'e2e-runs');

// Each worker loads this file too, and a new worker starts after a failed test: only the main
// process cleans, so the folders never go away under a running server. A folder that cannot
// be removed (a file still locked on Windows) stops the run instead of leaving stale data.
if (process.env.TEST_WORKER_INDEX === undefined) {
  for (const dir of [cacheDir, dataDir, runsDir]) {
    fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
    fs.mkdirSync(dir, { recursive: true });
  }
}

export default defineConfig({
  testDir: './e2e',
  fullyParallel: false, // Run in sequence so first-run tests and persistence don't conflict
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 2 : 0,
  workers: 1,
  reporter: 'list',
  use: {
    baseURL: `http://127.0.0.1:${SERVER_PORT}`,
    trace: 'off',
  },
  projects: [
    // The deck manager tests start with no card data, so they run before every other test,
    // whatever the file names.
    {
      name: 'first-run',
      testMatch: /deck_manager\.spec\.ts/,
      use: { ...devices['Desktop Chrome'] },
    },
    {
      name: 'chromium',
      testIgnore: /deck_manager\.spec\.ts/,
      dependencies: ['first-run'],
      use: { ...devices['Desktop Chrome'] },
    },
  ],
  webServer: [
    {
      command: `cargo run --profile e2e -p fake-scryfall -- --port ${FAKE_SCRYFALL_PORT}`,
      url: `http://127.0.0.1:${FAKE_SCRYFALL_PORT}/bulk-data`,
      cwd: '../..',
      // Always start fresh servers: a dev server on these ports has other data and flags.
      reuseExistingServer: false,
      // A first run compiles the servers, which can take minutes.
      timeout: 600 * 1000,
    },
    {
      command: `cargo run --profile e2e -p mtg-server -- --port ${SERVER_PORT} --cache-dir target/e2e-cache --data-dir target/e2e-data --runs-dir target/e2e-runs --scryfall-api-base http://127.0.0.1:${FAKE_SCRYFALL_PORT}`,
      url: `http://127.0.0.1:${SERVER_PORT}/api/version`,
      cwd: '../..',
      // Always start fresh servers: a dev server on these ports has other data and flags.
      reuseExistingServer: false,
      // A first run compiles the servers, which can take minutes.
      timeout: 600 * 1000,
    },
  ],
});
