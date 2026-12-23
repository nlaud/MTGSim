import path from 'node:path';
import { defineConfig, devices } from '@playwright/test';
import {
  buildServers,
  defaultWorkers,
  fakeScryfallServer,
  type ServerOptions,
} from './e2e/servers';
import { sweepOldRecordings } from './verify/files';

const REAL_CARDS = process.env.VERIFY_REAL_CARDS === '1';
const SERVER_PORT = Number(process.env.VERIFY_SERVER_PORT ?? (REAL_CARDS ? '7840' : '7800'));
const FAKE_SCRYFALL_PORT = Number(process.env.VERIFY_FAKE_SCRYFALL_PORT ?? '7889');

const rootDir = path.resolve(import.meta.dirname, '../..');

buildServers();

if (process.env.TEST_WORKER_INDEX === undefined) {
  sweepOldRecordings();
  const stamp = new Date().toISOString().replace(/[:.]/g, '-').slice(0, 19);
  process.env.VERIFY_RUN ??= stamp;
  if (REAL_CARDS) process.env.VERIFY_RUN += '-local-real-cards';
  console.log(
    `Evidence: ${path.join(rootDir, 'target', 'verify-evidence', process.env.VERIFY_RUN)}`,
  );
}

const serverOptions: ServerOptions = {
  basePort: SERVER_PORT,
  scryfallPort: REAL_CARDS ? null : FAKE_SCRYFALL_PORT,
  folder: 'verify-servers',
  ...(REAL_CARDS ? { cacheDir: path.join(rootDir, '.cache') } : {}),
};

export default defineConfig<{ serverOptions: ServerOptions }>({
  testDir: REAL_CARDS ? './verify/real' : './verify',
  testIgnore: REAL_CARDS ? [] : ['real/**'],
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
  projects: [
    { name: 'journeys', testMatch: '**/*.spec.ts' },
    {
      name: 'videos',
      testMatch: '**/*.video.ts',
      fullyParallel: true,
      use: { actionTimeout: 15_000, screenshot: 'only-on-failure' },
    },
  ],
  webServer: REAL_CARDS ? [] : [fakeScryfallServer(FAKE_SCRYFALL_PORT)],
});
