import { useCallback, useContext, useEffect, useMemo, useRef, useState } from 'react';
import { TopBarSlotContext } from './topBarSlot';
import { useSearchParams } from 'react-router-dom';
import {
  cardImageUrl,
  encodeClientMessage,
  fetchCardDetail,
  fetchGameReplay,
  fetchTokenArt,
  openGameSocket,
  parseServerMessage,
  startReplayGame,
} from '../api';
import type { AttackTarget } from '../generated/AttackTarget';
import type { CardDetail } from '../generated/CardDetail';
import type { Decision } from '../generated/Decision';
import type { DecisionRequest } from '../generated/DecisionRequest';
import type { FullView } from '../generated/FullView';
import type { Group } from '../generated/Group';
import type { GroupId } from '../generated/GroupId';
import type { GroupView } from '../generated/GroupView';
import type { SeatView } from '../generated/SeatView';
import type { ServerMessage } from '../generated/ServerMessage';
import type { SpecialActionKind } from '../generated/SpecialActionKind';
import type { ManaColor } from '../generated/ManaColor';
import type { Qty } from '../generated/Qty';
import type { ReplayFrameResponse } from '../generated/ReplayFrameResponse';
import type { TargetChoice } from '../generated/TargetChoice';
import type { TokenDef } from '../generated/TokenDef';
import type { ZoneId } from '../generated/ZoneId';
import { ArrowsOverlay } from './table/ArrowsOverlay';
import { PileQuantityDialog } from './table/PileQuantityDialog';
import { CardZoom } from './table/CardZoom';
import { ColorChoiceDialog } from './table/ColorChoiceDialog';
import { CombatArrows } from './table/CombatArrows';
import { combatLinks } from './table/combatLinks';
import { GameOverBanner } from './table/GameOverBanner';
import { BlockAssignDialog } from './table/BlockAssignDialog';
import { DamageAssignDialog } from './table/DamageAssignDialog';
import type { ChoiceMode } from '../generated/ChoiceMode';
import { newCombatDamage, playCombatDamageSmash } from './table/combatAnimation';
import {
  findTapChanges,
  measureShownTaps,
  measureTiles,
  playTapChanges,
} from './table/tapAnimation';
import { findZoneMoves, planZoneFlights, playZoneFlights } from './table/zoneAnimation';
import { findRegroups, planRegroups, playRegroups } from './table/regroupAnimation';
import { GameLogPanel } from './table/GameLogPanel';
import { HandArea } from './table/HandArea';
import { OutsideHandArea } from './table/OutsideHandArea';
import { outsideHandCards } from './table/outsideHand';
import type { HandPick } from './table/HandArea';
import { MovePopover } from './table/MovePopover';
import { NewGameForm } from './table/NewGameForm';
import { LoopControls } from './table/LoopControls';
import { PassPriorityControl } from './table/PassPriorityControl';
import { SandboxPanel } from './table/SandboxPanel';
import { SeatBattlefield } from './table/SeatBattlefield';
import { seatTagsOf } from './table/seatTags';
import { SecondBar } from './table/SecondBar';
import { StackPanel } from './table/StackPanel';
import { AbilityMenuDialog } from './table/AbilityMenuDialog';
import { CardTargetDialog } from './table/CardTargetDialog';
import { DialogOpenContext } from './table/dialogOpen';
import { cardIdsOfRequest, cardPicture } from './table/cardPicture';
import { GraveyardCardsDialog } from './table/GraveyardCardsDialog';
import { NamedChoiceDialog } from './table/NamedChoiceDialog';
import { namedChoiceStatus } from './table/namedChoice';
import { TableNotice } from './table/TableNotice';
import { useTableNotice } from './table/useTableNotice';
import { PayUnlessDialog } from './table/PayUnlessDialog';
import { directAction, permanentActions, type CardAction } from './table/cardActions';
import { CommandZoneDialog } from './table/CommandZoneDialog';
import { DungeonChoiceDialog } from './table/DungeonChoiceDialog';
import { LibraryOrderDialog } from './table/LibraryOrderDialog';
import { ConcedeDialog } from './table/ConcedeDialog';
import { WardPayDialog } from './table/WardPayDialog';
import { FaceChoiceDialog } from './table/FaceChoiceDialog';
import { OutsideCardDialog } from './table/OutsideCardDialog';
import { StickerPositionDialog, StickerSheetDialog } from './table/StickerDialogs';
import { RevealDrawnDialog } from './table/RevealDrawnDialog';
import { ModeChoiceDialog } from './table/ModeChoiceDialog';
import {
  CoinCallDialog,
  IgnoreDieRollDialog,
  ModifyDieRollDialog,
  StoredDieRollsDialog,
} from './table/DiceDialogs';
import { RandomResultsOverlay } from './table/RandomResultsOverlay';
import { ChoosePileDialog, SeparatePilesDialog } from './table/PileDialog';
import { OptionalAbilityDialog } from './table/OptionalAbilityDialog';
import { XValueDialog } from './table/XValueDialog';
import {
  buildDivisionControls,
  divisionPickOf,
  divisionStatus,
  evenDivision,
  isValidDivision,
} from './table/divisionPlan';
import { keepSingleChoices, slotChoices, targetRequestText } from './table/targetPrompt';
import { canCancel } from './table/cancellable';
import { TriggerOrderDialog } from './table/TriggerOrderDialog';
import { ReplacementChoiceDialog } from './table/ReplacementChoiceDialog';
import { WhyInspectorDialog } from './table/WhyInspectorDialog';
import {
  activatableAbilityIds,
  manaAbilityActions,
  shouldAutoPass,
  unlockableDoors,
  useFullControl,
} from './table/priority';
import type { DoorAction } from './table/BattlefieldTile';
import { canShowEachCard, orderMatchesHand, reconcileHandOrder } from './table/handOrder';
import { runTableTransition } from './table/viewTransition';
import { findDraws, flyDraws, measureHand, slideHand } from './table/drawAnimation';
import { capturePlayOrigin, flyPlayedCard } from './table/playAnimation';
import { createPortal, flushSync } from 'react-dom';
import { sumQty } from './cardStackUtils';
import { copiedArtSource, getGroupCardInfo, tokenArtKey, turnOrderLabel } from './table/types';
import {
  attackersLeft,
  blockOfPart,
  blockParts,
  freeBlockers,
  removeBlock,
  toAssignments,
} from './table/blockPlan';
import type { PendingBlock } from './table/blockPlan';
import type {
  DungeonZoom,
  MovePopoverState,
  PendingPart,
  PointOfView,
  ZoomState,
} from './table/types';
import { useSidewaysWheel } from './table/useSidewaysWheel';
import { askerText } from './table/askerText';
import {
  attackCostOf,
  boardPickOf,
  canAddPartyMember,
  defaultPileQty,
  pickReady,
  pickStatus,
} from './table/boardPick';
import type { Picked } from './table/boardPick';
import { opponentSeatsInTurnOrder } from './table/multiplayerLayout';
import { isChapterChoice } from './table/faceChoice';
import './table/table.css';

/**
 * How long a decision waits for the messages of every socket before it shows anyway. Every socket
 * gets every decision, so only a stuck one runs this out. The wait must outlast a busy server,
 * since a view that shows without the others plays no animation.
 */
const BATCH_WAIT_MS = 2000;
/** How long a new phase or step stays on screen before auto pass moves on. */
const PHASE_HOLD_MS = 220;

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

type FullMessage = Extract<ServerMessage, { type: 'fullView' }>;
type SeatMessage = Extract<ServerMessage, { type: 'seatView' }>;

/** The messages of one decision, from the full socket and each seat socket. */
interface Batch {
  index: number;
  full: FullMessage | null;
  seats: Map<number, SeatMessage>;
  timer: number | null;
}

/** A land the player clicked to play, waiting for the view that shows it on the battlefield. */
interface PendingMove {
  /** The hand card key of the clicked card. */
  key: string;
  seat: number;
  /** The card id of the land, to find its battlefield tile. */
  cardId: string;
  /** The decision index when the land was clicked. */
  afterIndex: number;
}

/**
 * Says which choice the table waits for when it is not a priority. The engine remembers who had
 * priority while a spell resolves, so this text takes precedence over that name.
 */
function choiceText(
  request: DecisionRequest | null,
  names: string[],
  inCleanup: boolean,
): string | null {
  const name = request && 'seat' in request ? (names[request.seat] ?? '') : '';
  switch (request?.kind) {
    case 'mulligan':
      return 'Choosing opening hands';
    case 'londonMulliganBottom':
      return `${name} puts cards on the bottom`;
    case 'openingHandActions':
      return `${name} takes opening-hand actions`;
    case 'discardToHandSize':
      // A discard in the cleanup step is down to hand size; any other comes from a spell.
      return inCleanup ? `${name} discards to hand size` : `${name} discards cards`;
    case 'assignCombatDamage':
      return `${name} assigns combat damage`;
    case 'orderTriggers':
      return `${name} orders triggers`;
    case 'chooseReplacement':
      return `${name} chooses replacement effect`;
    case 'chooseModes':
      return `${name} chooses modes`;
    case 'separatePiles':
      return `${name} separates cards into two piles`;
    case 'choosePile':
      return request.purpose === 'exileToGraveyard'
        ? `${name} chooses a card in exile`
        : `${name} chooses a pile`;
    case 'chooseParty':
      return `${name} chooses a party`;
    case 'chooseSector':
      return `${name} chooses sectors`;
    case 'callCoinFlip':
      return `${name} calls the coin flip`;
    case 'modifyDieRoll':
      return `${name} decides whether to modify the die roll`;
    case 'ignoreDieRoll':
      return `${name} chooses a die roll to ignore`;
    case 'chooseStoredDieRolls':
      return `${name} chooses stored die rolls to reroll`;
    case 'chooseX':
      return `${name} chooses X`;
    case 'chooseDivision':
      return `${name} divides the amount among the targets`;
    case 'chooseSacrifice':
      return `${name} chooses what to sacrifice`;
    case 'chooseCrew':
      return `${name} chooses creatures to crew`;
    case 'chooseOptional':
      return request.skipsStep
        ? `${name} decides whether to skip a step`
        : `${name} decides whether to use an ability`;
    case 'chooseFace':
      if (request.options.every((option) => option.isStickerKeeper)) {
        return `${name} chooses the card that keeps the stickers`;
      }
      if (isChapterChoice(request.options)) {
        return `${name} chooses the chapter to start on`;
      }
      return request.options.every((option) => option.isArrangement)
        ? `${name} orders the cards`
        : `${name} chooses a face`;
    case 'chooseOutsideGameCard':
      return `${name} chooses a card from outside the game`;
    case 'revealDrawnCard':
      return `${name} decides whether to reveal the drawn card`;
    case 'chooseCopy':
      return request.optional
        ? `${name} chooses what to copy`
        : `${name} chooses a permanent for ${request.sourceName}`;
    case 'chooseAttachment':
      return `${name} chooses what the Aura enchants`;
    case 'chooseAttackTarget':
      return `${name} chooses what the creature attacks`;
    case 'orderLibraryCards':
      return `${name} arranges the cards put into the library`;
    case 'chooseDungeon':
      return `${name} chooses a dungeon`;
    case 'chooseRoom':
      return `${name} chooses the next room`;
    case 'chooseDoor':
      return `${name} chooses a door to ${request.unlock ? 'unlock' : 'lock'}`;
    case 'chooseDamageSource':
      return `${name} chooses a source of damage`;
    case 'chooseNamed':
      return `${name} ${namedChoiceStatus(request.options, request.choiceKind, request.sourceName)}`;
    case 'chooseGraveyardCards':
      return request.cost
        ? `${name} chooses cards to exile to cast ${request.sourceName}`
        : `${name} chooses cards to exile as ${request.sourceName} enters`;
    case 'chooseSticker':
      return `${name} chooses a sticker`;
    case 'chooseStickerTarget':
      return `${name} chooses the permanent for a sticker`;
    case 'chooseStickerPosition':
      return `${name} chooses where the sticker word goes`;
    case 'chooseLegend':
      return `${name} chooses which ${request.name} to keep`;
    case 'shortcutProposal':
      return `${name} answers the proposed shortcut`;
    case 'chooseCommandZone':
      return `${name} decides whether the commander goes to the command zone`;
    case 'payWard':
      return `${name} decides whether to pay ward`;
    case 'payUnless':
      return `${name} decides whether to pay`;
    default:
      return null;
  }
}

/** Serial numbers for card keys that only live for one render. */
function serialFrom(start: number): () => number {
  let next = start;
  return () => next++;
}

