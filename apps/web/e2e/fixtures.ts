import { execFileSync, spawn, type ChildProcess } from 'node:child_process';
import fs from 'node:fs';
import path from 'node:path';
import { test as base, expect } from '@playwright/test';
import { ROOT, binary, type CardData, type ServerOptions } from './servers';

export { expect };

interface WorkerFixtures {
  serverOptions: ServerOptions;
  cardData: CardData;
  /** The folder of this worker's server: its `cache`, `data` and `runs`, and its log. */
  serverDir: string;
  serverUrl: string;
}

async function waitFor(url: string, server: ChildProcess, log: string): Promise<void> {
  const deadline = Date.now() + 60_000;
  while (Date.now() < deadline) {
    if (server.exitCode !== null) break;
    try {
      if ((await fetch(url)).ok) return;
    } catch {
      // The server is not listening yet.
    }
    await new Promise((resolve) => {
      setTimeout(resolve, 50);
    });
  }
  throw new Error(
    `The mtg-server did not start. Its log (${log}):\n${fs.readFileSync(log, 'utf8')}`,
  );
}

/** Loads the fake Scryfall cards into the card database and waits until it is ready. */
async function syncCards(url: string): Promise<void> {
  await fetch(`${url}/api/cards/update`, { method: 'POST' });
  const deadline = Date.now() + 60_000;
  while (Date.now() < deadline) {
    const status = (await (await fetch(`${url}/api/cards/status`)).json()) as { state: string };
    if (status.state === 'ready') return;
    await new Promise((resolve) => {
      setTimeout(resolve, 50);
    });
  }
  throw new Error('The card data never became ready');
}

function hasEnded(server: ChildProcess): boolean {
  return server.exitCode !== null || server.signalCode !== null;
}

async function stop(server: ChildProcess): Promise<void> {
  if (hasEnded(server) || server.pid === undefined) return;
  const exited = new Promise<void>((resolve) => server.once('exit', resolve));
  try {
    if (process.platform === 'win32') {
      // Kills the process tree: the server starts programs of its own.
      execFileSync('taskkill', ['/pid', server.pid.toString(), '/t', '/f'], { stdio: 'ignore' });
    } else {
      process.kill(-server.pid, 'SIGTERM');
    }
  } catch (error) {
    // The server ended on its own between the check and the kill.
    if (!hasEnded(server)) throw error;
    return;
  }
  await exited;
}

/**
 * The test of every e2e spec and verify journey. Each worker starts its own mtg-server from the
 * program that `cargo build --profile e2e` made, with its own card, data and run folders, so
 * workers share nothing and their tests run side by side. The fake Scryfall is read-only, so
 * one copy of it serves every worker (the config starts it).
 */
export const test = base.extend<object, WorkerFixtures>({
  serverOptions: [
    { basePort: 7900, scryfallPort: 7899, folder: 'e2e-servers' },
    { option: true, scope: 'worker' },
  ],
  cardData: ['synced', { option: true, scope: 'worker' }],
  serverDir: [
    async ({ serverOptions }, provide, workerInfo) => {
      const dir = path.join(
        ROOT,
        'target',
        serverOptions.folder,
        `w${workerInfo.parallelIndex.toString()}`,
      );
      fs.rmSync(dir, { recursive: true, force: true, maxRetries: 10, retryDelay: 200 });
      for (const sub of ['cache', 'data', 'runs'])
        fs.mkdirSync(path.join(dir, sub), { recursive: true });
      await provide(dir);
    },
    { scope: 'worker' },
  ],
  serverUrl: [
    async ({ serverOptions, cardData, serverDir: dir }, provide, workerInfo) => {
      const { basePort, scryfallPort, cacheDir } = serverOptions;
      const port = basePort + workerInfo.parallelIndex;
      const url = `http://127.0.0.1:${port.toString()}`;
      const log = path.join(dir, 'server.log');
      const args = [
        '--port',
        port.toString(),
        '--cache-dir',
        cacheDir ?? path.join(dir, 'cache'),
        '--data-dir',
        path.join(dir, 'data'),
        '--runs-dir',
        path.join(dir, 'runs'),
        ...(scryfallPort === null
          ? []
          : ['--scryfall-api-base', `http://127.0.0.1:${scryfallPort.toString()}`]),
      ];
      const logFd = fs.openSync(log, 'w');
      const server = spawn(binary('mtg-server'), args, {
        cwd: ROOT,
        stdio: ['ignore', logFd, logFd],
        detached: process.platform !== 'win32',
      });
      try {
        await waitFor(`${url}/api/version`, server, log);
        if (cardData === 'synced' && scryfallPort !== null) await syncCards(url);
        await provide(url);
      } finally {
        await stop(server);
        fs.closeSync(logFd);
      }
    },
    { scope: 'worker', auto: true },
  ],
  baseURL: async ({ serverUrl }, provide) => {
    await provide(serverUrl);
  },
});
