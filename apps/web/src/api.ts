import type { TokenArtResponse } from './generated/TokenArtResponse';
import type { TokenDef } from './generated/TokenDef';
import type { ClientMessage } from './generated/ClientMessage';
import type { CreateGameRequest } from './generated/CreateGameRequest';
import type { CreateGameResponse } from './generated/CreateGameResponse';
import type { CreateReplayResponse } from './generated/CreateReplayResponse';
import type { ReplayFile } from './generated/ReplayFile';
import type { ReplayFrameResponse } from './generated/ReplayFrameResponse';
import type { ReplayGameRequest } from './generated/ReplayGameRequest';
import type { TimelineEntry } from './generated/TimelineEntry';
import type { ServerMessage } from './generated/ServerMessage';
import type { CardDetail } from './generated/CardDetail';
import type { CardStatusResponse } from './generated/CardStatusResponse';
import type { CreateDeckRequest } from './generated/CreateDeckRequest';
import type { DeckDetail } from './generated/DeckDetail';
import type { DeckSummary } from './generated/DeckSummary';
import type { LookupCardRequest } from './generated/LookupCardRequest';
import type { SaveDeckRequest } from './generated/SaveDeckRequest';
import type { ValidateDeckRequest } from './generated/ValidateDeckRequest';
import type { ValidationReport } from './generated/ValidationReport';
import type { VersionResponse } from './generated/VersionResponse';
import { withCharacteristicsInPlay } from './components/table/typesInPlay';

export async function fetchEngineVersion(): Promise<string> {
  const response = await fetch('/api/version');
  if (!response.ok) {
    throw new Error(`Failed to fetch engine version: HTTP ${response.status.toString()}`);
  }
  const data = (await response.json()) as VersionResponse;
  return data.engineVersion;
}

/** A status request that takes longer than this counts as failed, so a poll never hangs. */
const STATUS_TIMEOUT_MS = 10_000;

export async function fetchCardStatus(): Promise<CardStatusResponse> {
  const response = await fetch('/api/cards/status', {
    signal: AbortSignal.timeout(STATUS_TIMEOUT_MS),
  });
  if (!response.ok) {
    throw new Error(`Failed to fetch card status: HTTP ${response.status.toString()}`);
  }
  return (await response.json()) as CardStatusResponse;
}

export async function triggerCardUpdate(): Promise<void> {
  const response = await fetch('/api/cards/update', { method: 'POST' });
  if (!response.ok && response.status !== 202) {
    throw new Error(`Failed to trigger card update: HTTP ${response.status.toString()}`);
  }
}

export async function lookupCard(req: LookupCardRequest): Promise<CardDetail | null> {
  const response = await fetch('/api/cards/lookup', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(req),
  });
  if (response.status === 404) {
    return null;
  }
  if (!response.ok) {
    throw new Error(`Failed to lookup card: HTTP ${response.status.toString()}`);
  }
  return (await response.json()) as CardDetail;
}

export async function fetchCardDetail(oracleId: string): Promise<CardDetail> {
  const response = await fetch(`/api/cards/${encodeURIComponent(oracleId)}`);
  if (!response.ok) {
    throw new Error(`Failed to fetch card detail: HTTP ${response.status.toString()}`);
  }
  return (await response.json()) as CardDetail;
}

/** Finds the Scryfall printing whose art shows a token, or null when no token card fits. */
export async function fetchTokenArt(token: TokenDef): Promise<string | null> {
  const response = await fetch('/api/tokens/art', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(token),
  });
  if (!response.ok) {
    throw new Error(`Failed to fetch token art: HTTP ${response.status.toString()}`);
  }
  return ((await response.json()) as TokenArtResponse).printingId;
}

export async function validateDeck(req: ValidateDeckRequest): Promise<ValidationReport> {
  const response = await fetch('/api/decks/validate', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(req),
  });
  if (!response.ok) {
    throw new Error(`Failed to validate deck: HTTP ${response.status.toString()}`);
  }
  return (await response.json()) as ValidationReport;
}

export async function listDecks(): Promise<DeckSummary[]> {
  const response = await fetch('/api/decks');
  if (!response.ok) {
    throw new Error(`Failed to list decks: HTTP ${response.status.toString()}`);
  }
  return (await response.json()) as DeckSummary[];
}

export async function createDeck(req: CreateDeckRequest): Promise<DeckDetail> {
  const response = await fetch('/api/decks', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(req),
  });
  if (!response.ok) {
    const errorBody = await response.text();
    throw new Error(`Failed to create deck: HTTP ${response.status.toString()} ${errorBody}`);
  }
  return (await response.json()) as DeckDetail;
}

export async function getDeck(slug: string): Promise<DeckDetail | null> {
  const response = await fetch(`/api/decks/${encodeURIComponent(slug)}`);
  if (response.status === 404) {
    return null;
  }
  if (!response.ok) {
    throw new Error(`Failed to get deck: HTTP ${response.status.toString()}`);
  }
  return (await response.json()) as DeckDetail;
}

