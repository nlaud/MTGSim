import { execFileSync } from 'node:child_process';
import os from 'node:os';
import path from 'node:path';

export const ROOT = path.resolve(import.meta.dirname, '../../..');

export interface ServerOptions {
  basePort: number;
  scryfallPort: number | null;
  folder: string;
  cacheDir?: string;
}

export type CardData = 'synced' | 'none';

export function binary(name: 'mtg-server' | 'fake-scryfall' | 'pack_replays'): string {
  const file = process.platform === 'win32' ? `${name}.exe` : name;
  return path.join(ROOT, 'target', 'e2e', ...(name === 'pack_replays' ? ['examples'] : []), file);
}

export function defaultWorkers(): number {
  const fromEnv = Number(process.env.E2E_WORKERS);
  if (Number.isInteger(fromEnv) && fromEnv > 0) return fromEnv;
  return Math.min(6, Math.max(1, Math.floor(os.availableParallelism() / 2)));
}

export function buildServers(): void {
  if (process.env.E2E_PREBUILT || process.env.TEST_WORKER_INDEX !== undefined) return;
  execFileSync(
    'cargo',
    [
      'build',
      '--profile',
      'e2e',
      '-p',
      'fake-scryfall',
      '-p',
      'mtg-server',
      '--bins',
      '--examples',
    ],
    { cwd: ROOT, stdio: 'inherit' },
  );
}

export function fakeScryfallServer(port: number) {
  return {
    command: `"${binary('fake-scryfall')}" --port ${port.toString()}`,
    url: `http://127.0.0.1:${port.toString()}/bulk-data`,
    cwd: ROOT,
    reuseExistingServer: false,
    timeout: 60 * 1000,
  };
}
