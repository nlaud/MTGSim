import fs from 'node:fs';
import path from 'node:path';
import type { APIRequestContext } from '@playwright/test';
import { expect } from './fixtures';

export async function playReplay(
  serverUrl: string,
  serverDir: string,
  request: APIRequestContext,
  deckSlug: string,
  seats: number,
  decisions: number,
): Promise<string> {
  const res = await request.post('/api/games', {
    data: {
      deckSlugs: Array(seats).fill(deckSlug) as string[],
      seed: 100 + seats,
      config:
        seats === 2
          ? null
          : { startingLife: '20', startingHandSize: 7, maxHandSize: 7, playerCount: seats },
    },
  });
  expect(res.ok()).toBeTruthy();
  const { gameId } = (await res.json()) as { gameId: string };
  const ws = new WebSocket(
    `ws://${new URL(serverUrl).host}/api/games/${encodeURIComponent(gameId)}/ws?view=full`,
  );
  await new Promise<void>((resolve, reject) => {
    let count = 0;
    const timeout = setTimeout(() => {
      ws.close();
      reject(new Error(`Timed out after ${count.toString()} decisions`));
    }, 30000);
    ws.onmessage = (event) => {
      const msg = JSON.parse(event.data as string) as {
        type: string;
        decisionRequest?: { kind: string } | null;
      };
      if (msg.type !== 'fullView' || !msg.decisionRequest) return;
      const kind = msg.decisionRequest.kind;
      if (count >= decisions || (kind !== 'mulligan' && kind !== 'priority')) {
        clearTimeout(timeout);
        ws.close();
        resolve();
        return;
      }
      count++;
      const decision = kind === 'mulligan' ? { action: 'keep' } : { action: 'passPriority' };
      ws.send(JSON.stringify({ type: 'decision', decision }));
    };
    ws.onerror = () => {
      clearTimeout(timeout);
      reject(new Error('WebSocket connection error'));
    };
  });
  await new Promise((r) => setTimeout(r, 300));
  const replay = await request.get(`/api/games/${encodeURIComponent(gameId)}/replay`);
  expect(replay.ok()).toBeTruthy();
  const file = path.join(serverDir, `run-replay-${seats.toString()}seat.json`);
  fs.writeFileSync(file, await replay.text(), 'utf-8');
  return file;
}
