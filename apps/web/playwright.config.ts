import fs from 'node:fs';
import path from 'node:path';
import { defineConfig, devices } from '@playwright/test';

// Clean temporary e2e cache and data folders before starting servers
const rootDir = path.resolve(import.meta.dirname, '../..');
const cacheDir = path.join(rootDir, 'target', 'e2e-cache');
const dataDir = path.join(rootDir, 'target', 'e2e-data');

try {
  if (fs.existsSync(cacheDir)) {
    fs.rmSync(cacheDir, { recursive: true, force: true });
  }
  if (fs.existsSync(dataDir)) {
    fs.rmSync(dataDir, { recursive: true, force: true });
  }
  fs.mkdirSync(cacheDir, { recursive: true });
  fs.mkdirSync(dataDir, { recursive: true });
} catch {
  // Ignore cleanup errors
}

export default defineConfig({
  testDir: './e2e',
  fullyParallel: false, // Run in sequence so first-run tests and persistence don't conflict
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 2 : 0,
  workers: 1,
  reporter: 'list',
  use: {
    baseURL: 'http://127.0.0.1:7878',
    trace: 'off',
  },
  projects: [
    {
      name: 'chromium',
      use: { ...devices['Desktop Chrome'] },
    },
  ],
  webServer: [
    {
      command: 'cargo run -p fake-scryfall -- --port 7879',
      url: 'http://127.0.0.1:7879/bulk-data',
      cwd: '../..',
      // Always start fresh servers: a dev server on these ports has other data and flags.
      reuseExistingServer: false,
      timeout: 120 * 1000,
    },
    {
      command:
        'cargo run -p mtg-server -- --port 7878 --cache-dir target/e2e-cache --data-dir target/e2e-data --scryfall-api-base http://127.0.0.1:7879',
      url: 'http://127.0.0.1:7878/api/version',
      cwd: '../..',
      // Always start fresh servers: a dev server on these ports has other data and flags.
      reuseExistingServer: false,
      timeout: 120 * 1000,
    },
  ],
});
