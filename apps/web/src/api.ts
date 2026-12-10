import type { TokenArtResponse } from './generated/TokenArtResponse';
import type { TokenDef } from './generated/TokenDef';
import type { ClientMessage } from './generated/ClientMessage';
import type { CreateGameRequest } from './generated/CreateGameRequest';
import type { CreateGameResponse } from './generated/CreateGameResponse';
import type { CreateReplayResponse } from './generated/CreateReplayResponse';
import type { GamePage } from './generated/GamePage';
import type { PackInfo } from './generated/PackInfo';
import type { ReplayFile } from './generated/ReplayFile';
import type { RenameRunRequest } from './generated/RenameRunRequest';
import type { ReplayFrameResponse } from './generated/ReplayFrameResponse';
import type { ReplayGameRequest } from './generated/ReplayGameRequest';
import type { RunStatus } from './generated/RunStatus';
import type { RunSummary } from './generated/RunSummary';
import type { StartRunRequest } from './generated/StartRunRequest';
import type { TimelineEntry } from './generated/TimelineEntry';
import type { ServerMessage } from './generated/ServerMessage';
import type { CardDetail } from './generated/CardDetail';
import type { CardNameSearchResult } from './generated/CardNameSearchResult';
import type { Filter } from './generated/Filter';
import type { CardStatusResponse } from './generated/CardStatusResponse';
import type { CreateDeckRequest } from './generated/CreateDeckRequest';
import type { DeckDetail } from './generated/DeckDetail';
import type { DeckSummary } from './generated/DeckSummary';
import type { FormatInfo } from './generated/FormatInfo';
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