export async function saveDeck(slug: string, req: SaveDeckRequest): Promise<DeckDetail> {
  const response = await fetch(`/api/decks/${encodeURIComponent(slug)}`, {
    method: 'PUT',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(req),
  });
  if (!response.ok) {
    const errorBody = await response.text();
    throw new Error(`Failed to save deck: HTTP ${response.status.toString()} ${errorBody}`);
  }
  return (await response.json()) as DeckDetail;
}

export async function duplicateDeck(slug: string): Promise<DeckDetail> {
  const response = await fetch(`/api/decks/${encodeURIComponent(slug)}/duplicate`, {
    method: 'POST',
  });
  if (!response.ok) {
    const errorBody = await response.text();
    throw new Error(`Failed to duplicate deck: HTTP ${response.status.toString()} ${errorBody}`);
  }
  return (await response.json()) as DeckDetail;
}

export async function deleteDeck(slug: string): Promise<void> {
  const response = await fetch(`/api/decks/${encodeURIComponent(slug)}`, {
    method: 'DELETE',
  });
  if (!response.ok) {
    const errorBody = await response.text();
    throw new Error(`Failed to delete deck: HTTP ${response.status.toString()} ${errorBody}`);
  }
}

/**
 * The version of the card image URLs. A browser keeps a card image for a year without asking
 * the server again, so a new version makes every browser fetch each image again. Version 2
 * drops the images that a download race once saved under the wrong card.
 */
const IMAGE_URL_VERSION = 2;

export function cardImageUrl(
  printingId: string,
  face: number,
  size: 'grid' | 'display' | 'full' | 'art',
): string {
  const path = `/api/images/${encodeURIComponent(printingId)}/${face.toString()}/${size}`;
  return `${path}?v=${IMAGE_URL_VERSION.toString()}`;
}

export async function createGame(req: CreateGameRequest): Promise<string> {
  const response = await fetch('/api/games', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(req),
  });
  if (!response.ok) {
    const errText = await response.text();
    throw new Error(`Failed to create game: HTTP ${response.status.toString()} - ${errText}`);
  }
  return ((await response.json()) as CreateGameResponse).gameId;
}

export async function fetchGameReplay(gameId: string): Promise<ReplayFile> {
  const response = await fetch(`/api/games/${encodeURIComponent(gameId)}/replay`);
  if (!response.ok) {
    throw new Error(`Failed to fetch replay: HTTP ${response.status.toString()}`);
  }
  return (await response.json()) as ReplayFile;
}

/** Starts a new game from a replay file, stopping after `upto` decisions when given. */
export async function startReplayGame(req: ReplayGameRequest): Promise<string> {
  const response = await fetch('/api/games/replay', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(req),
  });
  if (!response.ok) {
    throw new Error(`Failed to start replay: HTTP ${response.status.toString()}`);
  }
  return ((await response.json()) as CreateGameResponse).gameId;
}

/** Opens the game socket for one seat (by index) or the full-information view. */
export function openGameSocket(gameId: string, view: number | 'full'): WebSocket {
  const scheme = location.protocol === 'https:' ? 'wss' : 'ws';
  const url = `${scheme}://${location.host}/api/games/${encodeURIComponent(gameId)}/ws?view=${view.toString()}`;
  return new WebSocket(url);
}

export function parseServerMessage(data: string): ServerMessage {
  const message = JSON.parse(data) as ServerMessage;
  // The Sandbox view carries the types of each permanent beside the permanents.
  if (message.type === 'fullView')
    return { ...message, view: withCharacteristicsInPlay(message.view) };
  return message;
}

export function encodeClientMessage(message: ClientMessage): string {
  return JSON.stringify(message);
}

export async function createReplaySession(file: ReplayFile): Promise<CreateReplayResponse> {
  const response = await fetch('/api/replays', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(file),
  });
  if (!response.ok) {
    const errText = await response.text();
    throw new Error(
      `Failed to create replay session: HTTP ${response.status.toString()} - ${errText}`,
    );
  }
  return (await response.json()) as CreateReplayResponse;
}

export async function fetchReplayTimeline(replayId: string): Promise<TimelineEntry[]> {
  const response = await fetch(`/api/replays/${encodeURIComponent(replayId)}/timeline`);
  if (!response.ok) {
    throw new Error(`Failed to fetch replay timeline: HTTP ${response.status.toString()}`);
  }
  return (await response.json()) as TimelineEntry[];
}

export async function fetchReplayFrame(
  replayId: string,
  at: number,
  view: 'full' | number,
): Promise<ReplayFrameResponse> {
  const viewParam = view === 'full' ? 'full' : view.toString();
  const response = await fetch(
    `/api/replays/${encodeURIComponent(replayId)}/frame?at=${at.toString()}&view=${viewParam}`,
  );
  if (!response.ok) {
    throw new Error(`Failed to fetch replay frame: HTTP ${response.status.toString()}`);
  }
  return (await response.json()) as ReplayFrameResponse;
}
