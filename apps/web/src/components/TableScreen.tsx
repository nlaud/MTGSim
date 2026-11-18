import { useCallback, useEffect, useRef, useState } from 'react';
import { useSearchParams } from 'react-router-dom';
import {
  encodeClientMessage,
  fetchCardDetail,
  fetchGameReplay,
  openGameSocket,
  parseServerMessage,
  startReplayGame,
} from '../api';
import type { CardDetail } from '../generated/CardDetail';
import type { Decision } from '../generated/Decision';
import type { DecisionRequest } from '../generated/DecisionRequest';
import type { FullView } from '../generated/FullView';
import type { Group } from '../generated/Group';
import type { GroupId } from '../generated/GroupId';
import type { GroupView } from '../generated/GroupView';
import type { SeatView } from '../generated/SeatView';
import type { TokenDef } from '../generated/TokenDef';
import type { ZoneId } from '../generated/ZoneId';
import { CardZoom } from './table/CardZoom';
import { GameLogPanel } from './table/GameLogPanel';
import { HandArea } from './table/HandArea';
import { MovePopover } from './table/MovePopover';
import { NewGameForm } from './table/NewGameForm';
import { PassPriorityControl } from './table/PassPriorityControl';
import { SandboxPanel } from './table/SandboxPanel';
import { SeatBattlefield } from './table/SeatBattlefield';
import { SecondBar } from './table/SecondBar';
import { StackPanel } from './table/StackPanel';
import { shouldAutoPass, useFullControlToggle } from './table/priority';
import { canShowEachCard, orderMatchesHand, reconcileHandOrder } from './table/handOrder';
import { sumQty } from './cardStackUtils';
import type { MovePopoverState, PointOfView, ZoomState } from './table/types';
import './table/table.css';

/** Serial numbers for card keys that only live for one render. */
function serialFrom(start: number): () => number {
  let next = start;
  return () => next++;
}

interface ActiveGameScreenProps {
  gameId: string;
  onError: (msg: string) => void;
  onSwitchGame: (newGameId: string) => void;
}