export async function searchCards(
  q: string,
  limit = 20,
  filter: Filter | null = null,
): Promise<CardNameSearchResult[]> {
  const params = new URLSearchParams({ q, limit: String(limit) });
  if (filter !== null) {
    params.set('filter', JSON.stringify(filter));
  }
  const response = await fetch(`/api/cards/search?${params.toString()}`);
  if (!response.ok) {
    throw new Error(`Card search failed (${response.status.toString()})`);
  }
  return (await response.json()) as CardNameSearchResult[];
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

/** The formats a game can use, with their seat ranges, starting life and deck rules. */
export async function listFormats(): Promise<FormatInfo[]> {
  const response = await fetch('/api/formats');
  if (!response.ok) {
    throw new Error(`Failed to list formats: HTTP ${response.status.toString()}`);
  }
  return (await response.json()) as FormatInfo[];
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
  if (response.status === 400) {
    // The server refuses the decks or the format with a reason the player can act on.
    const body = (await response.json().catch(() => ({}))) as { error?: string };
    if (body.error) {
      throw new Error(`The game cannot start. ${body.error}.`);
    }
  }
  if (!response.ok) {
    throw await failure('Failed to create game', response);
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

/** A request that the server refused, with the HTTP status it answered. */
export class ApiError extends Error {
  readonly status: number;

  constructor(message: string, status: number) {
    super(message);
    this.name = 'ApiError';
    this.status = status;
  }
}

async function failure(what: string, response: Response): Promise<ApiError> {
  let detail = '';
  try {
    const body = (await response.json()) as { error?: string };
    detail = body.error ? ` - ${body.error}` : '';
  } catch {
    // The body is not JSON: the status is enough.
  }
  return new ApiError(`${what}: HTTP ${response.status.toString()}${detail}`, response.status);
}

export async function createReplaySession(file: ReplayFile): Promise<CreateReplayResponse> {
  const response = await fetch('/api/replays', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(file),
  });
  if (!response.ok) throw await failure('Failed to create replay session', response);
  return (await response.json()) as CreateReplayResponse;
}

/**
 * Uploads a `.json`, `.mtgr` or `.mtgpack` file. The server tells them apart by the header bytes.
 * A pack answers with its header and an id, any other file with a replay session.
 */
export async function uploadReplayFile(
  bytes: Blob | ArrayBuffer,
): Promise<CreateReplayResponse | PackInfo> {
  const response = await fetch('/api/replays', {
    method: 'POST',
    headers: { 'Content-Type': 'application/octet-stream' },
    body: bytes,
  });
  if (!response.ok) throw await failure('Failed to open the file', response);
  return (await response.json()) as CreateReplayResponse | PackInfo;
}

export function isPackInfo(response: CreateReplayResponse | PackInfo): response is PackInfo {
  return 'packId' in response;
}

/** Where a list of games comes from: a run folder on the server or an uploaded pack. */
export type GameSource = { kind: 'run'; name: string } | { kind: 'pack'; id: string };

export interface GameFilters {
  /** A seat number from 0, `none` for no single winner, or empty for any. */
  winner: string;
  turnsMin: string;
  turnsMax: string;
  /** `true`, `false` or empty for any. */
  capped: string;
  /** A deck index of the run's deck table, or empty for any. */
  deck: string;
  /** A deck index that another seat played against `deck`, or empty for any. */
  vs: string;
}

export const NO_GAME_FILTERS: GameFilters = {
  winner: '',
  turnsMin: '',
  turnsMax: '',
  capped: '',
  deck: '',
  vs: '',
};

function sourcePath(source: GameSource): string {
  return source.kind === 'run'
    ? `/api/runs/${encodeURIComponent(source.name)}`
    : `/api/packs/${encodeURIComponent(source.id)}`;
}

export async function fetchRuns(): Promise<RunSummary[]> {
  const response = await fetch('/api/runs');
  if (!response.ok) throw await failure('Failed to list runs', response);
  return (await response.json()) as RunSummary[];
}

/** The summary of a finished run, or the progress of a run the server plays. */
export async function fetchRunStatus(name: string): Promise<RunStatus> {
  const response = await fetch(`/api/runs/${encodeURIComponent(name)}/status`);
  if (!response.ok) throw await failure('Failed to read the run', response);
  return (await response.json()) as RunStatus;
}

/** Starts a run of the simulator on the server. */
export async function startRun(req: StartRunRequest): Promise<RunStatus> {
  const response = await fetch('/api/runs', {
    method: 'POST',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(req),
  });
  if (!response.ok) throw await failure('Failed to start the run', response);
  return (await response.json()) as RunStatus;
}

/** Asks a run that the server plays to stop. The games already started finish. */
export async function stopRun(name: string): Promise<void> {
  const response = await fetch(`/api/runs/${encodeURIComponent(name)}/stop`, { method: 'POST' });
  if (!response.ok) throw await failure('Failed to stop the run', response);
}

/** Renames a run folder. */
export async function renameRun(name: string, newName: string): Promise<void> {
  const body: RenameRunRequest = { name: newName };
  const response = await fetch(`/api/runs/${encodeURIComponent(name)}`, {
    method: 'PATCH',
    headers: { 'Content-Type': 'application/json' },
    body: JSON.stringify(body),
  });
  if (!response.ok) throw await failure('Failed to rename the run', response);
}

/** Deletes a run folder with its replays and statistics. */
export async function deleteRun(name: string): Promise<void> {
  const response = await fetch(`/api/runs/${encodeURIComponent(name)}`, { method: 'DELETE' });
  if (!response.ok) throw await failure('Failed to delete the run', response);
}

export async function fetchPackInfo(source: GameSource): Promise<PackInfo> {
  const response = await fetch(sourcePath(source));
  if (!response.ok) throw await failure('Failed to open the run', response);
  return (await response.json()) as PackInfo;
}

/** One page of games, with the filters applied on the server. */
export async function fetchGames(
  source: GameSource,
  filters: GameFilters,
  offset: number,
  limit: number,
  signal?: AbortSignal,
): Promise<GamePage> {
  const params = new URLSearchParams({ offset: offset.toString(), limit: limit.toString() });
  if (filters.winner) params.set('winner', filters.winner);
  if (filters.turnsMin) params.set('turns_min', filters.turnsMin);
  if (filters.turnsMax) params.set('turns_max', filters.turnsMax);
  if (filters.capped) params.set('capped', filters.capped);
  if (filters.deck) params.set('deck', filters.deck);
  if (filters.vs) params.set('vs', filters.vs);
  const init: RequestInit = signal ? { signal } : {};
  const response = await fetch(`${sourcePath(source)}/games?${params.toString()}`, init);
  if (!response.ok) throw await failure('Failed to list games', response);
  return (await response.json()) as GamePage;
}

/** Opens one game of a run or pack as a replay session. */
export async function openGame(source: GameSource, game: number): Promise<CreateReplayResponse> {
  const response = await fetch(`${sourcePath(source)}/games/${game.toString()}/open`, {
    method: 'POST',
  });
  if (!response.ok) throw await failure('Failed to open the game', response);
  return (await response.json()) as CreateReplayResponse;
}

/** The replay of a session as a JSON file, for taking over from a point. */
export async function fetchReplayFile(replayId: string): Promise<ReplayFile> {
  const response = await fetch(`/api/replays/${encodeURIComponent(replayId)}/file`);
  if (!response.ok) throw await failure('Failed to fetch the replay', response);
  return (await response.json()) as ReplayFile;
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
