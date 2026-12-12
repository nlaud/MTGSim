import { execFileSync } from 'node:child_process';
import os from 'node:os';
import path from 'node:path';

export const ROOT = path.resolve(import.meta.dirname, '../../..');

/** Where the servers of a run listen and keep their data. The config sets it. */
export interface ServerOptions {
  /** The port of worker 0. Worker N listens on `basePort + N`. */
  basePort: number;
  /** The port of the fake Scryfall, or null when the cards come from a cache that is already filled. */
  scryfallPort: number | null;
  /** The folder under `target` that holds one folder for each worker (`w0`, `w1`, ...). */
  folder: string;
  /** A card cache that every worker reads. Without it, each worker has its own. */
  cacheDir?: string;
}

/** `none` leaves the card database empty, as on the first run of the app. */
export type CardData = 'synced' | 'none';

/** A program that `cargo build --profile e2e` made. `pack_replays` is an example of mtg-server. */
export function binary(name: 'mtg-server' | 'fake-scryfall' | 'pack_replays'): string {
  const file = process.platform === 'win32' ? `${name}.exe` : name;
  return path.join(ROOT, 'target', 'e2e', ...(name === 'pack_replays' ? ['examples'] : []), file);
}

/**
 * How many workers a run starts. Each worker is a browser and a server, so a worker costs about
 * a core and a gigabyte: half the cores, and at most 6.
 */
export function defaultWorkers(): number {
  const fromEnv = Number(process.env.E2E_WORKERS);
  if (Number.isInteger(fromEnv) && fromEnv > 0) return fromEnv;
  return Math.min(6, Math.max(1, Math.floor(os.availableParallelism() / 2)));
}

/**
 * Builds the servers once, before any worker starts. CI builds them in an earlier job and sets
 * E2E_PREBUILT, so a test job needs no Rust toolchain.
 */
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

/** The one fake Scryfall of a run. It never changes, so every worker's server reads from it. */
export function fakeScryfallServer(port: number) {
  return {
    command: `"${binary('fake-scryfall')}" --port ${port.toString()}`,
    url: `http://127.0.0.1:${port.toString()}/bulk-data`,
    cwd: ROOT,
    // Always start fresh servers: a dev server on this port has other data and flags.
    reuseExistingServer: false,
    timeout: 60 * 1000,
  };
}
