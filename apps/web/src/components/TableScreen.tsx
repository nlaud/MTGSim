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
import type { BandRule } from '../generated/BandRule';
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
import { KEYWORD_NAMES } from './table/keywordNames';
import { playLifeFloats } from './table/lifeFloat';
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
import { CloseZoomOnDialogContext } from './table/closeZoomOnDialog';
import { cardIdsOfRequest, cardPicture } from './table/cardPicture';
import { GraveyardCardsDialog } from './table/GraveyardCardsDialog';
import { NamedChoiceDialog } from './table/NamedChoiceDialog';
import { namedChoiceStatus } from './table/namedChoice';
import { TableNotice } from './table/TableNotice';
import { useTableNotice } from './table/useTableNotice';
import { PayUnlessDialog } from './table/PayUnlessDialog';
import {
  CONVOKE_ACTION,
  directAction,
  permanentActions,
  type CardAction,
} from './table/cardActions';
import { CommandZoneDialog } from './table/CommandZoneDialog';
import { ChoiceOptionDialog } from './table/ChoiceOptionDialog';
import { DungeonChoiceDialog } from './table/DungeonChoiceDialog';
import { TimePileDialog } from './table/TimePileDialog';
import { TimeTravelDialog } from './table/TimeTravelDialog';
import { changedCopies, useTimeTravelPick } from './table/timeTravelPick';
import { VoteDialog } from './table/VoteDialog';
import { LibraryArrangeDialog } from './table/LibraryArrangeDialog';
import { LibraryPickDialog } from './table/LibraryPickDialog';
import { ConcedeDialog } from './table/ConcedeDialog';
import { WardPayDialog } from './table/WardPayDialog';
import { FaceChoiceDialog } from './table/FaceChoiceDialog';
import { OptionalCostsDialog } from './table/OptionalCostsDialog';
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
import { RevealedCardsOverlay } from './table/RevealedCardsOverlay';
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
import {
  allMandatoryChosen,
  chooseForSlot,
  chosenCount,
  endOfGroup,
  keepSingleChoices,
  openSlots,
  slotChoices,
  sameChoice,
  targetRequestText,
} from './table/targetPrompt';
import { canCancel, declineLabel } from './table/cancellable';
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
import {
  canShowEachCard,
  orderMatchesHand,
  reconcileHandOrder,
  type HandCardKey,
} from './table/handOrder';
import { runTableTransition } from './table/viewTransition';
import {
  findDraws,
  findRedeals,
  flyDraws,
  flyHandsOut,
  measureHand,
  slideHand,
} from './table/drawAnimation';
import { capturePlayOrigin, flyPlayedCard } from './table/playAnimation';
import { createPortal, flushSync } from 'react-dom';
import { sumQty } from './cardStackUtils';
import { copiedArtSource, getGroupCardInfo, tokenArtKey, turnOrderLabel } from './table/types';
import type { BandChip } from './table/types';
import {
  attackersLeft,
  blockOfPart,
  blockParts,
  freeBlockers,
  removeBlock,
  toAssignments,
} from './table/blockPlan';
import type { PendingBlock } from './table/blockPlan';
import {
  attackParts,
  bandOfPart,
  joinBand,
  leaveBand,
  legalBands,
  mostToJoin,
  startBand,
  toAttackDecision,
} from './table/bandPlan';
import type { PendingBand } from './table/bandPlan';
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
  mostOfPile,
  pickReady,
  pickStatus,
} from './table/boardPick';
import type { Picked } from './table/boardPick';
import { opponentSeatsInTurnOrder } from './table/multiplayerLayout';
import { isChapterChoice } from './table/faceChoice';
import './table/table.css';
import { ignoreFailure } from '../ignoreFailure';

const BATCH_WAIT_MS = 2000;
const NO_BANDS: BandRule[] = [];
const PHASE_HOLD_MS = 220;

function sleep(ms: number): Promise<void> {
  return new Promise((resolve) => window.setTimeout(resolve, ms));
}

type FullMessage = Extract<ServerMessage, { type: 'fullView' }>;
type SeatMessage = Extract<ServerMessage, { type: 'seatView' }>;

interface Batch {
  index: number;
  full: FullMessage | null;
  seats: Map<number, SeatMessage>;
  timer: number | null;
}

interface PendingMove {
  key: HandCardKey;
  seat: number;
  cardId: string;
  afterIndex: number;
}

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
      return request.assists === null
        ? `${name} chooses X`
        : `${name} decides how much mana to pay for ${names[request.assists] ?? 'a player'}`;
    case 'chooseDivision':
      return `${name} divides the amount among the targets`;
    case 'chooseSacrifice':
      return request.materialsAtLeast === null
        ? `${name} chooses what to sacrifice`
        : `${name} chooses the materials to exile`;
    case 'chooseCrew':
      return request.keyword === 'station'
        ? `${name} chooses a creature to station with`
        : `${name} chooses creatures to tap for ${KEYWORD_NAMES[request.keyword].toLowerCase()}`;
    case 'chooseOptionalCosts':
      return `${name} chooses additional costs`;
    case 'chooseWaterbend':
      return `${name} chooses permanents to tap for waterbend`;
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
        : `${name} chooses how to cast the card`;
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
    case 'chooseBehold':
      return `${name} chooses a ${request.quality} to behold`;
    case 'chooseHandCards':
      return `${name} chooses cards in hand`;
    case 'chooseProliferate':
      return `${name} proliferates`;
    case 'choosePermanent':
      return `${name} chooses a permanent`;
    case 'chooseVote':
      return `${name} votes`;
    case 'chooseEffectOption':
      return `${name} chooses an option`;
    case 'chooseTimeTravel':
      return `${name} time travels`;
    case 'chooseExert':
      return `${name} decides which attackers to exert`;
    case 'choosePlayer':
      return request.assists ? `${name} chooses a player to assist` : `${name} chooses a player`;
    case 'chooseAttackTarget':
      return `${name} chooses what the creature attacks`;
    case 'orderLibraryCards':
      return `${name} arranges the cards put into the library`;
    case 'arrangeLibraryTop':
      switch (request.arrangeKind) {
        case 'scry':
          return `${name} scries ${request.cards.length.toString()}`;
        case 'surveil':
          return `${name} surveils ${request.cards.length.toString()}`;
        case 'fateseal':
          return `${name} fateseals ${request.cards.length.toString()}`;
        case 'explore':
          return `${name} explores`;
        case 'clash':
          return `${name} clashes`;
        default:
          return `${name} arranges the top cards of the library`;
      }
    case 'chooseLibraryCards':
      return request.purpose.kind === 'search'
        ? `${name} searches the library`
        : `${name} looks at the top cards of the library`;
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
      return request.minManaValue > 0
        ? `${name} collects evidence ${request.minManaValue.toString()}`
        : request.cost
          ? `${name} chooses cards to exile for ${request.sourceName}`
          : typeof request.purpose === 'object'
            ? `${name} may dredge a card instead of drawing`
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

function serialFrom(start: number): () => number {
  let next = start;
  return () => next++;
}

interface ActiveGameScreenProps {
  onLeaveGame?: (() => void) | undefined;
  gameId?: string | undefined;
  onError?: ((msg: string) => void) | undefined;
  onSwitchGame?: ((newGameId: string, pov: PointOfView) => void) | undefined;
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
  const [controlledPov, setControlledPov] = useState<number | null>(null);
  const pov = readOnly && readOnlyPov !== undefined ? readOnlyPov : internalPov;

  const [fullView, setFullView] = useState<FullView | null>(null);
  const [fullRequest, setFullRequest] = useState<DecisionRequest | null>(null);
  const [seatViews, setSeatViews] = useState<Record<number, SeatView>>({});
  const [seatRequests, setSeatRequests] = useState<Record<number, DecisionRequest | null>>({});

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

