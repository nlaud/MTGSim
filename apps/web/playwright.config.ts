import { defineConfig, devices } from '@playwright/test';
import {
  buildServers,
  defaultWorkers,
  fakeScryfallServer,
  type ServerOptions,
} from './e2e/servers';
import type { CardData } from './e2e/servers';

// The tests use environment ports when set to avoid clashes with other worktrees. The workers
// of a run listen on the ports from E2E_SERVER_PORT up, one for each worker.
const SERVER_PORT = Number(process.env.E2E_SERVER_PORT ?? '7900');
const FAKE_SCRYFALL_PORT = Number(process.env.E2E_FAKE_SCRYFALL_PORT ?? '7899');

buildServers();

const serverOptions: ServerOptions = {
  basePort: SERVER_PORT,
  scryfallPort: FAKE_SCRYFALL_PORT,
  folder: 'e2e-servers',
};

export default defineConfig<{ serverOptions: ServerOptions; cardData: CardData }>({
  testDir: './e2e',
  // Every worker has its own mtg-server (e2e/fixtures.ts), so tests share nothing across workers.
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 2 : 0,
  workers: defaultWorkers(),
  reporter: 'list',
  use: {
    ...devices['Desktop Chrome'],
    serverOptions,
    trace: 'off',
  },
  webServer: [fakeScryfallServer(FAKE_SCRYFALL_PORT)],
});
