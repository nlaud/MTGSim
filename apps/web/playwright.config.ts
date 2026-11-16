import { defineConfig, devices } from '@playwright/test';

export default defineConfig({
  testDir: './e2e',
  fullyParallel: true,
  forbidOnly: Boolean(process.env.CI),
  retries: process.env.CI ? 2 : 0,
  ...(process.env.CI ? { workers: 1 } : {}),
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
  webServer: {
    command: 'cargo run -p mtg-server -- --port 7878',
    url: 'http://127.0.0.1:7878/api/version',
    cwd: '../..',
    reuseExistingServer: !process.env.CI,
    timeout: 120 * 1000,
  },
});