  const [alwaysCommandZone, setAlwaysCommandZone] = useState<Record<number, boolean>>({});
  const alwaysCommandZoneRef = useRef(alwaysCommandZone);
  useEffect(() => {
    alwaysCommandZoneRef.current = alwaysCommandZone;
  }, [alwaysCommandZone]);
  const toggleAlwaysCommandZone = (seat: number) => {
    setAlwaysCommandZone((current) => ({ ...current, [seat]: current[seat] !== true }));
  };
  const [concedeSeat, setConcedeSeat] = useState<number | null>(null);

  const [handOrders, setHandOrders] = useState<ReadonlyMap<number, HandCardKey[]>>(new Map());
  const handOrdersRef = useRef<ReadonlyMap<number, HandCardKey[]>>(new Map());
  const leavingKeysRef = useRef<Record<number, Set<HandCardKey>>>({});
  const nextCardSerialRef = useRef(0);

  const syncHandOrders = useCallback((view: FullView | SeatView) => {
    let changed = false;
    const orders = new Map(handOrdersRef.current);
    for (const player of view.players) {
      if (!('hand' in player) || !Array.isArray(player.hand)) {
        continue;
      }
      const groups = player.hand.map((g) => ({ id: g.id, qty: g.qty }));
      const previous = orders.get(player.seat) ?? [];
      if (orderMatchesHand(previous, groups)) {
        continue;
      }
      const leaving = leavingKeysRef.current[player.seat] ?? new Set<HandCardKey>();
      const next = reconcileHandOrder(previous, groups, leaving, () => nextCardSerialRef.current++);
      if (next) {
        orders.set(player.seat, next);
        leavingKeysRef.current[player.seat] = new Set([...leaving].filter((k) => next.includes(k)));
      } else {
        orders.delete(player.seat);
      }
      changed = true;
    }
    if (changed) {
      handOrdersRef.current = orders;
      setHandOrders(orders);
    }
  }, []);

  const reorderHand = (seat: number, order: HandCardKey[]) => {
    handOrdersRef.current = new Map(handOrdersRef.current).set(seat, order);
    setHandOrders(handOrdersRef.current);
  };

  const markCardsLeaving = (seat: number, keys: HandCardKey[]) => {
    leavingKeysRef.current[seat] = new Set([...(leavingKeysRef.current[seat] ?? []), ...keys]);
  };

  const [cardCache, setCardCache] = useState<Record<string, CardDetail>>({});
  const fetchedCardsRef = useRef<Set<string>>(new Set());
  const [tokenArt, setTokenArt] = useState<Record<string, string | null>>({});
  const fetchedTokensRef = useRef<Set<string>>(new Set());

  const [zoomState, setZoomState] = useState<ZoomState | null>(null);
  const closeZoom = useCallback(() => {
    setZoomState(null);
  }, []);
  const [movePopover, setMovePopover] = useState<MovePopoverState | null>(null);
  const fieldRef = useRef<HTMLDivElement | null>(null);

  const [abilityMenuId, setAbilityMenuId] = useState<GroupId | null>(null);
  const [whyInspectorPermanent, setWhyInspectorPermanent] = useState<GroupView | Group | null>(
    null,
  );

  const [hoveredStackGroup, setHoveredStackGroup] = useState<GroupView | Group | null>(null);

  const [chosenTargets, setChosenTargets] = useState<TargetChoice[]>([]);
  const [closedTargetSlots, setClosedTargetSlots] = useState(0);
  const [pickedFor, setPickedFor] = useState<{ index: number; picked: Map<GroupId, Qty> }>({
    index: -1,
    picked: new Map(),
  });
  const [pickedPlayersFor, setPickedPlayersFor] = useState<{ index: number; players: number[] }>({
    index: -1,
    players: [],
  });
  const [divisionFor, setDivisionFor] = useState<{ index: number; parts: number[] }>({
    index: -1,
    parts: [],
  });
  const [pickPile, setPickPile] = useState<{
    groupId: GroupId;
    name: string;
    max: Qty;
    initial: Qty;
  } | null>(null);