function ActiveGameScreen({ gameId, onError, onSwitchGame }: ActiveGameScreenProps) {
  const [pov, setPov] = useState<PointOfView>(0);

  // Game Views
  const [fullView, setFullView] = useState<FullView | null>(null);
  const [fullRequest, setFullRequest] = useState<DecisionRequest | null>(null);
  const [seatViews, setSeatViews] = useState<Record<number, SeatView>>({});
  const [seatRequests, setSeatRequests] = useState<Record<number, DecisionRequest | null>>({});

  // Decision index tracking to ignore stale messages
  const latestDecisionIndexRef = useRef<number>(0);

  // Full control (Control+Shift) stops auto pass, so the player gets every priority.
  // The socket handler reads it through a ref.
  const [fullControl, toggleFullControl] = useFullControlToggle();
  const fullControlRef = useRef(fullControl);
  useEffect(() => {
    fullControlRef.current = fullControl;
  }, [fullControl]);

  // The order of each seat's hand, one key per card. The engine keeps hands unordered,
  // so the order lives here and survives point-of-view changes. The ref mirrors the
  // state so socket handlers can update it in place.
  const [handOrders, setHandOrders] = useState<Record<number, string[]>>({});
  const handOrdersRef = useRef<Record<number, string[]>>({});
  const leavingKeysRef = useRef<Record<number, Set<string>>>({});
  const nextCardSerialRef = useRef(0);

  /** Brings every known hand order up to date with the hands in a view. */
  const syncHandOrders = useCallback((view: FullView | SeatView) => {
    let changed = false;
    const orders = { ...handOrdersRef.current };
    for (const player of view.players) {
      if (!('hand' in player) || !Array.isArray(player.hand)) {
        continue;
      }
      const groups = player.hand.map((g) => ({ id: g.id, qty: g.qty }));
      const previous = orders[player.seat] ?? [];
      if (orderMatchesHand(previous, groups)) {
        continue;
      }
      const leaving = leavingKeysRef.current[player.seat] ?? new Set<string>();
      const next = reconcileHandOrder(previous, groups, leaving, () => nextCardSerialRef.current++);
      if (next) {
        orders[player.seat] = next;
        // Keys that left the hand are done; drop them from the leaving list.
        leavingKeysRef.current[player.seat] = new Set([...leaving].filter((k) => next.includes(k)));
      } else {
        // eslint-disable-next-line @typescript-eslint/no-dynamic-delete
        delete orders[player.seat];
      }
      changed = true;
    }
    if (changed) {
      handOrdersRef.current = orders;
      setHandOrders(orders);
    }
  }, []);

  const reorderHand = (seat: number, order: string[]) => {
    handOrdersRef.current = { ...handOrdersRef.current, [seat]: order };
    setHandOrders(handOrdersRef.current);
  };

  const markCardsLeaving = (seat: number, keys: string[]) => {
    leavingKeysRef.current[seat] = new Set([...(leavingKeysRef.current[seat] ?? []), ...keys]);
  };

  // Card cache
  const [cardCache, setCardCache] = useState<Record<string, CardDetail>>({});
  const fetchedCardsRef = useRef<Set<string>>(new Set());

  // Interactive UI state
  const [zoomState, setZoomState] = useState<ZoomState | null>(null);
  const [movePopover, setMovePopover] = useState<MovePopoverState | null>(null);
  const fieldRef = useRef<HTMLDivElement | null>(null);

  // Sockets container
  const socketsRef = useRef<{
    full: WebSocket | null;
    seats: Map<number, WebSocket>;
  }>({
    full: null,
    seats: new Map(),
  });

  // Extract oracle IDs from a group and trigger fetch
  const extractOracleId = useCallback((g: GroupView | Group) => {
    const kind = g.state.kind;
    if (kind?.kind === 'card') {
      const oracleId = kind.value;
      if (!fetchedCardsRef.current.has(oracleId)) {
        fetchedCardsRef.current.add(oracleId);
        fetchCardDetail(oracleId)
          .then((detail) => {
            setCardCache((prev) => ({ ...prev, [oracleId]: detail }));
          })
          .catch(() => {
            // Non-critical if fetch fails
          });
      }
    }
  }, []);

  // Inspect views for any new oracle IDs
  const inspectCardIds = useCallback(
    (view: FullView | SeatView) => {
      view.battlefield.forEach(extractOracleId);
      view.stack.forEach(extractOracleId);
      view.exile.forEach(extractOracleId);
      for (const p of view.players) {
        p.graveyard.forEach(extractOracleId);
        if ('hand' in p && Array.isArray(p.hand)) {
          p.hand.forEach(extractOracleId);
        }
        if ('library' in p && Array.isArray(p.library)) {
          p.library.forEach(extractOracleId);
        }
      }
    },
    [extractOracleId],
  );

  useEffect(() => {
    const sockets = socketsRef.current;
    const fullWs = openGameSocket(gameId, 'full');
    sockets.full = fullWs;

    fullWs.onmessage = (e) => {
      try {
        const msg = parseServerMessage(e.data as string);
        if (msg.type === 'error') {
          onError(msg.message);
          return;
        }
        if (msg.type === 'fullView') {
          if (msg.view.decisionIndex < latestDecisionIndexRef.current) {
            return; // Ignore stale message
          }
          latestDecisionIndexRef.current = Math.max(
            latestDecisionIndexRef.current,
            msg.view.decisionIndex,
          );

          setFullView(msg.view);
          setFullRequest(msg.decisionRequest);
          inspectCardIds(msg.view);
          syncHandOrders(msg.view);

          // Follow the decision: a seat view switches to the seat that must decide next,
          // unless auto pass is about to pass for that seat. Sandbox keeps its view.
          const request = msg.decisionRequest;
          if (request && 'seat' in request && !shouldAutoPass(request, fullControlRef.current)) {
            setPov((current) => (current === 'sandbox' ? current : request.seat));
          }

          // Ensure seat sockets are opened for each player
          const playerCount = msg.view.players.length;
          for (let s = 0; s < playerCount; s++) {
            if (!sockets.seats.has(s)) {
              const seatWs = openGameSocket(gameId, s);
              sockets.seats.set(s, seatWs);

              seatWs.onmessage = (event) => {
                try {
                  const sMsg = parseServerMessage(event.data as string);
                  if (sMsg.type === 'seatView') {
                    if (sMsg.view.decisionIndex < latestDecisionIndexRef.current) {
                      return; // Stale message
                    }
                    latestDecisionIndexRef.current = Math.max(
                      latestDecisionIndexRef.current,
                      sMsg.view.decisionIndex,
                    );
                    setSeatViews((prev) => ({ ...prev, [s]: sMsg.view }));
                    setSeatRequests((prev) => ({ ...prev, [s]: sMsg.decisionRequest }));
                    inspectCardIds(sMsg.view);
                    syncHandOrders(sMsg.view);
                  }
                } catch {
                  // Ignore parse errors
                }
              };
            }
          }
        }
      } catch {
        // Ignore parse errors
      }
    };

    fullWs.onerror = () => {
      onError('Connection error. Server may not know this game.');
    };

    return () => {
      if (sockets.full) {
        sockets.full.close();
        sockets.full = null;
      }
      for (const ws of sockets.seats.values()) {
        ws.close();
      }
      sockets.seats.clear();
    };
  }, [gameId, inspectCardIds, onError, syncHandOrders]);

  // Determine active decision request across views
  const activeRequest: DecisionRequest | null =
    fullRequest ?? Object.values(seatRequests).find(Boolean) ?? null;

  // Active view based on point of view
  const currentView: FullView | SeatView | null =
    pov === 'sandbox' ? fullView : (seatViews[pov] ?? fullView);

  // Player names
  const playerCount = currentView ? currentView.players.length : 2;
  const playerNames = Array.from({ length: playerCount }, (_, i) => `Seat ${(i + 1).toString()}`);

  // Send a decision through the appropriate socket
  const sendDecision = useCallback(
    (decision: Decision, isSandbox = false) => {
      if (isSandbox) {
        if (socketsRef.current.full?.readyState === WebSocket.OPEN) {
          socketsRef.current.full.send(encodeClientMessage({ type: 'decision', decision }));
        }
        return;
      }

      // Normal player decision: route to the seat that must decide
      let targetSeat = currentView?.priorityPlayer ?? currentView?.activePlayer ?? 0;
      if (activeRequest && 'seat' in activeRequest) {
        targetSeat = activeRequest.seat;
      }

      const seatWs = socketsRef.current.seats.get(targetSeat);
      if (seatWs?.readyState === WebSocket.OPEN) {
        seatWs.send(encodeClientMessage({ type: 'decision', decision }));
      } else if (socketsRef.current.full?.readyState === WebSocket.OPEN) {
        socketsRef.current.full.send(encodeClientMessage({ type: 'decision', decision }));
      }
    },
    [activeRequest, currentView],
  );

  // Auto pass: when the seat with priority can do nothing but pass, pass for it.
  // The full socket carries every request, so its decision index keys each pass once.
  const autoPassedIndexRef = useRef<number | null>(null);
  const fullDecisionIndex = fullView?.decisionIndex ?? null;
  useEffect(() => {
    if (fullDecisionIndex === null || !shouldAutoPass(fullRequest, fullControl)) {
      return;
    }
    if (autoPassedIndexRef.current === fullDecisionIndex) {
      return;
    }
    autoPassedIndexRef.current = fullDecisionIndex;
    sendDecision({ action: 'passPriority' });
  }, [fullDecisionIndex, fullRequest, fullControl, sendDecision]);

  // UI Handlers
  const handlePassPriority = () => {
    sendDecision({ action: 'passPriority' });
  };

  const handlePlayLand = (groupId: GroupId) => {
    sendDecision({ action: 'playLand', groupId });
  };

  const handleKeep = () => {
    sendDecision({ action: 'keep' });
  };

  const handleMulligan = () => {
    sendDecision({ action: 'mulligan' });
  };

  const handleConfirmBottom = (cardIds: GroupId[]) => {
    sendDecision({ action: 'londonMulliganBottom', cardIds });
  };

  const handleConfirmDiscard = (cardIds: GroupId[]) => {
    sendDecision({ action: 'discard', cardIds });
  };

  // Sandbox tools handlers
  const handleCreateTokens = (seat: number, definition: TokenDef, qty: string) => {
    sendDecision({ action: 'createTokens', seat, definition, qty }, true);
  };

  const handleSetLife = (seat: number, newLife: string) => {
    sendDecision({ action: 'setLife', seat, life: newLife }, true);
  };

  const handleMoveConfirm = (fromZone: ZoneId, toZone: ZoneId, groupId: number, qty: string) => {
    sendDecision({ action: 'moveObjects', fromZone, toZone, groupId, qty }, true);
    setMovePopover(null);
  };

  const handleRewind = async (upto: number) => {
    try {
      const replay = await fetchGameReplay(gameId);
      const newGameId = await startReplayGame({ replay, upto });
      onSwitchGame(newGameId);
    } catch (err: unknown) {
      onError(err instanceof Error ? err.message : 'Rewind failed');
    }
  };

  // Card zoom handlers. The zoom sits beside the piles of the seat that holds the card.
  const makeZoomHandlers = (seat: number) => ({
    onHoverCard: (displayUrl: string | null, targetRect: DOMRect | null) => {
      if (displayUrl) {
        setZoomState({ src: displayUrl, targetRect, seat, pinned: false });
      }
    },
    onLeaveCard: () => {
      setZoomState((prev) => (prev?.pinned ? prev : null));
    },
    onContextMenuCard: (displayUrl: string | null, targetRect: DOMRect | null) => {
      if (displayUrl) {
        setZoomState({ src: displayUrl, targetRect, seat, pinned: true });
      }
    },
  });

  if (!currentView) {
    return (
      <div className="table-placeholder" role="region" aria-label="Connecting to game">
        Connecting to game...
      </div>
    );
  }

  // The seat that must make the pending decision, if any.
  const activeDeciderSeat = activeRequest && 'seat' in activeRequest ? activeRequest.seat : null;

  // The seat at the bottom of the table. Sandbox keeps the active player there.
  const viewerSeat = pov === 'sandbox' ? currentView.activePlayer : pov;

  // The hand shown under the table. A choice made from a hand (mulligan, bottom, discard)
  // shows the hand of the seat that must choose. Sandbox can answer for any seat this way.
  const choiceNeedsHand =
    activeRequest?.kind === 'mulligan' ||
    activeRequest?.kind === 'londonMulliganBottom' ||
    activeRequest?.kind === 'discardToHandSize';
  const handSeat = pov === 'sandbox' && choiceNeedsHand ? activeRequest.seat : viewerSeat;
  const handPlayer = currentView.players[handSeat];
  const viewerHand: (GroupView | Group)[] | null =
    handPlayer && 'hand' in handPlayer && Array.isArray(handPlayer.hand) ? handPlayer.hand : null;
  const handGroups = (viewerHand ?? []).map((g) => ({ id: g.id, qty: g.qty }));
  const storedOrder = handOrders[handSeat];
  const viewerHandOrder =
    storedOrder && orderMatchesHand(storedOrder, handGroups)
      ? storedOrder
      : canShowEachCard(handGroups)
        ? reconcileHandOrder([], handGroups, new Set(), serialFrom(0))
        : null;

  // Other seats above the viewer
  const otherSeats: number[] = [];
  for (let s = 0; s < playerCount; s++) {
    if (s !== viewerSeat) {
      otherSeats.push(s);
    }
  }

  // Priority and decision active flags
  const priorityPlayerIndex = currentView.priorityPlayer;
  const priorityPlayerName =
    priorityPlayerIndex !== null ? (playerNames[priorityPlayerIndex] ?? null) : null;
  const canViewerAct =
    pov === 'sandbox' || activeDeciderSeat === null || activeDeciderSeat === viewerSeat;
  const canPassPriority = activeRequest?.kind === 'priority' && canViewerAct;
  const waitingForSeat =
    activeDeciderSeat !== null && !canViewerAct
      ? { index: activeDeciderSeat, name: playerNames[activeDeciderSeat] ?? '' }
      : null;

  const renderSeat = (seatIdx: number, isViewer: boolean) => {
    const player = currentView.players[seatIdx];
    if (!player) {
      return null;
    }
    const libraryCount = 'libraryCount' in player ? player.libraryCount : sumQty(player.library);
    const handCount = 'handCount' in player ? player.handCount : sumQty(player.hand);
    return (
      <SeatBattlefield
        key={seatIdx}
        seatIndex={seatIdx}
        seatName={playerNames[seatIdx] ?? `Seat ${(seatIdx + 1).toString()}`}
        life={player.life}
        handCount={handCount}
        isViewer={isViewer}
        isSandbox={pov === 'sandbox'}
        battlefield={currentView.battlefield}
        libraryCount={libraryCount}
        graveyard={player.graveyard}
        cardCache={cardCache}
        onSetLife={handleSetLife}
        {...makeZoomHandlers(seatIdx)}
        onMoveClick={(group, name, rect) => {
          setMovePopover({
            groupId: group.id,
            fromZone: { kind: 'battlefield' },
            maxQty: group.qty,
            cardName: name,
            anchorRect: rect ?? null,
          });
        }}
      />
    );
  };

  return (
    <div className="table-screen" role="region" aria-label="Table screen" data-seats={playerCount}>
      {/* Second bar directly under TopBar */}
      <SecondBar
        turnNumber={currentView.turnNumber}
        activePlayer={currentView.activePlayer}
        phase={currentView.phase}
        step={currentView.step}
        playerCount={playerCount}
        playerNames={playerNames}
        pov={pov}
        onPovChange={setPov}
      />

      <div className="table-main">
        <div className="table-body">
          {/* Main Battlefield Field */}
          <div ref={fieldRef} className="table-field field">
            <CardZoom
              zoomState={zoomState}
              fieldRef={fieldRef}
              onDismiss={() => {
                setZoomState(null);
              }}
            />

            {/* Other seats stacked above, the viewer's seat at the bottom */}
            <div className="other-seats">
              {otherSeats.map((seatIdx) => renderSeat(seatIdx, false))}
            </div>
            <div className="viewer-seat-area">{renderSeat(viewerSeat, true)}</div>
          </div>

          {/* Side Column */}
          <aside className="table-side side">
            <StackPanel stack={currentView.stack} cardCache={cardCache} playerNames={playerNames} />
            <GameLogPanel log={currentView.log} />
            {pov === 'sandbox' && (
              <SandboxPanel
                playerCount={playerCount}
                playerNames={playerNames}
                decisionIndex={currentView.decisionIndex}
                onCreateTokens={handleCreateTokens}
                onRewind={(upto) => {
                  void handleRewind(upto);
                }}
              />
            )}
          </aside>
        </div>

        {/* Footer: Hand and Pass Priority */}
        <div className="table-foot foot">
          <HandArea
            seatName={playerNames[handSeat] ?? `Seat ${(handSeat + 1).toString()}`}
            hand={viewerHand}
            order={viewerHandOrder}
            onReorder={(order) => {
              reorderHand(handSeat, order);
            }}
            onCardsLeaving={(keys) => {
              markCardsLeaving(handSeat, keys);
            }}
            cardCache={cardCache}
            decisionRequest={activeRequest}
            canAct={canViewerAct}
            onPlayLand={handlePlayLand}
            onKeep={handleKeep}
            onMulligan={handleMulligan}
            onConfirmBottom={handleConfirmBottom}
            onConfirmDiscard={handleConfirmDiscard}
            {...makeZoomHandlers(handSeat)}
          />
          <PassPriorityControl
            priorityPlayerName={priorityPlayerName}
            canPass={canPassPriority}
            onPass={handlePassPriority}
            gameOver={activeRequest?.kind === 'gameOver'}
            fullControl={fullControl}
            onToggleFullControl={toggleFullControl}
            waitingFor={waitingForSeat?.name ?? null}
            onViewWaitingSeat={
              waitingForSeat
                ? () => {
                    setPov(waitingForSeat.index);
                  }
                : undefined
            }
          />
        </div>
      </div>

      {/* Sandbox move form, anchored to the clicked pile */}
      {movePopover && (
        <MovePopover
          popoverState={movePopover}
          playerCount={playerCount}
          playerNames={playerNames}
          onConfirm={handleMoveConfirm}
          onCancel={() => {
            setMovePopover(null);
          }}
        />
      )}
    </div>
  );
}

export function TableScreen() {
  const [searchParams, setSearchParams] = useSearchParams();
  const gameId = searchParams.get('game');
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  const handleGameStarted = (newId: string) => {
    setErrorMessage(null);
    setSearchParams({ game: newId });
  };

  const handleError = (msg: string) => {
    setErrorMessage(msg);
    setSearchParams({});
  };

  const handleSwitchGame = (newId: string) => {
    setErrorMessage(null);
    setSearchParams({ game: newId });
  };

  if (!gameId) {
    return <NewGameForm onGameStarted={handleGameStarted} errorMessage={errorMessage} />;
  }

  return (
    <ActiveGameScreen
      key={gameId}
      gameId={gameId}
      onError={handleError}
      onSwitchGame={handleSwitchGame}
    />
  );
}