interface ActiveGameScreenProps {
  /** Leaves the game for the new game screen. */
  onLeaveGame?: (() => void) | undefined;
  gameId?: string | undefined;
  onError?: ((msg: string) => void) | undefined;
  /** Goes on in another game, such as a rewound copy, from the same point of view. */
  onSwitchGame?: ((newGameId: string, pov: PointOfView) => void) | undefined;
  /** The point of view the game opens with. */
  initialPov?: PointOfView | undefined;
  readOnly?: boolean | undefined;
  readOnlyFrame?: ReplayFrameResponse | null | undefined;
  readOnlyPov?: PointOfView | undefined;
  onPovChange?: ((pov: PointOfView) => void) | undefined;
  replayControls?: React.ReactNode | undefined;
}

function ActiveGameScreen({
  gameId,
  onError,
  onSwitchGame,
  onLeaveGame,
  initialPov = 0,
  readOnly = false,
  readOnlyFrame = null,
  readOnlyPov,
  onPovChange,
  replayControls,
}: ActiveGameScreenProps) {
  useSidewaysWheel();
  // The sockets live as long as the game screen. A new error callback from the parent must
  // not close and reopen them, so the socket effect reads the callback through a ref.
  const onErrorRef = useRef(onError);
  useEffect(() => {
    onErrorRef.current = onError;
  }, [onError]);
  const handleNewGame = () => {
    if (onLeaveGame) {
      onLeaveGame();
    }
  };
  const [internalPov, setInternalPov] = useState<PointOfView>(initialPov);
  const pov = readOnly && readOnlyPov !== undefined ? readOnlyPov : internalPov;

  // Game Views
  const [fullView, setFullView] = useState<FullView | null>(null);
  const [fullRequest, setFullRequest] = useState<DecisionRequest | null>(null);
  const [seatViews, setSeatViews] = useState<Record<number, SeatView>>({});
  const [seatRequests, setSeatRequests] = useState<Record<number, DecisionRequest | null>>({});

  // Full control (Control+Shift) stops auto pass, so a player gets every priority.
  // Each player has their own. The toggle belongs to the seat on view, and in Sandbox
  // to the seat that must decide (or the active player). The socket handler reads the
  // settings through a ref.
  const controlSeat =
    pov === 'sandbox'
      ? fullRequest && 'seat' in fullRequest
        ? fullRequest.seat
        : (fullView?.activePlayer ?? null)
      : pov;
  const [fullControl, toggleFullControl] = useFullControl(controlSeat);
  const fullControlRef = useRef(fullControl);
  useEffect(() => {
    fullControlRef.current = fullControl;
  }, [fullControl]);

  // A seat that always puts its commander into the command zone is answered by the client, like
  // auto pass. The socket handler reads the setting through a ref.
  const [alwaysCommandZone, setAlwaysCommandZone] = useState<Record<number, boolean>>({});
  const alwaysCommandZoneRef = useRef(alwaysCommandZone);
  useEffect(() => {
    alwaysCommandZoneRef.current = alwaysCommandZone;
  }, [alwaysCommandZone]);
  const toggleAlwaysCommandZone = (seat: number) => {
    setAlwaysCommandZone((current) => ({ ...current, [seat]: current[seat] !== true }));
  };
  // The seat that is asked to confirm that it concedes.
  const [concedeSeat, setConcedeSeat] = useState<number | null>(null);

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
  // Token art printings by token definition, fetched once per definition.
  const [tokenArt, setTokenArt] = useState<Record<string, string | null>>({});
  const fetchedTokensRef = useRef<Set<string>>(new Set());

  // Interactive UI state
  const [zoomState, setZoomState] = useState<ZoomState | null>(null);
  const closeZoom = useCallback(() => {
    setZoomState(null);
  }, []);
  const [movePopover, setMovePopover] = useState<MovePopoverState | null>(null);
  const fieldRef = useRef<HTMLDivElement | null>(null);

  // Ability menu and Why inspector state
  const [abilityMenuId, setAbilityMenuId] = useState<GroupId | null>(null);
  const [whyInspectorPermanent, setWhyInspectorPermanent] = useState<GroupView | Group | null>(
    null,
  );

  // Hovered stack item for arrows
  const [hoveredStackGroup, setHoveredStackGroup] = useState<GroupView | Group | null>(null);

  // Targeting state
  const [chosenTargets, setChosenTargets] = useState<TargetChoice[]>([]);
  // The permanents picked on the board for a sacrifice or crew cost, for one question: a new
  // question starts with nothing picked.
  const [pickedFor, setPickedFor] = useState<{ index: number; picked: Map<GroupId, Qty> }>({
    index: -1,
    picked: new Map(),
  });
  // How a spell divides its amount among the targets, for one question (rule 601.2d).
  const [divisionFor, setDivisionFor] = useState<{ index: number; parts: number[] }>({
    index: -1,
    parts: [],
  });
  // The pile that is choosing how many of its objects a sacrifice or crew cost takes.
  const [pickPile, setPickPile] = useState<{
    groupId: GroupId;
    name: string;
    max: Qty;
    initial: Qty;
  } | null>(null);

  // Combat declarations state
  const [pendingAttacks, setPendingAttacks] = useState<
    Map<GroupId, { qty: Qty; defender: AttackTarget }>
  >(new Map());
  // The pile that is choosing how many of its objects attack or block.
  const [pileDialog, setPileDialog] = useState<
    | {
        kind: 'attack';
        groupId: GroupId;
        groupName: string;
        maxQty: Qty;
        defenders: AttackTarget[];
      }
    | {
        kind: 'block';
        blockerId: GroupId;
        blockerName: string;
        attackerId: GroupId;
        attackerName: string;
        freeBlockers: Qty;
        attackers: Qty;
        /** The block whose attackers this one joins: their number is set. */
        joins: number | null;
      }
    | null
  >(null);
  const [selectedBlockerId, setSelectedBlockerId] = useState<GroupId | null>(null);
  // A single creature picked to attack while there is more than one player to attack. It
  // attacks the player clicked next.
  const [aimingAttackerId, setAimingAttackerId] = useState<GroupId | null>(null);
  // The priority line, the seat the viewer waits for, and the seat whose header shows it must
  // decide, as last shown outside of auto pass.
  const [heldStatus, setHeldStatus] = useState<{
    priority: string | null;
    waiting: number | null;
    decider: number | null;
  }>({ priority: null, waiting: null, decider: null });
  // A choice of cards in hand, confirmed from the pass control.
  const [handPick, setHandPick] = useState<HandPick | null>(null);
  const [pendingBlocks, setPendingBlocks] = useState<PendingBlock[]>([]);
  // The decision at which the damage division went out. Its window closes at once, before
  // the game answers and the damage plays.
  const [damageSentAt, setDamageSentAt] = useState<number | null>(null);
  // The decision index of the view the last decision answered. Until the next view comes, that
  // decision is on its way, and passing again would answer the same request twice.
  const [sentFor, setSentFor] = useState<number | null>(null);
  const nextBlockId = useRef(0);

  // Loop shortcut recording and error state (rule 733)
  const [isRecording, setIsRecording] = useState(false);
  const [namedChoiceError, setNamedChoiceError] = useState<string | null>(null);
  const pendingNamedChoiceRef = useRef(false);
  // The one message line of the table: why an action was refused or cannot be taken now.
  const { notice, notify } = useTableNotice();

  const handleStartRecording = () => {
    sendDecision({ action: 'startRecording' });
    setIsRecording(true);
  };

  const handleStopRecording = () => {
    sendDecision({ action: 'stopRecording' });
    setIsRecording(false);
  };

  const handleRepeatRecorded = (times: string) => {
    sendDecision({ action: 'repeatRecorded', times });
  };
  // Adds blocks of the selected blocker to the plan.
  const addBlocks = (
    blocker: GroupId,
    attacker: GroupId,
    counts: { blockers: Qty; attackers: Qty }[],
    joins: number | null,
  ) => {
    setPendingBlocks((prev) => [
      ...prev,
      ...counts.map(({ blockers, attackers }) => ({
        id: nextBlockId.current++,
        blocker,
        blockers,
        attacker,
        attackers,
        joins,
      })),
    ]);
  };

  // Color choice modal state
  const [colorChoiceModal, setColorChoiceModal] = useState<{
    options: ManaColor[];
    amount: Qty;
    mode: ChoiceMode;
  } | null>(null);

  // Sockets container
  const socketsRef = useRef<{
    full: WebSocket | null;
    seats: Map<number, WebSocket>;
  }>({
    full: null,
    seats: new Map(),
  });

  // Loads a card's details once, for its name and printing.
  const ensureCard = useCallback((oracleId: string) => {
    if (fetchedCardsRef.current.has(oracleId)) {
      return;
    }
    fetchedCardsRef.current.add(oracleId);
    fetchCardDetail(oracleId)
      .then((detail) => {
        setCardCache((prev) => ({ ...prev, [oracleId]: detail }));
      })
      .catch(() => {
        // Non-critical if fetch fails
      });
  }, []);

  // Looks up the art of a token once.
  const ensureToken = useCallback((token: TokenDef) => {
    const key = tokenArtKey(token);
    if (fetchedTokensRef.current.has(key)) {
      return;
    }
    fetchedTokensRef.current.add(key);
    fetchTokenArt(token)
      .then((printingId) => {
        setTokenArt((prev) => ({ ...prev, [key]: printingId }));
      })
      .catch(() => {
        // A token without art shows its initial, as before.
      });
  }, []);

  // Extract oracle IDs from a group and trigger fetch
  const extractOracleId = useCallback(
    (g: GroupView | Group) => {
      const kind = g.state.kind;
      if (kind?.kind === 'card') {
        ensureCard(kind.value);
      } else if (kind?.kind === 'token') {
        ensureToken(kind.value);
        // An emblem shows the card that made it.
        if (kind.value.name === 'Emblem' && kind.value.source) ensureCard(kind.value.source);
      } else if (kind?.kind === 'ability' && kind.value.sourceCardId) {
        ensureCard(kind.value.sourceCardId);
      }
      // A copy shows the art of what it copies.
      const copied = kind ? copiedArtSource(g) : null;
      if (copied?.kind === 'card') {
        ensureCard(copied.value.oracleId);
      } else if (copied?.kind === 'token') {
        ensureToken(copied.value);
      }
    },
    [ensureCard, ensureToken],
  );

  // Inspect views for any new oracle IDs
  const inspectCardIds = useCallback(
    (view: FullView | SeatView) => {
      view.battlefield.forEach(extractOracleId);
      view.stack.forEach(extractOracleId);
      view.exile.forEach(extractOracleId);
      view.command.forEach(extractOracleId);
      view.outsideGame.forEach(extractOracleId);
      // A commander away from the command zone still shows its name in the header.
      view.commanders.forEach((c) => {
        ensureCard(c.cardId);
      });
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
    [extractOracleId, ensureCard],
  );

  const topBarSlot = useContext(TopBarSlotContext);

  // The point of view, mirrored in a ref for the presentation queue below.
  const povRef = useRef<PointOfView>(pov);
  useEffect(() => {
    povRef.current = pov;
  }, [pov]);

  /**
   * Presentation queue. Every change to what the table shows runs here, one step at a
   * time: a step that animates (a card moving, the point of view changing) finishes
   * before the next step starts. So a land glides to the battlefield before the view
   * follows priority to the next seat.
   */
  const chainRef = useRef<Promise<void>>(Promise.resolve());
  const enqueueStep = useCallback((step: () => void | Promise<void>) => {
    chainRef.current = chainRef.current.then(step).catch(() => {
      // A failed step must not stop the steps after it.
    });
  }, []);

  /** A land the player clicked, which glides to the battlefield when its view arrives. */
  const pendingMoveRef = useRef<PendingMove | null>(null);

  const onPovChangeRef = useRef(onPovChange);
  useEffect(() => {
    onPovChangeRef.current = onPovChange;
  }, [onPovChange]);

  const switchPov = useCallback(
    async (next: PointOfView) => {
      if (povRef.current === next) {
        return;
      }
      await runTableTransition('pov', () => {
        povRef.current = next;
        if (readOnly && onPovChangeRef.current) {
          onPovChangeRef.current(next);
        } else {
          setInternalPov(next);
        }
      });
    },
    [readOnly],
  );

  /** Changes the point of view after anything already queued has played. */
  const requestPov = useCallback(
    (next: PointOfView) => {
      enqueueStep(() => switchPov(next));
    },
    [enqueueStep, switchPov],
  );

  useEffect(() => {
    if (readOnly && readOnlyFrame) {
      const v = readOnlyFrame.view;
      syncHandOrders(v);
      inspectCardIds(v);
    }
  }, [readOnly, readOnlyFrame, syncHandOrders, inspectCardIds]);

  useEffect(() => {
    if (readOnly || !gameId) {
      return;
    }
    const sockets = socketsRef.current;
    let disposed = false;
    const batches = new Map<number, Batch>();
    let appliedIndex = -1;
    // The full view on screen, to see what each new decision changed.
    let shownFull: FullView | null = null;

    const applyFull = (msg: FullMessage) => {
      setFullView(msg.view);
      setFullRequest(msg.decisionRequest);
      inspectCardIds(msg.view);
      syncHandOrders(msg.view);
    };
    const applySeat = (seat: number, msg: SeatMessage) => {
      setSeatViews((prev) => ({ ...prev, [seat]: msg.view }));
      setSeatRequests((prev) => ({ ...prev, [seat]: msg.decisionRequest }));
      inspectCardIds(msg.view);
      syncHandOrders(msg.view);
    };

    /**
     * Follows the decision: a seat view switches to the seat that must decide next, unless
     * auto pass is about to pass for that seat. Sandbox keeps its view.
     */
    const followDecision = async (full: FullMessage) => {
      const request = full.decisionRequest;
      if (
        request &&
        'seat' in request &&
        povRef.current !== 'sandbox' &&
        !shouldAutoPass(request, fullControlRef.current, full.view) &&
        !(request.kind === 'chooseCommandZone' && alwaysCommandZoneRef.current[request.seat])
      ) {
        await switchPov(request.seat);
      }
    };

    /** Shows one decision: the card glide first if the player played a land, then the view follows. */
    const presentBatch = async (batch: Batch) => {
      const apply = () => {
        if (batch.full) {
          applyFull(batch.full);
        }
        for (const [seat, msg] of batch.seats) {
          applySeat(seat, msg);
        }
      };

      const before = shownFull;
      const ordersBefore = handOrdersRef.current;
      // A land the player clicked flies to the battlefield once this decision shows it.
      const move = pendingMoveRef.current;
      const playing = move !== null && batch.index > move.afterIndex;
      if (playing) {
        pendingMoveRef.current = null;
      }
      const origin = playing ? capturePlayOrigin(move.key, move.seat, move.cardId) : null;

      // Combat damage plays on the board as it was, so creatures that die still slam and
      // are hit. The new view, with damage marked and the dead gone, shows after it.
      if (batch.full) {
        const damage = newCombatDamage(
          before?.combatDamageEvents ?? [],
          batch.full.view.combatDamageEvents,
        );
        if (damage.length > 0) {
          const attackers = new Set(
            (before?.battlefield ?? []).filter((g) => g.state.attacking !== null).map((g) => g.id),
          );
          await playCombatDamageSmash(damage, attackers);
        }
      }

      // Cards that change zones fly from where they are now. The viewer's played permanent
      // has its own flight from the hand.
      const zonePlan =
        before && batch.full
          ? planZoneFlights(
              findZoneMoves(before, batch.full.view).filter(
                (m) =>
                  !(
                    playing &&
                    origin &&
                    m.from?.zone === 'hand' &&
                    m.from.seat === move.seat &&
                    m.to?.zone === 'battlefield' &&
                    m.kind === `card:${move.cardId}`
                  ),
              ),
              batch.full.view,
            )
          : null;

      // Piles that split or merge on the battlefield move between their tiles. What leaves
      // is copied now, while it still shows.
      const regroupPlan =
        before && batch.full
          ? planRegroups(findRegroups(before, batch.full.view), batch.full.view)
          : null;

      // Commit now, so the animations below can measure the new layout.
      const handBefore = measureHand();
      const tilesBefore = measureTiles();
      const tapsBefore = measureShownTaps();
      flushSync(apply);
      slideHand(handBefore);
      if (before && batch.full) {
        playTapChanges(findTapChanges(before, batch.full.view, tapsBefore), tilesBefore);
      }
      const zoneFlights = zonePlan ? playZoneFlights(zonePlan) : Promise.resolve();
      const regroupFlights = regroupPlan ? playRegroups(regroupPlan) : Promise.resolve();
      const after = batch.full?.view ?? null;
      // Drawn cards fly from the library to the hand. They start with the other flights, so
      // a drawn card never shows in the hand before its flight hides it.
      let drawFlights = Promise.resolve();
      if (before && after) {
        const draws = findDraws(before, after);
        if (draws.length > 0) {
          const newKeys: Record<number, string[]> = {};
          for (const draw of draws) {
            const old = new Set(ordersBefore[draw.seat] ?? []);
            newKeys[draw.seat] = (handOrdersRef.current[draw.seat] ?? []).filter(
              (k) => !old.has(k),
            );
          }
          drawFlights = flyDraws(draws, newKeys);
        }
      }
      if (playing && origin) {
        await flyPlayedCard(origin, move.seat, move.cardId);
      }
      await Promise.all([zoneFlights, drawFlights, regroupFlights]);
      if (after) {
        shownFull = after;
      }

      if (before && after) {
        // A new phase or step stays on screen a moment, so passing through shows.
        if (
          before.step !== after.step ||
          before.turnNumber !== after.turnNumber ||
          before.activePlayer !== after.activePlayer
        ) {
          await sleep(PHASE_HOLD_MS);
        }
      }

      if (batch.full) {
        await followDecision(batch.full);
      }
    };

    const flush = (index: number) => {
      const batch = batches.get(index);
      if (!batch) {
        return;
      }
      // Older decisions go first, so the table never skips back.
      for (const older of [...batches.keys()].filter((i) => i < index).sort((a, b) => a - b)) {
        flush(older);
      }
      batches.delete(index);
      if (batch.timer !== null) {
        window.clearTimeout(batch.timer);
      }
      appliedIndex = Math.max(appliedIndex, batch.index);
      enqueueStep(() => (disposed ? undefined : presentBatch(batch)));
    };

    /** Collects a message, and flushes its decision once every open socket has reported. */
    const receive = (seat: number | 'full', msg: FullMessage | SeatMessage) => {
      const index = msg.view.decisionIndex;
      if (index < appliedIndex) {
        return; // Stale
      }
      if (index === appliedIndex) {
        // A late message for a decision already shown, such as a socket that just opened. A
        // full view that comes after the table stopped waiting for it still says who decides.
        enqueueStep(async () => {
          if (disposed) return;
          if (msg.type === 'fullView') {
            applyFull(msg);
            shownFull = msg.view;
            await followDecision(msg);
          } else if (seat !== 'full') {
            applySeat(seat, msg);
          }
        });
        return;
      }
      let batch = batches.get(index);
      if (!batch) {
        const created: Batch = { index, full: null, seats: new Map(), timer: null };
        // A socket that never reports must not hold the table up.
        created.timer = window.setTimeout(() => {
          flush(index);
        }, BATCH_WAIT_MS);
        batches.set(index, created);
        batch = created;
      }
      if (msg.type === 'fullView') {
        batch.full = msg;
      } else if (seat !== 'full') {
        batch.seats.set(seat, msg);
      }
      const openSeats = [...sockets.seats.entries()]
        .filter(([, ws]) => ws.readyState === WebSocket.OPEN)
        .map(([s]) => s);
      const complete = batch.full !== null && openSeats.every((s) => batch.seats.has(s));
      if (complete) {
        flush(index);
      }
    };

    // The server sends an error only in answer to an action it refused: the game goes on.
    // A game it does not know fails the socket instead.
    const showRefusal = (message: string) => {
      // A dialog that is open shows its own refusal, since it covers the table.
      if (pendingNamedChoiceRef.current) {
        pendingNamedChoiceRef.current = false;
        setNamedChoiceError(message);
      } else {
        notify(message);
      }
      // A refused division of damage asks again.
      setDamageSentAt(null);
      setSentFor(null);
    };

    const fullWs = openGameSocket(gameId, 'full');
    sockets.full = fullWs;

    fullWs.onmessage = (e) => {
      try {
        const msg = parseServerMessage(e.data as string);
        if (msg.type === 'error') {
          showRefusal(msg.message);
          return;
        }
        if (msg.type !== 'fullView') {
          return;
        }
        if (msg.decisionRequest?.kind !== 'chooseNamed') {
          pendingNamedChoiceRef.current = false;
          setNamedChoiceError(null);
        }
        receive('full', msg);

        // Open a seat socket for each player
        for (let s = 0; s < msg.view.players.length; s++) {
          if (sockets.seats.has(s)) {
            continue;
          }
          const seatWs = openGameSocket(gameId, s);
          sockets.seats.set(s, seatWs);
          seatWs.onmessage = (event) => {
            try {
              const sMsg = parseServerMessage(event.data as string);
              if (sMsg.type === 'error') {
                showRefusal(sMsg.message);
                return;
              }
              if (sMsg.type === 'seatView') {
                if (sMsg.decisionRequest?.kind !== 'chooseNamed') {
                  pendingNamedChoiceRef.current = false;
                  setNamedChoiceError(null);
                }
                receive(s, sMsg);
              }
            } catch {
              // Ignore parse errors
            }
          };
        }
      } catch {
        // Ignore parse errors
      }
    };

    fullWs.onerror = () => {
      onErrorRef.current?.('Connection error. Server may not know this game.');
    };

    return () => {
      disposed = true;
      for (const batch of batches.values()) {
        if (batch.timer !== null) {
          window.clearTimeout(batch.timer);
        }
      }
      if (sockets.full) {
        sockets.full.close();
        sockets.full = null;
      }
      for (const ws of sockets.seats.values()) {
        ws.close();
      }
      sockets.seats.clear();
    };
  }, [gameId, readOnly, inspectCardIds, syncHandOrders, enqueueStep, switchPov, notify]);

  // Determine active decision request across views
  const activeRequest: DecisionRequest | null =
    readOnly && readOnlyFrame
      ? readOnlyFrame.decisionRequest
      : (fullRequest ?? Object.values(seatRequests).find(Boolean) ?? null);

  // A replay hides the game over banner on request, to show the final board. The banner of a
  // later frame shows again.
  const [closedGameOver, setClosedGameOver] = useState<DecisionRequest | null>(null);

  // Cards that only the pending choice names, such as revealed cards of a library.
  useEffect(() => {
    for (const id of cardIdsOfRequest(activeRequest)) ensureCard(id);
  }, [activeRequest, ensureCard]);

  // Active view based on point of view
  const currentView: FullView | SeatView | null =
    readOnly && readOnlyFrame
      ? readOnlyFrame.view
      : pov === 'sandbox'
        ? fullView
        : (seatViews[pov] ?? fullView);

  // Player names
  const playerCount = currentView ? currentView.players.length : 2;
  const playerNames = Array.from({ length: playerCount }, (_, i) => `Seat ${(i + 1).toString()}`);

  // Send a decision through the appropriate socket
  const sendDecision = useCallback(
    (decision: Decision, isSandbox = false, answers?: number) => {
      if (readOnly) {
        return;
      }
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

      // The decision answers the view the player decided on: the one on screen, unless the
      // caller decided on another. When the game has moved on before it arrives, such as after
      // a second press of Space, the server drops it.
      const index = answers ?? currentView?.decisionIndex;
      const message = encodeClientMessage({
        type: 'decision',
        decision,
        ...(index === undefined ? {} : { answers: index }),
      });
      const seatWs = socketsRef.current.seats.get(targetSeat);
      const socket = seatWs?.readyState === WebSocket.OPEN ? seatWs : socketsRef.current.full;
      if (socket?.readyState === WebSocket.OPEN) {
        socket.send(message);
        setSentFor(index ?? null);
      }
    },
    [activeRequest, currentView, readOnly],
  );

  useEffect(() => {
    (window as unknown as { __sendDecision?: typeof sendDecision }).__sendDecision = sendDecision;
    return () => {
      delete (window as unknown as { __sendDecision?: typeof sendDecision }).__sendDecision;
    };
  }, [sendDecision]);

  useEffect(() => {
    (window as unknown as { __currentView?: typeof currentView }).__currentView = currentView;
    (window as unknown as { __activeRequest?: typeof activeRequest }).__activeRequest =
      activeRequest;
    return () => {
      delete (window as unknown as { __currentView?: typeof currentView }).__currentView;
      delete (window as unknown as { __activeRequest?: typeof activeRequest }).__activeRequest;
    };
  }, [currentView, activeRequest]);

  // Auto pass: pass for the seat with priority when MTG Arena would (see shouldAutoPass).
  // The full socket carries every request, so its decision index keys each pass once.
  const autoPassedIndexRef = useRef<number | null>(null);
  useEffect(() => {
    if (fullView === null || !shouldAutoPass(fullRequest, fullControl, fullView)) {
      return;
    }
    if (autoPassedIndexRef.current === fullView.decisionIndex) {
      return;
    }
    autoPassedIndexRef.current = fullView.decisionIndex;
    sendDecision({ action: 'passPriority' }, false, fullView.decisionIndex);
  }, [fullView, fullRequest, fullControl, sendDecision]);

  // The seats that always move their commander answer the command zone question at once.
  const autoAnsweredZoneRef = useRef<number | null>(null);
  useEffect(() => {
    if (
      fullView === null ||
      fullRequest?.kind !== 'chooseCommandZone' ||
      alwaysCommandZone[fullRequest.seat] !== true
    ) {
      return;
    }
    if (autoAnsweredZoneRef.current === fullView.decisionIndex) {
      return;
    }
    autoAnsweredZoneRef.current = fullView.decisionIndex;
    sendDecision({ action: 'chooseCommandZone', moveIt: true }, false, fullView.decisionIndex);
  }, [fullView, fullRequest, alwaysCommandZone, sendDecision]);

  // UI Handlers
  const handlePassPriority = () => {
    sendDecision({ action: 'passPriority' });
  };

  const handlePlayLand = (groupId: GroupId, cardKey: string | null) => {
    const kind = viewerHand?.find((g) => g.id === groupId)?.state.kind;
    if (cardKey !== null && kind?.kind === 'card' && fullView) {
      pendingMoveRef.current = {
        key: cardKey,
        seat: handSeat,
        cardId: kind.value,
        afterIndex: fullView.decisionIndex,
      };
    }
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

  const handleMulliganExileAndDraw = (cardId: GroupId) => {
    sendDecision({ action: 'mulliganExileAndDraw', cardId });
  };

  const handleOpeningHandAction = (cardId: GroupId) => {
    sendDecision({ action: 'openingHandAction', cardId });
  };

  const handleFinishOpeningHand = () => {
    sendDecision({ action: 'openingHandAction', cardId: null });
  };

  const handleConfirmDiscard = (cardIds: GroupId[]) => {
    sendDecision({ action: 'discard', cardIds });
  };

  const [prevRequest, setPrevRequest] = useState<DecisionRequest | null>(null);
  if (activeRequest !== prevRequest) {
    setPrevRequest(activeRequest);
    if (activeRequest?.kind !== 'chooseTargets') {
      setChosenTargets([]);
    } else if (
      prevRequest?.kind !== 'chooseTargets' ||
      prevRequest.spellGroupId !== activeRequest.spellGroupId
    ) {
      // A copy keeps its target in a slot that has no other choice.
      setChosenTargets(
        keepSingleChoices(
          activeRequest.targets,
          activeRequest.legalChoices,
          activeRequest.current,
          [],
        ),
      );
    }
    // The picks are the player's own plan for this request. A moment without any request,
    // while the sockets of the table catch up with each other, must not throw them away.
    if (activeRequest !== null && activeRequest.kind !== 'declareAttackers') {
      setPendingAttacks(new Map());
      setAimingAttackerId(null);
    }
    // Blocks belong to the player declaring them: a request for another defending player
    // starts a plan of its own.
    const sameBlocker =
      activeRequest?.kind === 'declareBlockers' &&
      prevRequest?.kind === 'declareBlockers' &&
      prevRequest.seat === activeRequest.seat;
    if (activeRequest?.kind !== 'declareBlockers' || !sameBlocker) {
      setSelectedBlockerId(null);
      setPendingBlocks([]);
    }
    if (activeRequest?.kind !== 'declareAttackers' && activeRequest?.kind !== 'declareBlockers') {
      setPileDialog(null);
    }
    if (activeRequest?.kind === 'chooseColorChoice') {
      setColorChoiceModal({
        options: activeRequest.options,
        amount: activeRequest.amount,
        mode: activeRequest.mode,
      });
    } else {
      setColorChoiceModal(null);
    }
  }

  // How many equal objects a pile holds: each is a target of its own (rule 601.2c).
  const pileSize = (id: GroupId): number => {
    const view = currentView;
    if (!view) return 1;
    const groups: readonly { id: GroupId; qty: string }[] = [
      ...view.battlefield,
      ...view.stack,
      ...view.players.flatMap((p): readonly { id: GroupId; qty: string }[] => p.graveyard),
    ];
    const group = groups.find((g) => g.id === id);
    return group ? Number(group.qty) : 1;
  };

  // Compute current legal targets
  const currentTargetChoices =
    activeRequest?.kind === 'chooseTargets'
      ? slotChoices(
          activeRequest.targets,
          activeRequest.legalChoices,
          chosenTargets,
          chosenTargets.length,
          pileSize,
        )
      : [];
  const legalTargetGroupIds = currentTargetChoices
    .filter((c) => c.kind === 'object')
    .map((c) => c.value);
  const legalTargetSeats = currentTargetChoices
    .filter((c) => c.kind === 'player')
    .map((c) => c.value);

  const battlefieldNow = currentView?.battlefield;
  const pendingParts = useMemo(() => {
    const parts = blockParts(pendingBlocks, battlefieldNow ?? []);
    for (const [id, attack] of pendingAttacks) {
      parts.set(id, [{ key: 'attack', qty: attack.qty, role: 'attack' }]);
    }
    return parts;
  }, [pendingAttacks, pendingBlocks, battlefieldNow]);

  const combatArrowLinks = useMemo(
    () => combatLinks(battlefieldNow ?? [], pendingAttacks, pendingBlocks),
    [battlefieldNow, pendingAttacks, pendingBlocks],
  );

  // Mana sources light up only for the seat on screen, and not while auto pass is about to
  // pass, so the outlines do not blink on and off as play moves through the steps.
  const viewerDecides =
    currentView !== null &&
    activeRequest !== null &&
    'seat' in activeRequest &&
    (pov === 'sandbox' || pov === activeRequest.seat) &&
    !shouldAutoPass(activeRequest, fullControl, currentView);
  const manaActions = viewerDecides ? manaAbilityActions(activeRequest) : [];
  const clickableManaSourceIds = manaActions.map((a) => a.groupId);
  const activatableIds = viewerDecides ? activatableAbilityIds(activeRequest) : [];

  const handleSelectTargetChoice = (choice: TargetChoice) => {
    if (activeRequest?.kind !== 'chooseTargets') {
      return;
    }
    const nextTargets = keepSingleChoices(
      activeRequest.targets,
      activeRequest.legalChoices,
      activeRequest.current,
      [...chosenTargets, choice],
      pileSize,
    );
    if (nextTargets.length >= activeRequest.targets.length) {
      sendDecision({ action: 'chooseTargets', targets: nextTargets });
      setChosenTargets([]);
    } else {
      setChosenTargets(nextTargets);
    }
  };

  // "Up to" targets may stay unchosen, from the end of the list on (rule 115.6).
  const canEndTargets =
    activeRequest?.kind === 'chooseTargets' &&
    chosenTargets.length < activeRequest.targets.length &&
    chosenTargets.length >=
      activeRequest.targets.reduce((last, spec, index) => (spec.upTo ? last : index + 1), 0);
  const handleDoneTargets = () => {
    sendDecision({ action: 'chooseTargets', targets: chosenTargets });
    setChosenTargets([]);
  };

  const handleTargetPlayer = (seat: number) => {
    // A creature that enters attacking, or reselects, attacks the player clicked.
    if (activeRequest?.kind === 'chooseAttackTarget') {
      const option = activeRequest.options.find((o) => o.kind === 'player' && o.value === seat);
      if (option) sendDecision({ action: 'chooseAttackTarget', target: option });
      return;
    }
    // A creature in hand attacks the player clicked.
    if (activeRequest?.kind === 'declareAttackers' && aimingAttackerId !== null) {
      const match = activeRequest.defenders.find((d) => d.kind === 'player' && d.value === seat);
      if (match) {
        const next = new Map(pendingAttacks);
        next.set(aimingAttackerId, { qty: '1', defender: match });
        setPendingAttacks(next);
      }
      setAimingAttackerId(null);
      return;
    }
    handleSelectTargetChoice({ kind: 'player', value: seat });
  };

  const handleCastSpell = (groupId: GroupId) => {
    sendDecision({ action: 'castSpell', groupId });
  };

  const handleSpecialAction = (groupId: GroupId, special: SpecialActionKind) => {
    sendDecision({ action: 'special', groupId, special });
  };

  const handleTakeCompanion = (groupId: GroupId) => {
    sendDecision({ action: 'takeCompanion', groupId });
  };

  // A seat may concede at any time, whoever has priority, so the decision goes through the socket
  // of that seat, or through the full socket when the seat has none.
  const handleConcede = (seat: number) => {
    setConcedeSeat(null);
    const message = encodeClientMessage({
      type: 'decision',
      decision: { action: 'concede', seat },
    });
    const seatWs = socketsRef.current.seats.get(seat);
    if (seatWs?.readyState === WebSocket.OPEN) {
      seatWs.send(message);
    } else if (socketsRef.current.full?.readyState === WebSocket.OPEN) {
      socketsRef.current.full.send(message);
    }
  };

  const findBattlefieldGroup = (id: GroupId) => currentView?.battlefield.find((g) => g.id === id);

  /** What a click on a permanent can do, for the seat that decides now. */
  const actionsOfPermanent = (group: GroupView | Group): CardAction[] => {
    if (!currentView) return [];
    const request = canViewerAct ? activeRequest : null;
    const isPaying = request?.kind === 'payMana' || request?.kind === 'modifyDieRoll';
    return permanentActions(group, {
      cardName: getGroupCardInfo(group, cardCache).name,
      legalActions: isPaying
        ? request.manaAbilities
        : request?.kind === 'priority'
          ? request.actions
          : [],
      isPriority: isPaying || request?.kind === 'priority',
      prioritySeat: request && 'seat' in request ? request.seat : viewerSeat,
      isOwnTurn: currentView.activePlayer === group.state.controller,
      isStackEmpty: currentView.stack.length === 0,
      abilityTexts: currentView.abilityTexts,
      blockedAbilities: request?.kind === 'priority' ? request.blockedAbilities : undefined,
    });
  };

  const runPermanentAction = (groupId: GroupId, { run }: CardAction, qty: Qty) => {
    if (run.kind === 'special') {
      handleSpecialAction(groupId, run.action);
    } else if (run.kind === 'ability') {
      sendDecision({
        action: 'activateAbility',
        groupId,
        abilityIndex: run.abilityIndex,
        qty,
        colorChoices: null,
      });
    }
  };

  const handleTileClick = (group: GroupView | Group, part?: PendingPart) => {
    if (boardPick) {
      if (boardPick.candidates.includes(group.id)) handleBoardPick(group);
      return;
    }
    if (activeRequest?.kind === 'chooseTargets') {
      if (legalTargetGroupIds.includes(group.id)) {
        handleSelectTargetChoice({ kind: 'object', value: group.id });
      }
      return;
    }

    if (activeRequest?.kind === 'declareAttackers') {
      if (aimingAttackerId !== null) {
        const match = activeRequest.defenders.find(
          (d) => (d.kind === 'planeswalker' || d.kind === 'battle') && d.value === group.id,
        );
        if (match) {
          const next = new Map(pendingAttacks);
          next.set(aimingAttackerId, { qty: '1', defender: match });
          setPendingAttacks(next);
          setAimingAttackerId(null);
          return;
        }
      }
      if (activeRequest.legalAttackers.includes(group.id)) {
        if (pendingAttacks.has(group.id)) {
          const next = new Map(pendingAttacks);
          next.delete(group.id);
          setPendingAttacks(next);
        } else {
          if (group.qty !== '1') {
            const info = getGroupCardInfo(group, cardCache);
            setPileDialog({
              kind: 'attack',
              groupId: group.id,
              groupName: info.name,
              maxQty: group.qty,
              defenders: activeRequest.defenders,
            });
          } else if (activeRequest.defenders.length > 1) {
            // With more than one player to attack, the creature attacks the player clicked
            // next. A second click on it puts it down.
            setAimingAttackerId((prev) => (prev === group.id ? null : group.id));
          } else {
            const next = new Map(pendingAttacks);
            const defaultTarget = activeRequest.defenders[0] ?? { kind: 'player', value: 0 };
            next.set(group.id, { qty: '1', defender: defaultTarget });
            setPendingAttacks(next);
          }
        }
      }
      return;
    }

    if (activeRequest?.kind === 'declareBlockers') {
      // A creature already blocking is picked back up: its block is undone, and its arrow
      // follows the pointer again until it goes on an attacker or is dropped elsewhere.
      const partBlock = blockOfPart(part);
      if (part?.role === 'block' && partBlock !== null) {
        setPendingBlocks((prev) => removeBlock(prev, partBlock));
        setSelectedBlockerId(group.id);
        return;
      }
      if (selectedBlockerId === group.id) {
        setSelectedBlockerId(null);
        return;
      }
      const blocker =
        selectedBlockerId === null ? undefined : findBattlefieldGroup(selectedBlockerId);
      if (!blocker || !activeRequest.attackers.includes(group.id)) {
        // Any other blocker that can still block is picked up instead.
        const pile = findBattlefieldGroup(group.id);
        if (
          activeRequest.legalBlockers.includes(group.id) &&
          pile &&
          freeBlockers(pendingBlocks, pile) > 0n
        ) {
          setSelectedBlockerId(group.id);
        }
        return;
      }
      setSelectedBlockerId(null);
      const free = freeBlockers(pendingBlocks, blocker);
      const attackerPile = findBattlefieldGroup(group.id) ?? group;
      // A click on attackers that a block took from their pile joins that block. A click on
      // the rest of the pile, or on a single attacker, takes attackers of its own.
      const joined =
        part?.role === 'blocked' && partBlock !== null
          ? pendingBlocks.find((b) => b.id === partBlock)
          : undefined;
      const attackers = joined
        ? BigInt(joined.attackers)
        : attackersLeft(pendingBlocks, attackerPile);
      if (free <= 0n || attackers <= 0n) return;
      // One blocker blocks one attacker, split off its pile if it has one.
      if (free === 1n && (!joined || attackers === 1n)) {
        addBlocks(blocker.id, group.id, [{ blockers: '1', attackers: '1' }], joined?.id ?? null);
        return;
      }
      setPileDialog({
        kind: 'block',
        blockerId: blocker.id,
        blockerName: getGroupCardInfo(blocker, cardCache).name,
        attackerId: group.id,
        attackerName: getGroupCardInfo(group, cardCache).name,
        freeBlockers: free.toString(),
        attackers: attackers.toString(),
        joins: joined?.id ?? null,
      });
      return;
    }

    // A click does the one thing the permanent can do, or asks which of them (rules 116.2, 602).
    const actions = actionsOfPermanent(group);
    const direct = directAction(group, actions, activeRequest?.kind !== 'priority');
    if (direct) {
      runPermanentAction(group.id, direct, '1');
    } else if (actions.length > 0) {
      setAbilityMenuId(group.id);
    }
  };

  // A blocker or attacker in hand is dropped by a click anywhere but on what can take it, or
  // by Escape.
  const aimingBlock = selectedBlockerId !== null && pileDialog === null;
  const aimingAttack = aimingAttackerId !== null && pileDialog === null;
  useEffect(() => {
    if (!aimingBlock && !aimingAttack) return undefined;
    const drop = () => {
      setSelectedBlockerId(null);
      setAimingAttackerId(null);
    };
    const onClick = (e: MouseEvent) => {
      const target = e.target instanceof Element ? e.target : null;
      if (target?.closest('.bf-tile[role="button"], .who.target-legal, [role="dialog"]')) return;
      drop();
    };
    const onKey = (e: KeyboardEvent) => {
      if (e.key === 'Escape') drop();
    };
    window.addEventListener('click', onClick);
    window.addEventListener('keydown', onKey);
    return () => {
      window.removeEventListener('click', onClick);
      window.removeEventListener('keydown', onKey);
    };
  }, [aimingBlock, aimingAttack]);

  const handleCancelCast = () => {
    setChosenTargets([]);
    sendDecision({ action: 'cancelCast' });
  };

  const handleAutoPay = () => {
    sendDecision({ action: 'payMana', auto: true });
  };

  const handleConfirmAttackers = () => {
    const attacks = Array.from(pendingAttacks.entries()).map(
      ([gId, decl]) => [gId, decl.qty, decl.defender] as [GroupId, Qty, AttackTarget],
    );
    // The picks stay on screen until the declared view replaces them, so the attackers do not
    // turn back upright and tap again while the game answers. A new request clears them.
    sendDecision({ action: 'declareAttackers', attacks });
  };

  const handleConfirmBlockers = () => {
    // Like attacks, the blocks stay on screen until the declared view replaces them.
    sendDecision({ action: 'declareBlockers', blocks: toAssignments(pendingBlocks) });
    setSelectedBlockerId(null);
  };

  const handleConfirmColorChoice = (choices: [ManaColor, Qty][]) => {
    sendDecision({ action: 'chooseColorChoice', choices });
    setColorChoiceModal(null);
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
    if (!gameId) return;
    try {
      const replay = await fetchGameReplay(gameId);
      const newGameId = await startReplayGame({ replay, upto });
      // The rewound game opens from the same point of view, such as the Sandbox.
      onSwitchGame?.(newGameId, povRef.current);
    } catch (err: unknown) {
      // The game goes on: the failed rewind is said on the table like any refused action.
      notify(err instanceof Error ? err.message : 'Rewind failed');
    }
  };

  // Card zoom handlers. The zoom sits beside the piles of the seat that holds the card.
  const makeZoomHandlers = (seat: number, fromHand = false) => ({
    onHoverCard: (srcs: string[], targetRect: DOMRect | null, notes: string[] = []) => {
      if (srcs.length > 0 || notes.length > 0) {
        setZoomState({ srcs, notes, targetRect, seat, pinned: false, fromHand });
      }
    },
    onLeaveCard: () => {
      setZoomState((prev) => (prev?.pinned ? prev : null));
    },
    onHoverDungeon: (dungeon: DungeonZoom, targetRect: DOMRect) => {
      setZoomState({ srcs: [], notes: [], targetRect, seat, pinned: false, fromHand, dungeon });
    },
    onContextMenuCard: (
      srcs: string[],
      targetRect: DOMRect | null,
      notes: string[] = [],
      permanent?: GroupView | Group,
    ) => {
      if (srcs.length > 0 || permanent) {
        setZoomState({ srcs, notes, targetRect, seat, pinned: true, permanent, fromHand });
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
    activeRequest?.kind === 'openingHandActions' ||
    activeRequest?.kind === 'discardToHandSize';
  // The controller of a player makes that player's choices from that player's hand
  // (rule 724.5).
  const controlledSeat =
    activeDeciderSeat !== null &&
    activeDeciderSeat !== viewerSeat &&
    currentView.players[activeDeciderSeat]?.controlledBy === viewerSeat
      ? activeDeciderSeat
      : null;
  const handSeat =
    pov === 'sandbox' && choiceNeedsHand ? activeRequest.seat : (controlledSeat ?? viewerSeat);
  const handPlayer = currentView.players[handSeat];
  const viewerHand: (GroupView | Group)[] | null =
    handPlayer && 'hand' in handPlayer && Array.isArray(handPlayer.hand) ? handPlayer.hand : null;
  const handGroups = (viewerHand ?? []).map((g) => ({ id: g.id, qty: g.qty }));
  // The cards outside the hand that the seat has a way to cast, shown in a second hand.
  const outsideCards = handPlayer
    ? outsideHandCards(
        handPlayer.castableOutsideHand,
        handPlayer.graveyard,
        currentView.exile,
        currentView.command,
        currentView.outsideGame,
      )
    : [];
  const storedOrder = handOrders[handSeat];
  const viewerHandOrder =
    storedOrder && orderMatchesHand(storedOrder, handGroups)
      ? storedOrder
      : canShowEachCard(handGroups)
        ? reconcileHandOrder([], handGroups, new Set(), serialFrom(0))
        : null;

  // Other seats above the viewer, in turn order from left to right
  const otherSeats = opponentSeatsInTurnOrder(viewerSeat, playerCount);

  // Priority and decision active flags
  const priorityPlayerIndex = currentView.priorityPlayer;
  // Arranging cards put into a library is asked of its owner, who is not necessarily the
  // player the view still names as holding priority.
  const priorityPlayerName =
    priorityPlayerIndex !== null && activeRequest?.kind !== 'orderLibraryCards'
      ? (playerNames[priorityPlayerIndex] ?? null)
      : null;
  const canViewerAct =
    !readOnly &&
    (pov === 'sandbox' || activeDeciderSeat === null || activeDeciderSeat === viewerSeat);

  // The permanent whose menu is open, as it is now. The menu closes when it leaves.
  const menuPermanent = abilityMenuId === null ? undefined : findBattlefieldGroup(abilityMenuId);

  // The spell or ability that asks the pending question, with its rules text, as the stack
  // shows it. Its name is also the name the dialogs use, when the engine knows it.
  const asker = askerText(activeRequest);
  const targetAbility = activeRequest?.kind === 'chooseTargets' ? asker : undefined;

  // A question answered by clicking permanents on the board, such as a sacrifice cost.
  const boardPick = canViewerAct ? boardPickOf(activeRequest, currentView.battlefield) : null;
  // The doors of Rooms a click picks: the ones the player can unlock now for their cost, or the
  // ones an effect asks the player to choose from.
  const doorPicks =
    boardPick?.kind === 'door'
      ? boardPick.doors.map((door) => ({ groupId: boardPick.room, door }))
      : viewerDecides
        ? unlockableDoors(activeRequest)
        : [];
  const doorAction: DoorAction =
    boardPick?.kind === 'door' ? (boardPick.unlock ? 'unlock' : 'lock') : 'payToUnlock';
  const handleDoorClick = (group: GroupView | Group, door: number) => {
    if (boardPick?.kind === 'door') {
      sendDecision({ action: 'chooseDoor', door });
    } else {
      handleSpecialAction(group.id, { kind: 'unlockDoor', door });
    }
  };
  const picked: Picked =
    pickedFor.index === currentView.decisionIndex ? pickedFor.picked : new Map<GroupId, Qty>();
  const setPicked = (next: Map<GroupId, Qty>) => {
    setPickedFor({ index: currentView.decisionIndex, picked: next });
  };
  const handleBoardPick = (group: GroupView | Group) => {
    if (!boardPick) return;
    if (boardPick.kind === 'copy') {
      sendDecision({ action: 'chooseCopy', choice: group.id });
      return;
    }
    if (boardPick.kind === 'attackTarget') {
      const option =
        activeRequest?.kind === 'chooseAttackTarget'
          ? activeRequest.options.find((o) => o.kind !== 'player' && o.value === group.id)
          : undefined;
      if (option) sendDecision({ action: 'chooseAttackTarget', target: option });
      return;
    }
    if (boardPick.kind === 'attachment') {
      sendDecision({ action: 'chooseAttachment', target: group.id });
      return;
    }
    if (boardPick.kind === 'legend') {
      sendDecision({ action: 'chooseLegend', keep: group.id });
      return;
    }
    // The rooms of a dungeon are chosen on its card, not on a permanent.
    if (boardPick.kind === 'room' || boardPick.kind === 'door') return;
    if (boardPick.kind === 'damageSource') {
      sendDecision({ action: 'chooseDamageSource', source: group.id });
      return;
    }
    if (boardPick.kind === 'replacement') {
      const optionIndex = boardPick.optionOf.get(group.id);
      if (optionIndex !== undefined) sendDecision({ action: 'chooseReplacement', optionIndex });
      return;
    }
    if (boardPick.kind === 'sector') {
      const next = new Map(picked);
      const current = Number(next.get(group.id) ?? '0');
      const nextSector = (current % 3) + 1;
      next.set(group.id, nextSector.toString());
      setPicked(next);
      return;
    }
    if (boardPick.kind === 'party') {
      const next = new Map(picked);
      if (canAddPartyMember(boardPick, picked, group.id)) {
        const count = Number(next.get(group.id) ?? '0') + 1;
        next.set(group.id, count.toString());
      } else {
        next.delete(group.id);
      }
      setPicked(next);
      return;
    }
    if (boardPick.kind === 'sticker') {
      sendDecision({ action: 'chooseStickerTarget', target: group.id });
      return;
    }
    const next = new Map(picked);
    if (next.has(group.id)) {
      next.delete(group.id);
      setPicked(next);
      return;
    }
    const max = boardPick.max.get(group.id) ?? '1';
    if (max === '1') {
      next.set(group.id, '1');
      setPicked(next);
      return;
    }
    setPickPile({
      groupId: group.id,
      name: getGroupCardInfo(group, cardCache, tokenArt).name,
      max,
      initial: defaultPileQty(boardPick, picked, group.id).toString(),
    });
  };
  const confirmBoardPick = () => {
    if (!boardPick || !pickReady(boardPick, picked)) return;
    if (boardPick.kind === 'party') {
      const creatures: GroupId[] = [];
      for (const [gid, qty] of picked) {
        const count = Number(qty);
        for (let i = 0; i < count; i++) creatures.push(gid);
      }
      sendDecision({ action: 'chooseParty', creatures });
      return;
    }
    if (boardPick.kind === 'sector') {
      const sectors: [GroupId, number[]][] = boardPick.candidates.map((id) => {
        const count = boardPick.counts.get(id) ?? 1;
        const sector = Number(picked.get(id) ?? '1') - 1;
        return [id, Array.from({ length: count }, () => sector)];
      });
      sendDecision({ action: 'chooseSector', sectors });
      return;
    }
    const choices: [GroupId, Qty][] = [...picked];
    sendDecision(
      boardPick.kind === 'crew'
        ? { action: 'chooseCrew', choices }
        : { action: 'chooseSacrifice', choices },
    );
  };
  const boardPickConfirmLabel =
    boardPick?.kind === 'crew'
      ? 'Crew'
      : boardPick?.kind === 'party'
        ? 'Confirm party'
        : boardPick?.kind === 'sector'
          ? 'Confirm sectors'
          : 'Sacrifice';
  const boardPickPanel = boardPick
    ? {
        status: pickStatus(boardPick, picked, asker?.name ?? ''),
        ability: asker,
        ...(boardPick.kind === 'sacrifice' ||
        boardPick.kind === 'crew' ||
        boardPick.kind === 'party' ||
        boardPick.kind === 'sector'
          ? {
              confirm: {
                label: boardPickConfirmLabel,
                ready: pickReady(boardPick, picked),
                onConfirm: confirmBoardPick,
              },
            }
          : {}),
        ...(boardPick.kind === 'copy' && boardPick.optional
          ? {
              decline: {
                label: "Don't copy",
                onDecline: () => {
                  sendDecision({ action: 'chooseCopy', choice: null });
                },
              },
            }
          : {}),
        ...(boardPick.kind === 'attachment' && boardPick.optional
          ? {
              decline: {
                label: "Don't attach",
                onDecline: () => {
                  sendDecision({ action: 'chooseAttachment', target: null });
                },
              },
            }
          : {}),
      }
    : undefined;
  // Auto pass passes a priority right after it arrives. Showing each of those would make the
  // pass button, the priority line and the deciding seat outline blink from seat to seat, so
  // they keep their last value until play stops for someone, then go straight to that seat.
  const autoPassing =
    activeRequest !== null && shouldAutoPass(activeRequest, fullControl, currentView);
  const decidingSeat = activeDeciderSeat !== null && !canViewerAct ? activeDeciderSeat : null;
  if (
    !autoPassing &&
    (heldStatus.priority !== priorityPlayerName ||
      heldStatus.waiting !== decidingSeat ||
      heldStatus.decider !== activeDeciderSeat)
  ) {
    setHeldStatus({
      priority: priorityPlayerName,
      waiting: decidingSeat,
      decider: activeDeciderSeat,
    });
  }
  const shownPriorityName = autoPassing ? heldStatus.priority : priorityPlayerName;
  const shownWaiting = autoPassing ? heldStatus.waiting : decidingSeat;
  const shownDecider = autoPassing ? heldStatus.decider : activeDeciderSeat;
  const decisionInFlight = sentFor !== null && sentFor === currentView.decisionIndex;
  const canPassPriority =
    activeRequest?.kind === 'priority' && canViewerAct && !autoPassing && !decisionInFlight;
  const askedText = choiceText(activeRequest, playerNames, currentView.step === 'cleanup');
  const waitingForSeat =
    shownWaiting !== null ? { index: shownWaiting, name: playerNames[shownWaiting] ?? '' } : null;

  // While an attacker waits for its target, the planeswalkers and battles it can attack light up.
  const attackTargetIds =
    aimingAttack && activeRequest?.kind === 'declareAttackers'
      ? activeRequest.defenders.flatMap((d) => (d.kind === 'player' ? [] : [d.value]))
      : canViewerAct && activeRequest?.kind === 'chooseAttackTarget'
        ? activeRequest.options.flatMap((d) => (d.kind === 'player' ? [] : [d.value]))
        : [];

  // Targets that are cards in a graveyard have no tile on the board, so they are chosen from a list.
  const offBoardTargetIds = legalTargetGroupIds.filter(
    (id) =>
      !currentView.battlefield.some((g) => g.id === id) &&
      !currentView.stack.some((g) => g.id === id),
  );

  /** The name and picture of a card or permanent that the table can see, for the prompts. */
  const infoOfGroup = (id: GroupId) => {
    const found =
      currentView.battlefield.find((g) => g.id === id) ??
      currentView.stack.find((g) => g.id === id) ??
      viewerHand?.find((g) => g.id === id) ??
      currentView.exile.find((g) => g.id === id) ??
      currentView.players
        .reduce<(GroupView | Group)[]>((all, p) => all.concat(p.graveyard), [])
        .find((g) => g.id === id);
    return found ? getGroupCardInfo(found, cardCache, tokenArt) : undefined;
  };
  const nameOfGroup = (id: GroupId): string | undefined => infoOfGroup(id)?.name;
  // A choice between the faces of a card names the whole card, such as both halves of a Room.
  const printedNameOfGroup = (id: GroupId): string | undefined => {
    const info = infoOfGroup(id);
    return info?.printedName ?? info?.name;
  };
  const pictureOfGroup = (id: GroupId): string | null => {
    const info = infoOfGroup(id);
    return info?.printingId ? cardImageUrl(info.printingId, info.faceIndex ?? 0, 'grid') : null;
  };

  // A spell that divides damage or counters among its targets: each chosen target shows its
  // part with plus and minus on the table, and the prompt panel confirms (rule 601.2d).
  const divisionRequest = canViewerAct ? divisionPickOf(activeRequest) : null;
  const divisionParts = divisionRequest
    ? divisionFor.index === currentView.decisionIndex &&
      divisionFor.parts.length === divisionRequest.targets.length
      ? divisionFor.parts
      : (evenDivision(divisionRequest.total, divisionRequest.targets.length) ??
        divisionRequest.targets.map(() => 1))
    : [];
  const division = divisionRequest
    ? buildDivisionControls({
        total: divisionRequest.total,
        targets: divisionRequest.targets,
        parts: divisionParts,
        playerNames,
        battlefield: currentView.battlefield,
        stack: currentView.stack,
        viewerHand,
        graveyards: currentView.players.map((p) => p.graveyard),
        cardCache,
        tokenArt,
        onChange: (nextParts) => {
          setDivisionFor({ index: currentView.decisionIndex, parts: nextParts });
        },
      })
    : null;
  const confirmDivision = () => {
    if (!divisionRequest || !isValidDivision(divisionRequest.total, divisionParts)) return;
    sendDecision({ action: 'chooseDivision', parts: divisionParts });
  };
  const activeBoardPick =
    divisionRequest && division
      ? {
          status: divisionStatus(divisionRequest.total, divisionParts),
          ability: asker,
          confirm: {
            label: 'Confirm',
            ready: isValidDivision(divisionRequest.total, divisionParts),
            onConfirm: confirmDivision,
          },
          ...(division.extras.length > 0 ? { extraParts: division.extras } : {}),
        }
      : boardPickPanel;

  const renderSeat = (seatIdx: number, isViewer: boolean) => {
    const player = currentView.players[seatIdx];
    if (!player) {
      return null;
    }
    const libraryCount = 'libraryCount' in player ? player.libraryCount : sumQty(player.library);
    const libraryTop = 'libraryTop' in player ? player.libraryTop : null;
    const handCount = 'handCount' in player ? player.handCount : sumQty(player.hand);
    const revealedHand =
      pov === 'sandbox' && 'hand' in player && Array.isArray(player.hand)
        ? player.hand
        : 'revealedOpeningHand' in player
          ? (player.revealedOpeningHand ?? null)
          : null;
    return (
      <SeatBattlefield
        key={seatIdx}
        seatIndex={seatIdx}
        seatName={playerNames[seatIdx] ?? `Seat ${(seatIdx + 1).toString()}`}
        life={player.life}
        handCount={handCount}
        revealedHand={revealedHand}
        manaPool={player.manaPool}
        counters={player.counters}
        isViewer={isViewer}
        isSandbox={pov === 'sandbox'}
        battlefield={currentView.battlefield}
        libraryCount={libraryCount}
        libraryTop={libraryTop}
        graveyard={player.graveyard}
        cardCache={cardCache}
        tokenArt={tokenArt}
        legalTargetIds={boardPick ? boardPick.candidates : legalTargetGroupIds}
        pickedQty={picked}
        divisionByGroup={division?.byGroup}
        seatDivision={division?.bySeat.get(seatIdx)}
        boardPickKind={boardPick?.kind}
        isSeatTargetCandidate={legalTargetSeats.includes(seatIdx)}
        isAttackCandidate={
          (aimingAttack &&
            activeRequest?.kind === 'declareAttackers' &&
            activeRequest.defenders.some((d) => d.kind === 'player' && d.value === seatIdx)) ||
          (canViewerAct &&
            activeRequest?.kind === 'chooseAttackTarget' &&
            activeRequest.options.some((o) => o.kind === 'player' && o.value === seatIdx))
        }
        isActivePlayer={currentView.activePlayer === seatIdx}
        isMustDecide={shownDecider === seatIdx}
        commanders={currentView.commanders}
        command={currentView.command}
        commanderDamageLimit={currentView.commanderDamageLimit}
        dungeons={currentView.dungeons}
        roomChoice={
          canViewerAct && activeRequest?.kind === 'chooseRoom'
            ? { dungeon: activeRequest.dungeon, options: activeRequest.options }
            : null
        }
        onChooseRoom={(room) => {
          sendDecision({ action: 'chooseRoom', room });
        }}
        playerNames={playerNames}
        hasLeft={player.hasLeft}
        seatTags={seatTagsOf(currentView, seatIdx, playerNames)}
        seatMenu={
          isViewer && !readOnly && pov !== 'sandbox'
            ? {
                alwaysMoveToCommandZone: alwaysCommandZone[seatIdx] === true,
                onToggleAlwaysMove: () => {
                  toggleAlwaysCommandZone(seatIdx);
                },
                onConcede: () => {
                  setConcedeSeat(seatIdx);
                },
              }
            : undefined
        }
        playerCount={playerCount}
        legalAttackerIds={
          activeRequest?.kind === 'declareAttackers' ? activeRequest.legalAttackers : undefined
        }
        pendingParts={pendingParts}
        legalBlockerIds={
          activeRequest?.kind === 'declareBlockers' ? activeRequest.legalBlockers : undefined
        }
        selectedBlockerId={selectedBlockerId ?? aimingAttackerId}
        clickableManaSourceIds={clickableManaSourceIds}
        activatableIds={activatableIds}
        doorPicks={doorPicks}
        doorAction={doorAction}
        onDoorClick={handleDoorClick}
        attackTargetIds={attackTargetIds}
        onTileClick={handleTileClick}
        onPlayerTargetClick={handleTargetPlayer}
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

  const secondBar = (
    <SecondBar
      turnNumber={currentView.turnNumber}
      activePlayer={currentView.activePlayer}
      phase={currentView.phase}
      step={currentView.step}
      playerCount={playerCount}
      playerNames={playerNames}
      pov={pov}
      onPovChange={requestPov}
      hidePov={readOnly}
      dayNight={currentView.dayNight ?? null}
    />
  );

  return (
    <DialogOpenContext value={closeZoom}>
      <div
        className="table-screen"
        role="region"
        aria-label="Table screen"
        data-seats={playerCount}
      >
        {/* The turn and phase bar sits at the right of the top bar. */}
        {replayControls ?? (topBarSlot ? createPortal(secondBar, topBarSlot) : secondBar)}

        <div className="table-main">
          <div className="table-body">
            {/* Main Battlefield Field */}
            <div ref={fieldRef} className="table-field field">
              <CardZoom
                zoomState={zoomState}
                fieldRef={fieldRef}
                onDismiss={closeZoom}
                onInspectWhy={setWhyInspectorPermanent}
              />

              {/* Other seats stacked above, the viewer's seat at the bottom */}
              <div className="other-seats">
                {otherSeats.map((seatIdx) => renderSeat(seatIdx, false))}
              </div>
              <div className="viewer-seat-area">{renderSeat(viewerSeat, true)}</div>
              {activeRequest?.kind === 'gameOver' && activeRequest !== closedGameOver && (
                <GameOverBanner
                  winnerName={
                    activeRequest.winner === null
                      ? null
                      : (playerNames[activeRequest.winner] ??
                        `Seat ${(activeRequest.winner + 1).toString()}`)
                  }
                  reason={activeRequest.reason}
                  details={currentView.log.filter((line) => line.includes(' lost: '))}
                  onNewGame={readOnly ? undefined : handleNewGame}
                  onClose={
                    readOnly
                      ? () => {
                          setClosedGameOver(activeRequest);
                        }
                      : undefined
                  }
                />
              )}
              {/* The hand floats over the bottom of the battlefield. It shows the top of its
                cards until the pointer comes over it, or while it decides something. */}
              <div className="hand-dock">
                <TableNotice notice={notice} />
                {((viewerHand?.length ?? 0) > 0 || outsideCards.length === 0) && (
                  <HandArea
                    seat={handSeat}
                    onPickChange={setHandPick}
                    seatName={playerNames[handSeat] ?? `Seat ${(handSeat + 1).toString()}`}
                    turnOrder={
                      activeRequest?.kind === 'mulligan'
                        ? turnOrderLabel(handSeat, currentView.activePlayer, playerCount)
                        : undefined
                    }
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
                    onCastSpell={handleCastSpell}
                    onSpecialAction={handleSpecialAction}
                    onMulliganExileAndDraw={handleMulliganExileAndDraw}
                    onOpeningHandAction={handleOpeningHandAction}
                    onConfirmBottom={handleConfirmBottom}
                    onConfirmDiscard={handleConfirmDiscard}
                    onNotice={notify}
                    {...makeZoomHandlers(handSeat, true)}
                  />
                )}
                <OutsideHandArea
                  seat={handSeat}
                  cards={outsideCards}
                  cardCache={cardCache}
                  decisionRequest={activeRequest}
                  canAct={canViewerAct}
                  onPlayLand={handlePlayLand}
                  onCastSpell={handleCastSpell}
                  onTakeCompanion={handleTakeCompanion}
                  onActivateAbility={(groupId, abilityIndex) => {
                    sendDecision({
                      action: 'activateAbility',
                      groupId,
                      abilityIndex,
                      qty: '1',
                      colorChoices: null,
                    });
                  }}
                  abilityTexts={currentView.abilityTexts}
                  commanders={currentView.commanders}
                  onNotice={notify}
                  {...makeZoomHandlers(handSeat, true)}
                />
              </div>

              {!readOnly && (
                <LoopControls
                  isRecording={isRecording}
                  onStartRecording={handleStartRecording}
                  onStopRecording={handleStopRecording}
                  onRepeatRecorded={handleRepeatRecorded}
                  disabled={activeRequest?.kind === 'gameOver'}
                />
              )}
            </div>

            {/* Side Column */}
            <aside className="table-side side">
              <div className="side-scroll">
                <StackPanel
                  stack={currentView.stack}
                  texts={currentView.stackTexts}
                  battlefield={currentView.battlefield}
                  tokenArt={tokenArt}
                  cardCache={cardCache}
                  playerNames={playerNames}
                  onHoverEntry={setHoveredStackGroup}
                  legalTargetIds={
                    boardPick?.kind === 'damageSource'
                      ? boardPick.candidates
                      : canViewerAct
                        ? legalTargetGroupIds
                        : []
                  }
                  onTargetEntry={(group) => {
                    if (boardPick?.kind === 'damageSource') {
                      handleBoardPick(group);
                      return;
                    }
                    handleSelectTargetChoice({ kind: 'object', value: group.id });
                  }}
                />
                <GameLogPanel log={currentView.log} />
                {!readOnly && pov === 'sandbox' && (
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
              </div>
              {!readOnly && (
                <PassPriorityControl
                  shortcut={
                    activeRequest?.kind === 'shortcutProposal' && canViewerAct
                      ? {
                          proposerName:
                            playerNames[activeRequest.proposer] ??
                            `Seat ${(activeRequest.proposer + 1).toString()}`,
                          times: activeRequest.times,
                          shortened: activeRequest.shortened,
                          onAccept: () => {
                            sendDecision({ action: 'acceptShortcut' });
                          },
                          onShorten: (times: string) => {
                            sendDecision({ action: 'shortenShortcut', times });
                          },
                        }
                      : undefined
                  }
                  priorityPlayerName={askedText === null ? shownPriorityName : null}
                  canPass={canPassPriority}
                  onPass={handlePassPriority}
                  gameOver={activeRequest?.kind === 'gameOver'}
                  choiceText={askedText}
                  fullControl={controlSeat !== null && fullControl[controlSeat] === true}
                  controlSeatName={controlSeat !== null ? (playerNames[controlSeat] ?? null) : null}
                  onToggleFullControl={
                    controlSeat !== null
                      ? () => {
                          toggleFullControl(controlSeat);
                        }
                      : undefined
                  }
                  waitingFor={waitingForSeat?.name ?? null}
                  onViewWaitingSeat={
                    waitingForSeat
                      ? () => {
                          requestPov(waitingForSeat.index);
                        }
                      : undefined
                  }
                  isPayMana={activeRequest?.kind === 'payMana'}
                  payCost={activeRequest?.kind === 'payMana' ? activeRequest.remaining : undefined}
                  payPool={activeRequest?.kind === 'payMana' ? activeRequest.manaPool : undefined}
                  canAutoPay={activeRequest?.kind === 'payMana' ? activeRequest.canAutoPay : false}
                  onAutoPay={handleAutoPay}
                  confirmPick={handPick ?? undefined}
                  mulligan={
                    activeRequest?.kind === 'mulligan' && canViewerAct
                      ? { onKeep: handleKeep, onMulligan: handleMulligan }
                      : undefined
                  }
                  openingHand={
                    activeRequest?.kind === 'openingHandActions' && canViewerAct
                      ? {
                          count: activeRequest.cards.length,
                          onDone: handleFinishOpeningHand,
                        }
                      : undefined
                  }
                  onCancelCast={
                    canViewerAct && canCancel(activeRequest) ? handleCancelCast : undefined
                  }
                  isDeclareAttackers={activeRequest?.kind === 'declareAttackers'}
                  attackCost={attackCostOf(
                    activeRequest?.kind === 'declareAttackers' ? activeRequest.attackCosts : [],
                    pendingAttacks,
                  )}
                  attackCount={Array.from(pendingAttacks.values())
                    .reduce((sum, a) => sum + BigInt(a.qty), 0n)
                    .toString()}
                  onConfirmAttackers={handleConfirmAttackers}
                  isDeclareBlockers={activeRequest?.kind === 'declareBlockers'}
                  blockCount={pendingBlocks
                    .reduce((sum, b) => sum + BigInt(b.blockers), 0n)
                    .toString()}
                  blockCost={
                    activeRequest?.kind === 'declareBlockers'
                      ? activeRequest.blockCost *
                        pendingBlocks.reduce((sum, b) => sum + Number(b.blockers), 0)
                      : 0
                  }
                  onConfirmBlockers={handleConfirmBlockers}
                  isTargeting={activeRequest?.kind === 'chooseTargets'}
                  onDoneTargets={canEndTargets ? handleDoneTargets : undefined}
                  targetCount={chosenTargets.length}
                  totalTargets={
                    activeRequest?.kind === 'chooseTargets' ? activeRequest.targets.length : 1
                  }
                  targetText={
                    activeRequest?.kind === 'chooseTargets'
                      ? targetRequestText(activeRequest, chosenTargets.length, playerNames)
                      : undefined
                  }
                  targetAbility={targetAbility}
                  boardPick={activeBoardPick}
                />
              )}
            </aside>
          </div>

          {/* Hover arrows between stack and source/targets */}
          <ArrowsOverlay hoveredGroupId={hoveredStackGroup?.id ?? null} stack={currentView.stack} />
          {/* Combat is over once the game is: its arrows would cross the winner banner. */}
          <CombatArrows
            links={activeRequest?.kind === 'gameOver' ? [] : combatArrowLinks}
            aimFrom={aimingBlock ? selectedBlockerId : aimingAttack ? aimingAttackerId : null}
            aimRole={aimingAttack ? 'attack' : 'block'}
          />
        </div>

        {/* Sandbox move form, anchored to the clicked pile */}
        {!readOnly && movePopover && (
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

        {pickPile && boardPick && (
          <PileQuantityDialog
            verb={boardPick.kind === 'crew' ? 'Crew' : 'Sacrifice'}
            groupName={pickPile.name}
            {...(boardPick.kind === 'sacrifice'
              ? { objectName: pickPile.name, confirmLabel: (n: string) => `Sacrifice ${n}` }
              : {})}
            maxQty={pickPile.max}
            initialQty={pickPile.initial}
            onConfirm={(qty) => {
              const next = new Map(picked);
              next.set(pickPile.groupId, qty);
              setPicked(next);
              setPickPile(null);
            }}
            onCancel={() => {
              setPickPile(null);
            }}
          />
        )}

        {pileDialog?.kind === 'attack' && (
          <PileQuantityDialog
            verb="Attack"
            groupName={pileDialog.groupName}
            maxQty={pileDialog.maxQty}
            defenders={pileDialog.defenders}
            playerNames={playerNames}
            defenderName={(id) => nameOfGroup(id)}
            onConfirm={(qty, defender) => {
              const next = new Map(pendingAttacks);
              next.set(pileDialog.groupId, { qty, defender });
              setPendingAttacks(next);
              setPileDialog(null);
            }}
            onCancel={() => {
              setPileDialog(null);
            }}
          />
        )}

        {activeRequest?.kind === 'assignCombatDamage' &&
          canViewerAct &&
          damageSentAt !== currentView.decisionIndex && (
            <DamageAssignDialog
              key={currentView.decisionIndex}
              choices={activeRequest.choices}
              nameOf={(id) => {
                const group = currentView.battlefield.find((g) => g.id === id);
                return group ? getGroupCardInfo(group, cardCache).name : 'Creature';
              }}
              playerName={(seat) => playerNames[seat] ?? `Seat ${(seat + 1).toString()}`}
              onConfirm={(assignments) => {
                setDamageSentAt(currentView.decisionIndex);
                sendDecision({ action: 'assignCombatDamage', assignments });
              }}
            />
          )}

        {pileDialog?.kind === 'block' && (
          <BlockAssignDialog
            blockerName={pileDialog.blockerName}
            attackerName={pileDialog.attackerName}
            freeBlockers={pileDialog.freeBlockers}
            attackers={pileDialog.attackers}
            joining={pileDialog.joins !== null}
            onConfirm={(rows) => {
              addBlocks(pileDialog.blockerId, pileDialog.attackerId, rows, pileDialog.joins);
              setPileDialog(null);
            }}
            onCancel={() => {
              setPileDialog(null);
            }}
          />
        )}

        {colorChoiceModal && (
          <ColorChoiceDialog
            options={colorChoiceModal.options}
            amount={colorChoiceModal.amount}
            mode={colorChoiceModal.mode}
            onConfirm={handleConfirmColorChoice}
          />
        )}

        {activeRequest?.kind === 'orderTriggers' && (
          <TriggerOrderDialog
            groups={activeRequest.groups}
            onConfirm={(order) => {
              sendDecision({ action: 'orderTriggers', order });
            }}
          />
        )}

        {activeRequest?.kind === 'chooseFace' && canViewerAct && (
          <FaceChoiceDialog
            key={currentView.decisionIndex}
            options={activeRequest.options}
            sourceName={printedNameOfGroup(activeRequest.spellGroupId)}
            onConfirm={(choiceIndex) => {
              sendDecision({ action: 'chooseFace', choiceIndex });
            }}
            onCancel={canCancel(activeRequest) ? handleCancelCast : undefined}
          />
        )}

        {activeRequest?.kind === 'chooseOutsideGameCard' && canViewerAct && (
          <OutsideCardDialog
            key={currentView.decisionIndex}
            cards={activeRequest.cards}
            cardCache={cardCache}
            onConfirm={(choiceIndex) => {
              sendDecision({ action: 'chooseOutsideGameCard', choiceIndex });
            }}
          />
        )}

        {activeRequest?.kind === 'chooseSticker' && canViewerAct && (
          <StickerSheetDialog
            key={currentView.decisionIndex}
            options={activeRequest.options}
            onConfirm={(sticker) => {
              sendDecision({ action: 'chooseSticker', sticker });
            }}
          />
        )}

        {activeRequest?.kind === 'chooseStickerPosition' && canViewerAct && (
          <StickerPositionDialog
            key={currentView.decisionIndex}
            sticker={activeRequest.sticker}
            names={activeRequest.names}
            onConfirm={(position) => {
              sendDecision({ action: 'chooseStickerPosition', position });
            }}
          />
        )}

        {activeRequest?.kind === 'revealDrawnCard' && canViewerAct && (
          <RevealDrawnDialog
            key={currentView.decisionIndex}
            cardName={nameOfGroup(activeRequest.group) ?? 'a card'}
            onAnswer={(reveal) => {
              sendDecision({ action: 'revealDrawnCard', reveal });
            }}
          />
        )}

        {activeRequest?.kind === 'payWard' && canViewerAct && (
          <WardPayDialog
            key={currentView.decisionIndex}
            cost={activeRequest.cost}
            sourceName={asker?.name ?? nameOfGroup(activeRequest.wardSource)}
            ability={asker}
            onAnswer={(pay) => {
              sendDecision({ action: 'payWard', pay });
            }}
          />
        )}

        {activeRequest?.kind === 'chooseTargets' &&
          canViewerAct &&
          offBoardTargetIds.length > 0 && (
            <CardTargetDialog
              key={`${currentView.decisionIndex.toString()}-${chosenTargets.length.toString()}`}
              options={offBoardTargetIds.map((id) => {
                const holder = currentView.players.findIndex((p) =>
                  p.graveyard.some((g) => g.id === id),
                );
                return {
                  id,
                  name: nameOfGroup(id) ?? 'Card',
                  imageUrl: pictureOfGroup(id),
                  ...(holder >= 0
                    ? {
                        detail: `in ${playerNames[holder] ?? `Seat ${(holder + 1).toString()}`}'s graveyard`,
                      }
                    : {}),
                };
              })}
              prompt={targetRequestText(activeRequest, chosenTargets.length, playerNames)}
              ability={targetAbility}
              current={activeRequest.current.flatMap((c) => (c.kind === 'object' ? [c.value] : []))}
              onConfirm={(id) => {
                handleSelectTargetChoice({ kind: 'object', value: id });
              }}
              onCancel={canCancel(activeRequest) ? handleCancelCast : undefined}
            />
          )}

        {activeRequest?.kind === 'payUnless' && canViewerAct && (
          <PayUnlessDialog
            key={currentView.decisionIndex}
            cost={activeRequest.cost}
            sourceName={asker?.name ?? nameOfGroup(activeRequest.source)}
            ability={asker}
            onAnswer={(pay) => {
              sendDecision({ action: 'payUnless', pay });
            }}
          />
        )}

        {activeRequest?.kind === 'chooseNamed' && canViewerAct && (
          <NamedChoiceDialog
            key={currentView.decisionIndex}
            options={activeRequest.options}
            words={activeRequest.words}
            choiceKind={activeRequest.choiceKind}
            sourceName={asker?.name ?? nameOfGroup(activeRequest.object)}
            ability={asker}
            playerNames={playerNames}
            errorMessage={namedChoiceError}
            onChoose={(choice, name) => {
              setNamedChoiceError(null);
              pendingNamedChoiceRef.current = true;
              sendDecision({ action: 'chooseNamed', choice, name: name ?? null });
            }}
          />
        )}

        {activeRequest?.kind === 'chooseGraveyardCards' && canViewerAct && (
          <GraveyardCardsDialog
            key={currentView.decisionIndex}
            options={activeRequest.options.map((id) => {
              const found = currentView.players
                .reduce<(GroupView | Group)[]>((all, p) => all.concat(p.graveyard), [])
                .find((g) => g.id === id);
              return {
                id,
                name: nameOfGroup(id) ?? 'Card',
                imageUrl: pictureOfGroup(id),
                qty: found ? Number(found.qty) : 1,
              };
            })}
            sourceName={asker?.name ?? nameOfGroup(activeRequest.object)}
            ability={asker}
            max={activeRequest.max ?? undefined}
            onCancel={canCancel(activeRequest) ? handleCancelCast : undefined}
            onConfirm={(choices) => {
              sendDecision({ action: 'chooseGraveyardCards', choices });
            }}
          />
        )}

        {activeRequest?.kind === 'chooseModes' &&
          canViewerAct &&
          (() => {
            const findGroup = (id: GroupId): GroupView | Group | undefined => {
              for (const zone of [
                currentView.stack,
                currentView.battlefield,
                currentView.exile,
                currentView.command,
              ]) {
                const found = zone.find((g) => g.id === id);
                if (found) return found;
              }
              for (const p of currentView.players) {
                const found = p.graveyard.find((g) => g.id === id);
                if (found) return found;
              }
              return undefined;
            };
            const modeSource = findGroup(activeRequest.spellGroupId);
            const chooserNote =
              modeSource && modeSource.state.controller !== activeRequest.seat
                ? `Choosing modes for ${playerNames[modeSource.state.controller] ?? `Seat ${(modeSource.state.controller + 1).toString()}`}'s ability`
                : undefined;
            return (
              <ModeChoiceDialog
                key={currentView.decisionIndex}
                modes={activeRequest.modes}
                minModes={activeRequest.minModes}
                maxModes={activeRequest.maxModes}
                legalModes={activeRequest.legalModes}
                sourceName={nameOfGroup(activeRequest.spellGroupId)}
                allowRepeat={activeRequest.allowRepeat}
                pawprintBudget={activeRequest.pawprintBudget}
                modePawprints={activeRequest.modePawprints}
                modeCosts={activeRequest.modeCosts}
                chooserNote={chooserNote}
                onConfirm={(modes) => {
                  sendDecision({ action: 'chooseModes', modes });
                }}
                onCancel={canCancel(activeRequest) ? handleCancelCast : undefined}
              />
            );
          })()}

        {activeRequest?.kind === 'separatePiles' && canViewerAct && (
          <SeparatePilesDialog
            key={currentView.decisionIndex}
            cards={activeRequest.cards}
            cardCache={cardCache}
            onConfirm={(firstPile) => {
              sendDecision({ action: 'separatePiles', firstPile });
            }}
          />
        )}

        {activeRequest?.kind === 'choosePile' && canViewerAct && (
          <ChoosePileDialog
            key={currentView.decisionIndex}
            piles={activeRequest.piles}
            cardCache={cardCache}
            purpose={activeRequest.purpose}
            onChoose={(pile) => {
              sendDecision({ action: 'choosePile', pile });
            }}
          />
        )}

        <RandomResultsOverlay results={currentView.randomResults} playerNames={playerNames} />

        {activeRequest?.kind === 'callCoinFlip' && canViewerAct && (
          <CoinCallDialog
            key={currentView.decisionIndex}
            sourceName={asker?.name ?? activeRequest.sourceName}
            ability={asker}
            onCall={(side) => {
              sendDecision({ action: 'callCoinFlip', side });
            }}
          />
        )}

        {activeRequest?.kind === 'modifyDieRoll' && canViewerAct && (
          <ModifyDieRollDialog
            key={currentView.decisionIndex}
            rolls={activeRequest.rolls}
            options={activeRequest.options}
            canTapMana={activeRequest.manaAbilities.length > 0}
            sourceName={asker?.name ?? activeRequest.sourceName}
            ability={asker}
            onChoose={(optionIndex, dieIndex) => {
              sendDecision({ action: 'modifyDieRoll', optionIndex, dieIndex });
            }}
          />
        )}

        {activeRequest?.kind === 'ignoreDieRoll' && canViewerAct && (
          <IgnoreDieRollDialog
            key={currentView.decisionIndex}
            rolls={activeRequest.rolls}
            tiedIndices={activeRequest.tiedIndices}
            sourceName={asker?.name ?? activeRequest.sourceName}
            ability={asker}
            onChoose={(dieIndex) => {
              sendDecision({ action: 'ignoreDieRoll', dieIndex });
            }}
          />
        )}

        {activeRequest?.kind === 'chooseStoredDieRolls' && canViewerAct && (
          <StoredDieRollsDialog
            key={currentView.decisionIndex}
            rolls={activeRequest.rolls}
            sourceName={asker?.name ?? activeRequest.sourceName}
            ability={asker}
            onConfirm={(indices) => {
              sendDecision({ action: 'chooseStoredDieRolls', indices });
            }}
          />
        )}

        {activeRequest?.kind === 'chooseX' && canViewerAct && (
          <XValueDialog
            key={currentView.decisionIndex}
            min={activeRequest.min}
            max={activeRequest.max}
            sourceName={asker?.name ?? nameOfGroup(activeRequest.spellGroupId)}
            ability={asker}
            paysLife={activeRequest.paysLife}
            onConfirm={(xValue) => {
              sendDecision({ action: 'chooseX', xValue });
            }}
            onCancel={canCancel(activeRequest) ? handleCancelCast : undefined}
          />
        )}

        {activeRequest?.kind === 'chooseOptional' && canViewerAct && (
          <OptionalAbilityDialog
            key={currentView.decisionIndex}
            sourceName={asker?.name ?? nameOfGroup(activeRequest.ability)}
            ability={asker}
            skipsStep={activeRequest.skipsStep}
            onAnswer={(accept) => {
              sendDecision({ action: 'chooseOptional', accept });
            }}
          />
        )}

        {activeRequest?.kind === 'orderLibraryCards' && canViewerAct && (
          <LibraryOrderDialog
            key={currentView.decisionIndex}
            cards={activeRequest.cards.map((id, index) => ({
              id,
              name: cardCache[activeRequest.cardIds[index] ?? '']?.name ?? 'Card',
              imageUrl: cardPicture(activeRequest.cardIds[index], cardCache),
            }))}
            onAnswer={(order) => {
              sendDecision({ action: 'orderLibraryCards', order });
            }}
          />
        )}

        {activeRequest?.kind === 'chooseDungeon' && canViewerAct && (
          <DungeonChoiceDialog
            key={currentView.decisionIndex}
            options={activeRequest.options.map((cardId) => ({
              cardId,
              name: cardCache[cardId]?.name ?? 'Dungeon',
              imageUrl: cardPicture(cardId, cardCache),
            }))}
            onAnswer={(cardId) => {
              sendDecision({ action: 'chooseDungeon', cardId });
            }}
          />
        )}

        {activeRequest?.kind === 'chooseCommandZone' &&
          canViewerAct &&
          alwaysCommandZone[activeRequest.seat] !== true && (
            <CommandZoneDialog
              key={currentView.decisionIndex}
              cardName={
                cardCache[
                  currentView.commanders.find((c) => c.commander === activeRequest.commander)
                    ?.cardId ?? ''
                ]?.name ??
                nameOfGroup(activeRequest.object) ??
                'Commander'
              }
              zone={activeRequest.zone}
              alwaysMove={alwaysCommandZone[activeRequest.seat] === true}
              onAlwaysMoveChange={(always) => {
                setAlwaysCommandZone((current) => ({ ...current, [activeRequest.seat]: always }));
              }}
              onAnswer={(moveIt) => {
                sendDecision({ action: 'chooseCommandZone', moveIt });
              }}
            />
          )}

        {concedeSeat !== null && (
          <ConcedeDialog
            seatName={playerNames[concedeSeat] ?? `Seat ${(concedeSeat + 1).toString()}`}
            onCancel={() => {
              setConcedeSeat(null);
            }}
            onConfirm={() => {
              handleConcede(concedeSeat);
            }}
          />
        )}

        {activeRequest?.kind === 'chooseReplacement' && !boardPick && (
          <ReplacementChoiceDialog
            options={activeRequest.options}
            onChoose={(optionIndex) => {
              sendDecision({ action: 'chooseReplacement', optionIndex });
            }}
          />
        )}

        {menuPermanent && (
          <AbilityMenuDialog
            group={menuPermanent}
            cardName={getGroupCardInfo(menuPermanent, cardCache).name}
            actions={actionsOfPermanent(menuPermanent)}
            onChoose={(action, qty) => {
              runPermanentAction(menuPermanent.id, action, qty);
              setAbilityMenuId(null);
            }}
            onClose={() => {
              setAbilityMenuId(null);
            }}
          />
        )}

        {whyInspectorPermanent && (
          <WhyInspectorDialog
            group={whyInspectorPermanent}
            cardName={getGroupCardInfo(whyInspectorPermanent, cardCache, tokenArt).name}
            artUrl={(() => {
              const info = getGroupCardInfo(whyInspectorPermanent, cardCache, tokenArt);
              return info.printingId
                ? cardImageUrl(info.printingId, info.faceIndex ?? 0, 'grid')
                : null;
            })()}
            onClose={() => {
              setWhyInspectorPermanent(null);
            }}
          />
        )}
      </div>
    </DialogOpenContext>
  );
}

export interface TableScreenProps {
  readOnly?: boolean;
  frame?: ReplayFrameResponse | null;
  pov?: PointOfView;
  onPovChange?: (pov: PointOfView) => void;
  replayControls?: React.ReactNode;
}

export function TableScreen(props?: TableScreenProps) {
  const [searchParams, setSearchParams] = useSearchParams();
  const gameId = searchParams.get('game');
  const [errorMessage, setErrorMessage] = useState<string | null>(null);

  const handleGameStarted = (newId: string) => {
    setErrorMessage(null);
    setSearchParams({ game: newId });
  };

  const handleError = useCallback(
    (msg: string) => {
      setErrorMessage(msg);
      setSearchParams({});
    },
    [setSearchParams],
  );

  const handleLeaveGame = useCallback(() => {
    setErrorMessage(null);
    setSearchParams({});
  }, [setSearchParams]);

  // The point of view that a game switched to opens with, such as the Sandbox after a rewind.
  const [carriedPov, setCarriedPov] = useState<{ gameId: string; pov: PointOfView } | null>(null);

  const handleSwitchGame = useCallback(
    (newId: string, pov: PointOfView) => {
      setErrorMessage(null);
      setCarriedPov({ gameId: newId, pov });
      setSearchParams({ game: newId });
    },
    [setSearchParams],
  );

  if (props?.readOnly) {
    return (
      <ActiveGameScreen
        readOnly
        readOnlyFrame={props.frame}
        readOnlyPov={props.pov}
        onPovChange={props.onPovChange}
        replayControls={props.replayControls}
      />
    );
  }

  if (!gameId) {
    return <NewGameForm onGameStarted={handleGameStarted} errorMessage={errorMessage} />;
  }

  return (
    <ActiveGameScreen
      key={gameId}
      gameId={gameId}
      onError={handleError}
      onSwitchGame={handleSwitchGame}
      onLeaveGame={handleLeaveGame}
      initialPov={carriedPov?.gameId === gameId ? carriedPov.pov : undefined}
    />
  );
}