  const [pendingAttacks, setPendingAttacks] = useState<
    Map<GroupId, { qty: Qty; defender: AttackTarget }>
  >(new Map());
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
        joins: number | null;
      }
    | { kind: 'band'; band: number; groupId: GroupId; groupName: string; maxQty: Qty }
    | null
  >(null);
  const [selectedBlockerId, setSelectedBlockerId] = useState<GroupId | null>(null);
  const [aimingAttackerId, setAimingAttackerId] = useState<GroupId | null>(null);
  const [pendingBands, setPendingBands] = useState<PendingBand[]>([]);
  const [openBand, setOpenBand] = useState<number | null>(null);
  const [heldStatus, setHeldStatus] = useState<{
    priority: string | null;
    waiting: number | null;
  }>({ priority: null, waiting: null });
  const [handPick, setHandPick] = useState<HandPick | null>(null);
  const [pendingBlocks, setPendingBlocks] = useState<PendingBlock[]>([]);
  const [damageSentAt, setDamageSentAt] = useState<number | null>(null);
  const [inFlightDecisionIndex, setInFlightDecisionIndex] = useState<number | null>(null);
  const nextBlockId = useRef(0);

  const [isRecording, setIsRecording] = useState(false);
  const [namedChoiceError, setNamedChoiceError] = useState<string | null>(null);
  const pendingNamedChoiceRef = useRef(false);
  const { notice, notify, clear: clearNotice } = useTableNotice();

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

  const [colorChoiceModal, setColorChoiceModal] = useState<{
    options: ManaColor[];
    amount: Qty;
    mode: ChoiceMode;
  } | null>(null);

  const socketsRef = useRef<{
    full: WebSocket | null;
    seats: Map<number, WebSocket>;
  }>({
    full: null,
    seats: new Map(),
  });

  const ensureCard = useCallback((oracleId: string) => {
    if (fetchedCardsRef.current.has(oracleId)) {
      return;
    }
    fetchedCardsRef.current.add(oracleId);
    fetchCardDetail(oracleId)
      .then((detail) => {
        setCardCache((prev) => ({ ...prev, [oracleId]: detail }));
      })
      .catch(ignoreFailure);
  }, []);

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
      .catch(ignoreFailure);
  }, []);

  const extractOracleId = useCallback(
    (g: GroupView | Group) => {
      const kind = g.state.kind;
      if (kind?.kind === 'card') {
        ensureCard(kind.value);
      } else if (kind?.kind === 'token') {
        ensureToken(kind.value);
        if (kind.value.name === 'Emblem' && kind.value.source) ensureCard(kind.value.source);
      } else if (kind?.kind === 'ability' && kind.value.sourceCardId) {
        ensureCard(kind.value.sourceCardId);
      }
      const copied = kind ? copiedArtSource(g) : null;
      if (copied?.kind === 'card') {
        ensureCard(copied.value.oracleId);
      } else if (copied?.kind === 'token') {
        ensureToken(copied.value);
      }
    },
    [ensureCard, ensureToken],
  );

  const inspectCardIds = useCallback(
    (view: FullView | SeatView) => {
      view.battlefield.forEach(extractOracleId);
      view.phasedOut.forEach(extractOracleId);
      view.stack.forEach(extractOracleId);
      view.exile.forEach(extractOracleId);
      view.command.forEach(extractOracleId);
      view.outsideGame.forEach(extractOracleId);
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

  const povRef = useRef<PointOfView>(pov);
  useEffect(() => {
    povRef.current = pov;
  }, [pov]);

  const chainRef = useRef<Promise<void>>(Promise.resolve());
  const enqueueStep = useCallback((step: () => void | Promise<void>) => {
    chainRef.current = chainRef.current.then(step).catch(ignoreFailure);
  }, []);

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
        setControlledPov(null);
        if (readOnly && onPovChangeRef.current) {
          onPovChangeRef.current(next);
        } else {
          setInternalPov(next);
        }
      });
    },
    [readOnly],
  );

  const requestPov = useCallback(
    (next: PointOfView) => {
      enqueueStep(() => switchPov(next));
    },
    [enqueueStep, switchPov],
  );

  const requestControlledPov = useCallback(
    (next: number | null) => {
      enqueueStep(() =>
        runTableTransition('pov', () => {
          setControlledPov(next);
        }),
      );
    },
    [enqueueStep],
  );

  useEffect(() => {
    if (readOnly && readOnlyFrame) {
      const v = readOnlyFrame.view;
      syncHandOrders(v);
      inspectCardIds(v);
    }
  }, [readOnly, readOnlyFrame, syncHandOrders, inspectCardIds]);

  const shownFrameAt = useRef<number | null>(null);
  useEffect(() => {
    if (!readOnly || !readOnlyFrame) return;
    const previous = shownFrameAt.current;
    shownFrameAt.current = readOnlyFrame.at;
    if (previous !== null && readOnlyFrame.at === previous + 1) {
      playLifeFloats(readOnlyFrame.view.lifeChanges);
    }
  }, [readOnly, readOnlyFrame]);

  useEffect(() => {
    if (readOnly || !gameId) {
      return;
    }
    const sockets = socketsRef.current;
    let disposed = false;
    const batches = new Map<number, Batch>();
    let appliedIndex = -1;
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

    const followDecision = async (full: FullMessage) => {
      const request = full.decisionRequest;
      if (
        request &&
        'seat' in request &&
        povRef.current !== 'sandbox' &&
        !shouldAutoPass(request, fullControlRef.current, full.view) &&
        !(request.kind === 'chooseCommandZone' && alwaysCommandZoneRef.current[request.seat])
      ) {
        const decider = full.view.players[request.seat]?.controlledBy ?? request.seat;
        await switchPov(decider);
      }
    };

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
      const move = pendingMoveRef.current;
      const playing = move !== null && batch.index > move.afterIndex;
      if (playing) {
        pendingMoveRef.current = null;
      }
      const origin = playing ? capturePlayOrigin(move.key, move.seat, move.cardId) : null;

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

      const redeals = before && batch.full ? findRedeals(before, batch.full.view) : [];
      const redealtSeats = new Set(redeals.map((r) => r.seat));
      await flyHandsOut(redeals);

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
                  ) &&
                  ![m.from, m.to].some(
                    (ref) =>
                      ref !== null &&
                      (ref.zone === 'hand' || ref.zone === 'library') &&
                      redealtSeats.has(ref.seat),
                  ),
              ),
              batch.full.view,
            )
          : null;

      const regroupPlan =
        before && batch.full
          ? planRegroups(findRegroups(before, batch.full.view), batch.full.view)
          : null;

      const handBefore = measureHand();
      const tilesBefore = measureTiles();
      const tapsBefore = measureShownTaps();
      flushSync(apply);
      slideHand(handBefore);
      if (before && batch.full) {
        playLifeFloats(batch.full.view.lifeChanges);
        playTapChanges(findTapChanges(before, batch.full.view, tapsBefore), tilesBefore);
      }
      const zoneFlights = zonePlan ? playZoneFlights(zonePlan) : Promise.resolve();
      const regroupFlights = regroupPlan ? playRegroups(regroupPlan) : Promise.resolve();
      const after = batch.full?.view ?? null;
      let drawFlights = Promise.resolve();
      if (before && after) {
        const draws = [...findDraws(before, after), ...redeals];
        if (draws.length > 0) {
          const newKeys: Record<number, HandCardKey[]> = {};
          for (const draw of draws) {
            const old = new Set(
              redealtSeats.has(draw.seat) ? [] : (ordersBefore.get(draw.seat) ?? []),
            );
            newKeys[draw.seat] = (handOrdersRef.current.get(draw.seat) ?? []).filter(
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

    const receive = (seat: number | 'full', msg: FullMessage | SeatMessage) => {
      const index = msg.view.decisionIndex;
      if (index < appliedIndex) {
        return;
      }
      if (index === appliedIndex) {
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

    const showRefusal = (message: string) => {
      if (pendingNamedChoiceRef.current) {
        pendingNamedChoiceRef.current = false;
        setNamedChoiceError(message);
      } else {
        notify(message);
      }
      setDamageSentAt(null);
      setInFlightDecisionIndex(null);
    };

    const fullWs = openGameSocket(gameId, 'full');
    sockets.full = fullWs;

    fullWs.onmessage = (e) => {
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

      for (let s = 0; s < msg.view.players.length; s++) {
        if (sockets.seats.has(s)) {
          continue;
        }
        const seatWs = openGameSocket(gameId, s);
        sockets.seats.set(s, seatWs);
        seatWs.onmessage = (event) => {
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
        };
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

  const activeRequest: DecisionRequest | null =
    readOnly && readOnlyFrame
      ? readOnlyFrame.decisionRequest
      : (fullRequest ?? Object.values(seatRequests).find(Boolean) ?? null);

  const [closedGameOver, setClosedGameOver] = useState<DecisionRequest | null>(null);

  useEffect(() => {
    for (const id of cardIdsOfRequest(activeRequest)) ensureCard(id);
  }, [activeRequest, ensureCard]);

  const currentView: FullView | SeatView | null =
    readOnly && readOnlyFrame
      ? readOnlyFrame.view
      : pov === 'sandbox'
        ? fullView
        : (seatViews[pov] ?? fullView);
  const shownDecisionIndex = currentView?.decisionIndex;
  useEffect(() => {
    clearNotice();
  }, [shownDecisionIndex, clearNotice]);
  const revealedCards = currentView?.revealedCards;

  useEffect(() => {
    for (const { cardId } of revealedCards ?? []) ensureCard(cardId);
  }, [revealedCards, ensureCard]);

  const activeSeat = activeRequest && 'seat' in activeRequest ? activeRequest.seat : null;
  const activeDeciderSeat =
    activeSeat !== null && currentView
      ? (currentView.players[activeSeat]?.controlledBy ?? activeSeat)
      : activeSeat;
  const controlledSeats =
    currentView && typeof pov === 'number'
      ? currentView.players
          .filter((p) => p.controlledBy === pov && p.seat !== pov)
          .map((p) => p.seat)
      : [];
  const perspectiveSeat =
    typeof pov === 'number' && controlledPov !== null && controlledSeats.includes(controlledPov)
      ? controlledPov
      : null;
  const viewerSeat = currentView
    ? pov === 'sandbox'
      ? currentView.activePlayer
      : (perspectiveSeat ?? pov)
    : 0;
  const canViewerAct =
    !readOnly &&
    currentView !== null &&
    (pov === 'sandbox' ||
      activeSeat === null ||
      (activeDeciderSeat === pov && activeSeat === viewerSeat));

  const playerCount = currentView ? currentView.players.length : 2;
  const playerNames = Array.from({ length: playerCount }, (_, i) => `Seat ${(i + 1).toString()}`);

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

      let targetSeat = currentView?.priorityPlayer ?? currentView?.activePlayer ?? 0;
      if (activeRequest && 'seat' in activeRequest) {
        targetSeat = activeRequest.seat;
      }
      const deciderSeat = currentView?.players[targetSeat]?.controlledBy ?? targetSeat;

      const index = answers ?? currentView?.decisionIndex;
      const message = encodeClientMessage({
        type: 'decision',
        decision,
        ...(index === undefined ? {} : { answers: index }),
      });
      const seatWs = socketsRef.current.seats.get(deciderSeat);
      const socket = seatWs?.readyState === WebSocket.OPEN ? seatWs : socketsRef.current.full;
      if (socket?.readyState === WebSocket.OPEN) {
        socket.send(message);
        setInFlightDecisionIndex(index ?? null);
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

  const handlePassPriority = () => {
    sendDecision({ action: 'passPriority' });
  };

  const handlePlayLand = (groupId: GroupId, cardKey: HandCardKey | null) => {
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
      setClosedTargetSlots(0);
    } else if (
      prevRequest?.kind !== 'chooseTargets' ||
      prevRequest.spellGroupId !== activeRequest.spellGroupId
    ) {
      setClosedTargetSlots(0);
      setChosenTargets(
        keepSingleChoices(
          activeRequest.targets,
          activeRequest.legalChoices,
          activeRequest.current,
          [],
        ),
      );
    }
    if (activeRequest !== null && activeRequest.kind !== 'declareAttackers') {
      setPendingAttacks(new Map());
      setPendingBands([]);
      setOpenBand(null);
      setAimingAttackerId(null);
    }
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

  const openTargetSlots =
    canViewerAct && activeRequest?.kind === 'chooseTargets'
      ? openSlots(activeRequest, chosenTargets, closedTargetSlots, pileSize)
      : [];
  const choicesOfSlot = (slot: number): TargetChoice[] =>
    activeRequest?.kind === 'chooseTargets'
      ? slotChoices(
          activeRequest.targets,
          activeRequest.legalChoices,
          chosenTargets,
          slot,
          pileSize,
        )
      : [];
  const currentTargetChoices = openTargetSlots.flatMap(choicesOfSlot);
  const legalTargetGroupIds = currentTargetChoices
    .filter((c) => c.kind === 'object')
    .map((c) => c.value);
  const legalTargetSeats = currentTargetChoices
    .filter((c) => c.kind === 'player')
    .map((c) => c.value);

  const battlefieldNow = currentView?.battlefield;
  const bandRules =
    canViewerAct && activeRequest?.kind === 'declareAttackers' ? activeRequest.bandRules : NO_BANDS;
  const legalAttackers =
    canViewerAct && activeRequest?.kind === 'declareAttackers'
      ? activeRequest.legalAttackers
      : undefined;
  const joinable = (bands: readonly PendingBand[], band: number): Map<GroupId, bigint> =>
    new Map(
      (battlefieldNow ?? [])
        .filter((g) => legalAttackers?.includes(g.id))
        .map((g): [GroupId, bigint] => [
          g.id,
          mostToJoin(bandRules, bands, band, pendingAttacks, g),
        ])
        .filter(([, most]) => most > 0n),
    );
  const bandCandidates =
    openBand === null ? new Map<GroupId, bigint>() : joinable(pendingBands, openBand);
  const closeBand = (bands: readonly PendingBand[] = pendingBands) => {
    setPendingBands(legalBands(bandRules, bands));
    setOpenBand(null);
  };
  const changeBand = (id: GroupId, band: number | null) => {
    setAimingAttackerId(null);
    if (band !== null) {
      setOpenBand(legalBands(bandRules, pendingBands.slice(0, band)).length);
      setPendingBands(legalBands(bandRules, pendingBands));
      return;
    }
    const next = startBand(bandRules, legalBands(bandRules, pendingBands), pendingAttacks, id);
    const started = next.length - 1;
    setPendingBands(next);
    setOpenBand(joinable(next, started).size > 0 ? started : null);
  };
  const bandChipOf = (id: GroupId, part: PendingPart): BandChip | undefined => {
    const band = bandOfPart(part);
    if (band !== null) {
      const text = `Band ${(band + 1).toString()}`;
      if (openBand !== null) return { text, title: text, isOpen: band === openBand };
      return {
        text,
        title: 'Change this band',
        isOpen: false,
        onPress: () => {
          changeBand(id, band);
        },
      };
    }
    if (openBand !== null) return undefined;
    const next = startBand(bandRules, legalBands(bandRules, pendingBands), pendingAttacks, id);
    const started = next.length - 1;
    const isWhole = legalBands(bandRules, next.slice(started)).length > 0;
    if (!isWhole && joinable(next, started).size === 0) return undefined;
    return {
      text: 'Band',
      title: 'Attack in a band with other creatures',
      isOpen: false,
      onPress: () => {
        changeBand(id, null);
      },
    };
  };
  const closeOrKeepBand = (bands: PendingBand[]) => {
    const kept = openBand === null ? undefined : bands[openBand];
    if (!kept || kept.size === 0) closeBand(bands);
    else setPendingBands(bands);
  };
  const joinOpenBand = (band: number, id: GroupId, count: bigint) => {
    const joined = joinBand(pendingBands, band, pendingAttacks, id, count);
    setPendingBands(joined.bands);
    setPendingAttacks(new Map(joined.attacks));
  };

  const partsOfAttacks = useMemo(
    () => attackParts(pendingAttacks, pendingBands),
    [pendingAttacks, pendingBands],
  );
  const pendingParts = blockParts(pendingBlocks, battlefieldNow ?? []);
  for (const [id, parts] of partsOfAttacks) {
    pendingParts.set(
      id,
      parts.map((part) => ({ ...part, bandChip: bandChipOf(id, part) })),
    );
  }

  const combatArrowLinks = useMemo(
    () =>
      combatLinks(
        battlefieldNow ?? [],
        pendingAttacks,
        pendingBlocks,
        partsOfAttacks,
        currentView?.blockedAttackers,
      ),
    [battlefieldNow, pendingAttacks, pendingBlocks, partsOfAttacks, currentView?.blockedAttackers],
  );

  const viewerDecides =
    canViewerAct &&
    activeRequest !== null &&
    'seat' in activeRequest &&
    !shouldAutoPass(activeRequest, fullControl, currentView);
  const manaActions = viewerDecides ? manaAbilityActions(activeRequest) : [];
  const clickableManaSourceIds = manaActions.map((a) => a.groupId);
  const activatableIds = viewerDecides ? activatableAbilityIds(activeRequest) : [];

  const sendTargets = (targets: TargetChoice[]) => {
    sendDecision({ action: 'chooseTargets', targets });
    setChosenTargets([]);
    setClosedTargetSlots(0);
  };

  const handleSelectTargetChoice = (choice: TargetChoice) => {
    if (activeRequest?.kind !== 'chooseTargets') {
      return;
    }
    const slot = openTargetSlots.find((open) =>
      choicesOfSlot(open).some((c) => sameChoice(c, choice)),
    );
    if (slot === undefined) return;
    const nextTargets = keepSingleChoices(
      activeRequest.targets,
      activeRequest.legalChoices,
      activeRequest.current,
      chooseForSlot(chosenTargets, slot, choice),
      pileSize,
    );
    if (openSlots(activeRequest, nextTargets, closedTargetSlots, pileSize).length === 0) {
      sendTargets(nextTargets);
    } else {
      setChosenTargets(nextTargets);
    }
  };

  const firstOpenSlot = openTargetSlots[0];
  const targetsComplete =
    activeRequest?.kind === 'chooseTargets' &&
    activeRequest.current.length === 0 &&
    allMandatoryChosen(activeRequest.targets, chosenTargets);
  const canEndTargets =
    activeRequest?.kind === 'chooseTargets' &&
    activeRequest.current.length === 0 &&
    firstOpenSlot !== undefined &&
    (targetsComplete || activeRequest.targets[firstOpenSlot]?.upTo === true);
  const handleDoneTargets = () => {
    if (activeRequest?.kind !== 'chooseTargets' || firstOpenSlot === undefined) return;
    if (targetsComplete) {
      sendTargets(chosenTargets);
    } else {
      setClosedTargetSlots(endOfGroup(activeRequest.targets, firstOpenSlot));
    }
  };

  const handleTargetPlayer = (seat: number) => {
    if (activeRequest?.kind === 'chooseProliferate') {
      if (!currentView || !activeRequest.playerOptions.includes(seat)) return;
      const cur =
        pickedPlayersFor.index === currentView.decisionIndex ? pickedPlayersFor.players : [];
      const next = cur.includes(seat) ? cur.filter((s) => s !== seat) : [...cur, seat];
      setPickedPlayersFor({ index: currentView.decisionIndex, players: next });
      return;
    }
    if (activeRequest?.kind === 'choosePlayer') {
      if (activeRequest.options.includes(seat)) {
        sendDecision({ action: 'choosePlayer', choice: seat });
      }
      return;
    }
    if (activeRequest?.kind === 'chooseAttackTarget') {
      const option = activeRequest.options.find((o) => o.kind === 'player' && o.value === seat);
      if (option) sendDecision({ action: 'chooseAttackTarget', target: option });
      return;
    }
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

  const actionsOfPermanent = (group: GroupView | Group): CardAction[] => {
    if (!currentView) return [];
    const request = canViewerAct ? activeRequest : null;
    const isPaying = request?.kind === 'payMana' || request?.kind === 'modifyDieRoll';
    const actions = permanentActions(group, {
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
    return request?.kind === 'payMana' && request.convoke.includes(group.id)
      ? [...actions, CONVOKE_ACTION]
      : actions;
  };

  const runPermanentAction = (groupId: GroupId, { run }: CardAction, qty: Qty) => {
    if (run.kind === 'special') {
      handleSpecialAction(groupId, run.action);
    } else if (run.kind === 'convoke') {
      sendDecision({ action: 'convokeWith', groupId });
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
    if (canViewerAct && activeRequest?.kind === 'chooseTargets') {
      if (legalTargetGroupIds.includes(group.id)) {
        handleSelectTargetChoice({ kind: 'object', value: group.id });
      }
      return;
    }

    if (canViewerAct && activeRequest?.kind === 'declareAttackers') {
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
      if (openBand !== null) {
        if (bandOfPart(part) === openBand) {
          closeOrKeepBand(leaveBand(pendingBands, openBand, group.id));
          return;
        }
        const most = bandCandidates.get(group.id) ?? 0n;
        if (most === 1n) {
          joinOpenBand(openBand, group.id, 1n);
        } else if (most > 1n) {
          setPileDialog({
            kind: 'band',
            band: openBand,
            groupId: group.id,
            groupName: getGroupCardInfo(group, cardCache).name,
            maxQty: most.toString(),
          });
        }
        return;
      }
      if (activeRequest.legalAttackers.includes(group.id)) {
        if (pendingAttacks.has(group.id)) {
          const next = new Map(pendingAttacks);
          next.delete(group.id);
          setPendingAttacks(next);
          setPendingBands(legalBands(bandRules, pendingBands, group.id));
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

    if (canViewerAct && activeRequest?.kind === 'declareBlockers') {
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
      const joined =
        part?.role === 'blocked' && partBlock !== null
          ? pendingBlocks.find((b) => b.id === partBlock)
          : undefined;
      const attackers = joined
        ? BigInt(joined.attackers)
        : attackersLeft(pendingBlocks, attackerPile);
      if (free <= 0n || attackers <= 0n) return;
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

    const actions = actionsOfPermanent(group);
    const direct = directAction(group, actions, activeRequest?.kind !== 'priority');
    if (direct) {
      runPermanentAction(group.id, direct, '1');
    } else if (actions.length > 0) {
      setAbilityMenuId(group.id);
    }
  };

  const aimingBlock = selectedBlockerId !== null && pileDialog === null;
  const aimingAttack = aimingAttackerId !== null && pileDialog === null;
  const isBanding = openBand !== null && pileDialog === null;
  const closeBandRef = useRef(closeBand);
  useEffect(() => {
    closeBandRef.current = closeBand;
  });
  useEffect(() => {
    if (!aimingBlock && !aimingAttack && !isBanding) return undefined;
    const drop = () => {
      if (isBanding) closeBandRef.current();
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
  }, [aimingBlock, aimingAttack, isBanding]);

  const handleCancelCast = () => {
    setChosenTargets([]);
    setClosedTargetSlots(0);
    sendDecision({ action: 'cancelCast' });
  };

  const handleAutoPay = () => {
    sendDecision({ action: 'payMana', auto: true });
  };

  const handleConfirmAttackers = () => {
    const bands = legalBands(bandRules, pendingBands);
    sendDecision({ action: 'declareAttackers', ...toAttackDecision(pendingAttacks, bands) });
  };

  const handleConfirmBlockers = () => {
    sendDecision({ action: 'declareBlockers', blocks: toAssignments(pendingBlocks) });
    setSelectedBlockerId(null);
  };

  const handleConfirmColorChoice = (choices: [ManaColor, Qty][]) => {
    sendDecision({ action: 'chooseColorChoice', choices });
    setColorChoiceModal(null);
  };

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
      const newGameId = await startReplayGame(replay, upto);
      onSwitchGame?.(newGameId, povRef.current);
    } catch (err: unknown) {
      notify(err instanceof Error ? err.message : 'Rewind failed');
    }
  };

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

  const timeTravel = useTimeTravelPick(
    activeRequest,
    currentView?.decisionIndex ?? -1,
    (choices) => {
      sendDecision({ action: 'chooseTimeTravel', choices });
    },
  );

  if (!currentView) {
    return (
      <div className="table-placeholder" role="region" aria-label="Connecting to game">
        Connecting to game...
      </div>
    );
  }

  const choiceNeedsHand =
    activeRequest?.kind === 'mulligan' ||
    activeRequest?.kind === 'londonMulliganBottom' ||
    activeRequest?.kind === 'openingHandActions' ||
    activeRequest?.kind === 'chooseHandCards' ||
    activeRequest?.kind === 'discardToHandSize';
  const handSeat = pov === 'sandbox' && choiceNeedsHand ? activeRequest.seat : viewerSeat;
  const handPlayer = currentView.players[handSeat];
  const viewerHand: (GroupView | Group)[] | null =
    handPlayer && 'hand' in handPlayer && Array.isArray(handPlayer.hand) ? handPlayer.hand : null;
  const handGroups = (viewerHand ?? []).map((g) => ({ id: g.id, qty: g.qty }));
  const outsideCards = handPlayer
    ? outsideHandCards(
        handPlayer.castableOutsideHand,
        handPlayer.graveyard,
        currentView.exile,
        currentView.command,
        currentView.outsideGame,
        handPlayer.suspended,
        'libraryTop' in handPlayer ? handPlayer.libraryTop : (handPlayer.library[0] ?? null),
      )
    : [];
  const storedOrder = handOrders.get(handSeat);
  const viewerHandOrder =
    storedOrder && orderMatchesHand(storedOrder, handGroups)
      ? storedOrder
      : canShowEachCard(handGroups)
        ? reconcileHandOrder([], handGroups, new Set(), serialFrom(0))
        : null;

  const otherSeats = opponentSeatsInTurnOrder(viewerSeat, playerCount);

  const priorityPlayerIndex = currentView.priorityPlayer;
  const priorityPlayerName =
    priorityPlayerIndex !== null &&
    activeRequest?.kind !== 'orderLibraryCards' &&
    activeRequest?.kind !== 'arrangeLibraryTop' &&
    activeRequest?.kind !== 'chooseLibraryCards'
      ? (playerNames[priorityPlayerIndex] ?? null)
      : null;

  const menuPermanent = abilityMenuId === null ? undefined : findBattlefieldGroup(abilityMenuId);

  const asker = askerText(activeRequest);
  const targetAbility = activeRequest?.kind === 'chooseTargets' ? asker : undefined;

  const boardPick =
    canViewerAct && (activeRequest?.kind !== 'chooseTimeTravel' || timeTravel.pickingOnBoard)
      ? boardPickOf(activeRequest, currentView.battlefield)
      : null;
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
    boardPick?.kind === 'timeTravel'
      ? changedCopies(timeTravel.changes)
      : pickedFor.index === currentView.decisionIndex
        ? pickedFor.picked
        : new Map<GroupId, Qty>();
  const pickedPlayers =
    pickedPlayersFor.index === currentView.decisionIndex ? pickedPlayersFor.players : [];
  const chosenTargetPicks = new Map<GroupId, Qty>();
  for (const target of chosenTargets) {
    if (target.kind !== 'object') continue;
    const count = Number(chosenTargetPicks.get(target.value) ?? '0') + 1;
    chosenTargetPicks.set(target.value, count.toString());
  }
  const setPicked = (next: Map<GroupId, Qty>) => {
    setPickedFor({ index: currentView.decisionIndex, picked: next });
  };
  const handleBoardPick = (group: GroupView | Group) => {
    if (!boardPick) return;
    if (boardPick.kind === 'copy') {
      sendDecision({ action: 'chooseCopy', choice: group.id });
      return;
    }
    if (boardPick.kind === 'behold') {
      sendDecision({ action: 'chooseBehold', choice: group.id });
      return;
    }
    if (boardPick.kind === 'permanent') {
      sendDecision({ action: 'choosePermanent', choice: group.id });
      return;
    }
    if (boardPick.kind === 'timeTravel') {
      timeTravel.click(group);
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
    if (boardPick.kind === 'room' || boardPick.kind === 'door' || boardPick.kind === 'player') {
      return;
    }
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
    if (boardPick.kind === 'crew' && boardPick.keyword === 'station') {
      setPicked(new Map(picked.has(group.id) ? [] : [[group.id, '1']]));
      return;
    }
    const next = new Map(picked);
    if (next.has(group.id)) {
      next.delete(group.id);
      setPicked(next);
      return;
    }
    if (boardPick.kind === 'sacrifice' && boardPick.count === '1') {
      setPicked(new Map([[group.id, '1']]));
      return;
    }
    const max = mostOfPile(boardPick, picked, group.id).toString();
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
    if (boardPick.kind === 'timeTravel') {
      timeTravel.confirmBoard();
      return;
    }
    if (boardPick.kind === 'proliferate') {
      sendDecision({
        action: 'chooseProliferate',
        permanents: [...picked],
        players: pickedPlayers,
      });
      return;
    }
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
    if (boardPick.kind === 'exert') {
      sendDecision({ action: 'chooseExert', chosen: choices });
      return;
    }
    sendDecision(
      boardPick.kind === 'crew'
        ? { action: 'chooseCrew', choices }
        : boardPick.kind === 'waterbend'
          ? { action: 'chooseWaterbend', choices }
          : { action: 'chooseSacrifice', choices },
    );
  };
  const boardPickConfirmLabel =
    boardPick?.kind === 'crew'
      ? KEYWORD_NAMES[boardPick.keyword]
      : boardPick?.kind === 'waterbend'
        ? 'Waterbend'
        : boardPick?.kind === 'party'
          ? 'Confirm party'
          : boardPick?.kind === 'proliferate'
            ? 'Proliferate'
            : boardPick?.kind === 'sector'
              ? 'Confirm sectors'
              : boardPick?.kind === 'exert'
                ? 'Exert'
                : boardPick?.kind === 'materials'
                  ? 'Exile'
                  : boardPick?.kind === 'devour'
                    ? 'Devour'
                    : boardPick?.kind === 'timeTravel'
                      ? 'Confirm'
                      : 'Sacrifice';
  const declineChoice = declineLabel(activeRequest);
  const boardPickPanel = boardPick
    ? {
        status: pickStatus(
          boardPick,
          picked,
          boardPick.kind === 'player' && activeRequest?.kind === 'choosePlayer'
            ? activeRequest.sourceName
            : (asker?.name ?? ''),
          pickedPlayers.length,
        ),
        ability: asker,
        ...(boardPick.kind === 'sacrifice' ||
        boardPick.kind === 'devour' ||
        boardPick.kind === 'materials' ||
        boardPick.kind === 'crew' ||
        boardPick.kind === 'waterbend' ||
        boardPick.kind === 'party' ||
        boardPick.kind === 'proliferate' ||
        boardPick.kind === 'sector' ||
        boardPick.kind === 'timeTravel' ||
        boardPick.kind === 'exert'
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
        ...(declineChoice !== null
          ? { decline: { label: declineChoice, onDecline: handleCancelCast } }
          : {}),
        ...(boardPick.kind === 'materials' && boardPick.atLeast === 0
          ? {
              decline: {
                label: 'Use the graveyard',
                onDecline: () => {
                  sendDecision({ action: 'chooseSacrifice', choices: [] });
                },
              },
            }
          : {}),
        ...(boardPick.kind === 'devour'
          ? {
              decline: {
                label: 'Devour nothing',
                onDecline: () => {
                  sendDecision({ action: 'chooseSacrifice', choices: [] });
                },
              },
            }
          : {}),
        ...(boardPick.kind === 'exert'
          ? {
              decline: {
                label: "Don't exert",
                onDecline: () => {
                  sendDecision({ action: 'chooseExert', chosen: [] });
                },
              },
            }
          : {}),
        ...(boardPick.kind === 'behold'
          ? {
              decline: {
                label: boardPick.orPay ? `Pay ${boardPick.orPay} instead` : "Don't behold",
                onDecline: () => {
                  sendDecision({ action: 'chooseBehold', choice: null });
                },
              },
            }
          : {}),
        ...(boardPick.kind === 'player' && boardPick.alone !== null
          ? {
              decline: {
                label: 'Cast without help',
                onDecline: () => {
                  sendDecision({ action: 'choosePlayer', choice: boardPick.alone ?? viewerSeat });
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
  const autoPassing =
    activeRequest !== null && shouldAutoPass(activeRequest, fullControl, currentView);
  const decidingSeat =
    activeDeciderSeat !== null && !canViewerAct && activeDeciderSeat !== pov
      ? activeDeciderSeat
      : null;
  if (
    !autoPassing &&
    (heldStatus.priority !== priorityPlayerName || heldStatus.waiting !== decidingSeat)
  ) {
    setHeldStatus({ priority: priorityPlayerName, waiting: decidingSeat });
  }
  const shownPriorityName = autoPassing ? heldStatus.priority : priorityPlayerName;
  const shownWaiting = autoPassing ? heldStatus.waiting : decidingSeat;
  const decisionInFlight =
    inFlightDecisionIndex !== null && inFlightDecisionIndex === currentView.decisionIndex;
  const canPassPriority =
    activeRequest?.kind === 'priority' && canViewerAct && !autoPassing && !decisionInFlight;
  const askedText = choiceText(activeRequest, playerNames, currentView.step === 'cleanup');
  const waitingForSeat =
    shownWaiting !== null ? { index: shownWaiting, name: playerNames[shownWaiting] ?? '' } : null;
  let perspectiveSwitch:
    { label: string; title: string; isControlledView: boolean; onSwitch: () => void } | undefined;
  if (!readOnly && typeof pov === 'number' && controlledSeats.length > 0) {
    const order = [pov, ...controlledSeats];
    const currentIndex = order.indexOf(viewerSeat);
    const nextSeat = order[(currentIndex + 1) % order.length] ?? pov;
    const nextName = playerNames[nextSeat] ?? `Seat ${(nextSeat + 1).toString()}`;
    const controlledNames = controlledSeats
      .map((s) => playerNames[s] ?? `Seat ${(s + 1).toString()}`)
      .join(', ');
    const nextPerspective = nextSeat === pov ? null : nextSeat;
    perspectiveSwitch = {
      label: nextSeat === pov ? `Back to ${nextName}` : `Switch to ${nextName}`,
      title: `Switch perspective between ${playerNames[pov] ?? `Seat ${(pov + 1).toString()}`} and ${controlledNames}`,
      isControlledView: viewerSeat !== pov,
      onSwitch: () => {
        requestControlledPov(nextPerspective);
      },
    };
  }

  const attackTargetIds =
    aimingAttack && activeRequest?.kind === 'declareAttackers'
      ? activeRequest.defenders.flatMap((d) => (d.kind === 'player' ? [] : [d.value]))
      : canViewerAct && activeRequest?.kind === 'chooseAttackTarget'
        ? activeRequest.options.flatMap((d) => (d.kind === 'player' ? [] : [d.value]))
        : [...bandCandidates.keys()];

  const offBoardTargetIds = legalTargetGroupIds.filter(
    (id) =>
      !currentView.battlefield.some((g) => g.id === id) &&
      !currentView.stack.some((g) => g.id === id),
  );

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
  const printedNameOfGroup = (id: GroupId): string | undefined => {
    const info = infoOfGroup(id);
    return info?.printedName ?? info?.name;
  };
  const pictureOfGroup = (id: GroupId): string | null => {
    const info = infoOfGroup(id);
    return info?.printingId ? cardImageUrl(info.printingId, info.faceIndex ?? 0, 'grid') : null;
  };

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
        : 'revealedHandCards' in player
          ? (player.revealedHandCards ?? null)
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
        phasedOut={currentView.phasedOut}
        libraryCount={libraryCount}
        libraryShuffles={player.libraryShuffles}
        libraryTop={libraryTop}
        graveyard={player.graveyard}
        exile={currentView.exile.filter((g) => g.state.owner === seatIdx)}
        cardCache={cardCache}
        tokenArt={tokenArt}
        legalTargetIds={boardPick ? boardPick.candidates : legalTargetGroupIds}
        pickedQty={boardPick ? picked : chosenTargetPicks}
        timeChanges={boardPick?.kind === 'timeTravel' ? timeTravel.changes : undefined}
        divisionByGroup={division?.byGroup}
        seatDivision={division?.bySeat.get(seatIdx)}
        boardPickKind={boardPick?.kind}
        isSeatTargetCandidate={
          canViewerAct &&
          (legalTargetSeats.includes(seatIdx) ||
            (boardPick?.kind === 'proliferate' && boardPick.players.includes(seatIdx)) ||
            (boardPick?.kind === 'player' && boardPick.seats.includes(seatIdx)))
        }
        isSeatPicked={boardPick?.kind === 'proliferate' && pickedPlayers.includes(seatIdx)}
        isAttackCandidate={
          canViewerAct &&
          ((aimingAttack &&
            activeRequest?.kind === 'declareAttackers' &&
            activeRequest.defenders.some((d) => d.kind === 'player' && d.value === seatIdx)) ||
            (activeRequest?.kind === 'chooseAttackTarget' &&
              activeRequest.options.some((o) => o.kind === 'player' && o.value === seatIdx)))
        }
        isActivePlayer={currentView.activePlayer === seatIdx}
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
        seatTags={seatTagsOf(
          currentView,
          seatIdx,
          playerNames,
          currentView.battlefield
            .filter((group) => group.state.attachedToPlayer === seatIdx)
            .map((group) => getGroupCardInfo(group, cardCache, tokenArt).name),
        )}
        seatMenu={
          isViewer && !readOnly && pov !== 'sandbox' && seatIdx === pov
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
        legalAttackerIds={openBand === null ? legalAttackers : [...bandCandidates.keys()]}
        pendingParts={pendingParts}
        legalBlockerIds={
          canViewerAct && activeRequest?.kind === 'declareBlockers'
            ? activeRequest.legalBlockers
            : undefined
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
    <CloseZoomOnDialogContext value={closeZoom}>
      <div
        className="table-screen"
        role="region"
        aria-label="Table screen"
        data-seats={playerCount}
      >
        {replayControls ?? (topBarSlot ? createPortal(secondBar, topBarSlot) : secondBar)}

        <div className="table-main">
          <div className="table-body">
            <div ref={fieldRef} className="table-field field">
              <CardZoom
                zoomState={zoomState}
                fieldRef={fieldRef}
                onDismiss={closeZoom}
                onInspectWhy={setWhyInspectorPermanent}
              />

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
                    onMulliganExileAndDraw={handleMulliganExileAndDraw}
                    onOpeningHandAction={handleOpeningHandAction}
                    onConfirmBottom={handleConfirmBottom}
                    onConfirmDiscard={handleConfirmDiscard}
                    onConfirmHandCards={(choices) => {
                      sendDecision({ action: 'chooseHandCards', choices });
                    }}
                    onBehold={(groupId) => {
                      sendDecision({ action: 'chooseBehold', choice: groupId });
                    }}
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
                  onSpecialAction={handleSpecialAction}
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

            <aside className="table-side side">
              <div className="side-scroll">
                <StackPanel
                  stack={currentView.stack}
                  texts={currentView.stackTexts}
                  splitSecond={currentView.splitSecond}
                  battlefield={currentView.battlefield}
                  tokenArt={tokenArt}
                  cardCache={cardCache}
                  playerNames={playerNames}
                  onHoverEntry={setHoveredStackGroup}
                  onHoverCard={makeZoomHandlers(viewerSeat).onHoverCard}
                  onLeaveCard={makeZoomHandlers(viewerSeat).onLeaveCard}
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
                  perspectiveSwitch={perspectiveSwitch}
                  waitingFor={waitingForSeat?.name ?? null}
                  onViewWaitingSeat={
                    waitingForSeat
                      ? () => {
                          requestPov(waitingForSeat.index);
                        }
                      : undefined
                  }
                  isPayMana={canViewerAct && activeRequest?.kind === 'payMana'}
                  payCost={activeRequest?.kind === 'payMana' ? activeRequest.remaining : undefined}
                  payPool={activeRequest?.kind === 'payMana' ? activeRequest.manaPool : undefined}
                  canConvoke={activeRequest?.kind === 'payMana' && activeRequest.convoke.length > 0}
                  canAutoPay={activeRequest?.kind === 'payMana' ? activeRequest.canAutoPay : false}
                  onAutoPay={handleAutoPay}
                  payableWithLife={
                    activeRequest?.kind === 'payMana' ? activeRequest.payableWithLife : undefined
                  }
                  onPayWithLife={(color) => {
                    sendDecision({ action: 'paySymbolWithLife', color });
                  }}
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
                  isDeclareAttackers={canViewerAct && activeRequest?.kind === 'declareAttackers'}
                  attackCost={attackCostOf(
                    activeRequest?.kind === 'declareAttackers' ? activeRequest.attackCosts : [],
                    pendingAttacks,
                  )}
                  attackCount={Array.from(pendingAttacks.values())
                    .reduce((sum, a) => sum + BigInt(a.qty), 0n)
                    .toString()}
                  onConfirmAttackers={handleConfirmAttackers}
                  onDoneBanding={
                    openBand === null
                      ? undefined
                      : () => {
                          closeBand();
                        }
                  }
                  isDeclareBlockers={canViewerAct && activeRequest?.kind === 'declareBlockers'}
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
                  isTargeting={canViewerAct && activeRequest?.kind === 'chooseTargets'}
                  onDoneTargets={canEndTargets ? handleDoneTargets : undefined}
                  targetCount={targetsComplete ? chosenCount(chosenTargets) : 0}
                  totalTargets={
                    activeRequest?.kind === 'chooseTargets' ? activeRequest.targets.length : 1
                  }
                  targetText={
                    activeRequest?.kind === 'chooseTargets'
                      ? targetRequestText(
                          activeRequest,
                          openTargetSlots,
                          chosenTargets,
                          playerNames,
                        )
                      : undefined
                  }
                  targetAbility={targetAbility}
                  boardPick={activeBoardPick}
                />
              )}
            </aside>
          </div>

          <ArrowsOverlay hoveredGroupId={hoveredStackGroup?.id ?? null} stack={currentView.stack} />
          <CombatArrows
            links={activeRequest?.kind === 'gameOver' ? [] : combatArrowLinks}
            aimFrom={aimingBlock ? selectedBlockerId : aimingAttack ? aimingAttackerId : null}
            aimRole={aimingAttack ? 'attack' : 'block'}
          />
        </div>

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
            verb={boardPickConfirmLabel}
            groupName={pickPile.name}
            {...(boardPick.kind === 'crew' || boardPick.kind === 'waterbend'
              ? {}
              : {
                  objectName: pickPile.name,
                  confirmLabel: (n: string) => `${boardPickConfirmLabel} ${n}`,
                })}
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

        {pileDialog?.kind === 'band' && (
          <PileQuantityDialog
            verb="Band"
            groupName={pileDialog.groupName}
            maxQty={pileDialog.maxQty}
            onConfirm={(qty) => {
              joinOpenBand(pileDialog.band, pileDialog.groupId, BigInt(qty));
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

        {colorChoiceModal && canViewerAct && (
          <ColorChoiceDialog
            options={colorChoiceModal.options}
            amount={colorChoiceModal.amount}
            mode={colorChoiceModal.mode}
            onConfirm={handleConfirmColorChoice}
          />
        )}

        {activeRequest?.kind === 'orderTriggers' && canViewerAct && (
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
            onDecline={
              activeRequest.mayDecline
                ? () => {
                    sendDecision({ action: 'chooseSticker', sticker: null });
                  }
                : undefined
            }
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
            miracle={activeRequest.miracle}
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
              key={`${currentView.decisionIndex.toString()}-${chosenCount(chosenTargets).toString()}-${closedTargetSlots.toString()}`}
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
              prompt={targetRequestText(activeRequest, openTargetSlots, chosenTargets, playerNames)}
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
            ifPaid={activeRequest.ifPaid}
            orSacrificeSource={activeRequest.orSacrificeSource}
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
            options={activeRequest.options.map((id, place) => {
              const found = currentView.players
                .reduce<(GroupView | Group)[]>((all, p) => all.concat(p.graveyard), [])
                .find((g) => g.id === id);
              return {
                id,
                name: nameOfGroup(id) ?? 'Card',
                imageUrl: pictureOfGroup(id),
                qty: found ? Number(found.qty) : 1,
                dredge:
                  typeof activeRequest.purpose === 'object'
                    ? activeRequest.purpose.dredge.mills[place]
                    : undefined,
                manaValue:
                  found && found.state.kind?.kind === 'card'
                    ? (cardCache[found.state.kind.value]?.cmc ?? 0)
                    : 0,
              };
            })}
            sourceName={
              typeof activeRequest.purpose === 'object'
                ? undefined
                : (asker?.name ?? nameOfGroup(activeRequest.object))
            }
            ability={typeof activeRequest.purpose === 'object' ? undefined : asker}
            delves={activeRequest.purpose === 'delve'}
            max={activeRequest.max ?? undefined}
            minCards={activeRequest.minCards}
            minManaValue={activeRequest.minManaValue}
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
                escalate={activeRequest.escalate}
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
        <RevealedCardsOverlay
          cards={currentView.revealedCards}
          playerNames={playerNames}
          pictureOf={(cardId) => cardPicture(cardId, cardCache)}
        />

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

        {activeRequest?.kind === 'chooseOptionalCosts' && canViewerAct && (
          <OptionalCostsDialog
            key={currentView.decisionIndex}
            mana={activeRequest.mana}
            options={activeRequest.options}
            mayDecline={activeRequest.mayDecline}
            oneOnly={activeRequest.oneOnly}
            sourceName={asker?.name ?? printedNameOfGroup(activeRequest.spellGroupId)}
            ability={asker}
            onConfirm={(times) => {
              sendDecision({ action: 'chooseOptionalCosts', times });
            }}
            onCancel={canCancel(activeRequest) ? handleCancelCast : undefined}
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
            assists={
              activeRequest.assists === null ? undefined : playerNames[activeRequest.assists]
            }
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
          <LibraryArrangeDialog
            key={currentView.decisionIndex}
            kind="place"
            cards={activeRequest.cards.map((id, index) => ({
              groupId: id,
              cardId: activeRequest.cardIds[index] ?? '',
              name: cardCache[activeRequest.cardIds[index] ?? '']?.name ?? 'Card',
              imageUrl: cardPicture(activeRequest.cardIds[index], cardCache),
            }))}
            onAnswer={(order) => {
              sendDecision({ action: 'orderLibraryCards', order });
            }}
          />
        )}

        {activeRequest?.kind === 'arrangeLibraryTop' && canViewerAct && (
          <LibraryArrangeDialog
            key={currentView.decisionIndex}
            kind={activeRequest.arrangeKind}
            ownerName={
              activeRequest.libraryOwner === activeRequest.seat
                ? undefined
                : playerNames[activeRequest.libraryOwner]
            }
            cards={activeRequest.cards.map((card) => ({
              groupId: card.groupId,
              cardId: card.cardId,
              name: cardCache[card.cardId]?.name ?? card.name,
              imageUrl: cardPicture(card.cardId, cardCache),
            }))}
            onAnswer={(top, other) => {
              sendDecision({ action: 'arrangeLibraryTop', top, other });
            }}
          />
        )}

        {activeRequest?.kind === 'chooseLibraryCards' && canViewerAct && (
          <LibraryPickDialog
            key={currentView.decisionIndex}
            purpose={activeRequest.purpose}
            min={activeRequest.min}
            max={activeRequest.max}
            description={activeRequest.description}
            cards={activeRequest.cards.map((card) => ({
              groupId: card.groupId,
              cardId: card.cardId,
              name: cardCache[card.cardId]?.name ?? card.name,
              selectable: card.selectable,
              imageUrl: cardPicture(card.cardId, cardCache),
            }))}
            onAnswer={(chosen) => {
              sendDecision({ action: 'chooseLibraryCards', chosen });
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

        {activeRequest?.kind === 'chooseVote' && canViewerAct && (
          <VoteDialog
            key={currentView.decisionIndex}
            sourceName={activeRequest.sourceName}
            text={activeRequest.text}
            options={activeRequest.options}
            optional={activeRequest.optional}
            votesSoFar={activeRequest.votesSoFar}
            seatName={(seat) => playerNames[seat] ?? `Seat ${(seat + 1).toString()}`}
            onAnswer={(choice) => {
              sendDecision({ action: 'chooseVote', choice });
            }}
          />
        )}

        {activeRequest?.kind === 'chooseEffectOption' && canViewerAct && (
          <ChoiceOptionDialog
            key={currentView.decisionIndex}
            title={activeRequest.title}
            sourceName={activeRequest.sourceName}
            text={activeRequest.text}
            options={activeRequest.options}
            onCancel={canCancel(activeRequest) ? handleCancelCast : undefined}
            onAnswer={(choice) => {
              sendDecision({ action: 'chooseEffectOption', choice });
            }}
          />
        )}

        {timeTravel.exiled.length > 0 && canViewerAct && (
          <TimeTravelDialog
            key={currentView.decisionIndex}
            sourceName={asker?.name ?? ''}
            options={timeTravel.exiled.map((id) => {
              const found = currentView.exile.find((g) => g.id === id);
              return {
                id,
                name: nameOfGroup(id) ?? 'Card',
                imageUrl: pictureOfGroup(id),
                copies: Number(found?.qty ?? '1'),
                counters: Number(found?.state.counters.time ?? '0'),
              };
            })}
            onConfirm={timeTravel.confirmExiled}
          />
        )}

        {timeTravel.pile && (
          <TimePileDialog
            key={timeTravel.pile.id}
            name={nameOfGroup(timeTravel.pile.id) ?? 'permanents'}
            copies={timeTravel.pile.qty}
            initial={timeTravel.changes.get(timeTravel.pile.id)}
            onConfirm={timeTravel.setPile}
            onCancel={timeTravel.closePile}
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

        {activeRequest?.kind === 'chooseReplacement' && canViewerAct && !boardPick && (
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
    </CloseZoomOnDialogContext>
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
