import { useMemo, useRef, useState } from 'react';
import type { CSSProperties, SyntheticEvent } from 'react';
import type { CardDetail } from '../../generated/CardDetail';
import type { GroupView } from '../../generated/GroupView';
import type { Group } from '../../generated/Group';
import type { CommanderView } from '../../generated/CommanderView';
import type { DungeonView } from '../../generated/DungeonView';
import type { CounterKind } from '../../generated/CounterKind';
import type { Qty } from '../../generated/Qty';
import type { GroupId } from '../../generated/GroupId';
import type { ManaPool } from '../../generated/ManaPool';
import { formatQty } from '../cardStackUtils';
import type { TimeChanges } from './timeTravelPick';
import { BattlefieldTile } from './BattlefieldTile';
import type { DoorAction } from './BattlefieldTile';
import { usePartReturn } from './usePartReturn';
import { useRowScroll } from './rowScroll';
import { LibraryGraveyardPiles } from './LibraryGraveyardPiles';
import { HandBacks } from './HandBacks';
import { SeatCommanderDamage, SeatCommandZone } from './SeatCommanderInfo';
import { SeatCounterBadges } from './SeatCounterBadges';
import { SeatMenu } from './SeatMenu';
import { SeatDungeon } from './DungeonCard';
import { dungeonArt } from './dungeonArt';
import { roomTexts } from './dungeonRooms';
import { attachmentsByHost, tuckedIds } from './attachments';
import type { BoardPick } from './boardPick';
import { laneOf } from './lanes';
import { cardImageUrl } from '../../api';
import { getGroupCardInfo, zoomUrls } from './types';
import type { CardPinHandler, CardZoomHandler, DungeonZoomHandler, PendingPart } from './types';
import { DivisionStepper } from './DivisionStepper';
import type { DivisionControl } from './DivisionStepper';

export interface SeatTag {
  kind:
    | 'controlled'
    | 'monarch'
    | 'initiative'
    | 'epic'
    | 'citys-blessing'
    | 'enduring-story'
    | 'speed'
    | 'keyword'
    | 'enchanted';
  text: string;
  title: string;
}

interface SeatBattlefieldProps {
  seatIndex: number;
  seatName: string;
  life: Qty;
  handCount: Qty;
  revealedHand?: (GroupView | Group)[] | null | undefined;
  manaPool?: ManaPool | undefined;
  counters?: Partial<Record<CounterKind, Qty>> | undefined;
  isViewer: boolean;
  isSandbox: boolean;
  battlefield: (GroupView | Group)[];
  phasedOut?: GroupView[] | undefined;
  libraryCount: Qty;
  libraryShuffles?: number | undefined;
  libraryTop?: GroupView | Group | null | undefined;
  graveyard: (GroupView | Group)[];
  exile?: (GroupView | Group)[] | undefined;
  cardCache: Record<string, CardDetail>;
  tokenArt?: Record<string, string | null> | undefined;
  legalTargetIds?: GroupId[] | undefined;
  isSeatTargetCandidate?: boolean | undefined;
  isSeatPicked?: boolean | undefined;
  isAttackCandidate?: boolean | undefined;
  isActivePlayer?: boolean | undefined;
  playerCount?: number | undefined;
  legalAttackerIds?: GroupId[] | undefined;
  pendingParts?: ReadonlyMap<GroupId, readonly PendingPart[]> | undefined;
  legalBlockerIds?: GroupId[] | undefined;
  selectedBlockerId?: GroupId | null | undefined;
  pickedQty?: ReadonlyMap<GroupId, Qty> | undefined;
  timeChanges?: TimeChanges | undefined;
  boardPickKind?: BoardPick['kind'] | undefined;
  clickableManaSourceIds?: GroupId[] | undefined;
  divisionByGroup?: ReadonlyMap<GroupId, DivisionControl> | undefined;
  seatDivision?: DivisionControl | undefined;
  activatableIds?: GroupId[] | undefined;
  doorPicks?: readonly { groupId: GroupId; door: number }[] | undefined;
  doorAction?: DoorAction | undefined;
  onDoorClick?: ((group: GroupView | Group, door: number) => void) | undefined;
  attackTargetIds?: GroupId[] | undefined;
  onTileClick?: ((group: GroupView | Group, part?: PendingPart) => void) | undefined;
  onPlayerTargetClick?: ((seat: number) => void) | undefined;
  onSetLife?: ((seat: number, newLife: string) => void) | undefined;
  onHoverCard?: CardZoomHandler | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: CardPinHandler | undefined;
  onHoverDungeon?: DungeonZoomHandler | undefined;
  onMoveClick?: ((group: GroupView | Group, cardName: string, rect?: DOMRect) => void) | undefined;
  commanders?: readonly CommanderView[] | undefined;
  command?: readonly (GroupView | Group)[] | undefined;
  commanderDamageLimit?: Qty | null | undefined;
  dungeons?: readonly DungeonView[] | undefined;
  roomChoice?: { dungeon: number; options: readonly number[] } | null | undefined;
  onChooseRoom?: ((room: number) => void) | undefined;
  playerNames?: readonly string[] | undefined;
  hasLeft?: boolean | undefined;
  seatTags?: readonly SeatTag[] | undefined;
  seatMenu?:
    | {
        alwaysMoveToCommandZone: boolean;
        onToggleAlwaysMove: () => void;
        onConcede: () => void;
      }
    | undefined;
}

export function SeatBattlefield({
  seatIndex,
  seatName,
  life,
  handCount,
  revealedHand,
  manaPool,
  counters,
  isViewer,
  isSandbox,
  battlefield,
  phasedOut = [],
  libraryCount,
  libraryShuffles,
  libraryTop,
  graveyard,
  exile = [],
  cardCache,
  tokenArt,
  legalTargetIds,
  isSeatTargetCandidate = false,
  isSeatPicked = false,
  isAttackCandidate = false,
  isActivePlayer = false,
  playerCount = 2,
  legalAttackerIds,
  pendingParts,
  legalBlockerIds,
  selectedBlockerId,
  pickedQty,
  timeChanges,
  divisionByGroup,
  seatDivision,
  boardPickKind,
  clickableManaSourceIds,
  activatableIds,
  doorPicks,
  doorAction,
  onDoorClick,
  attackTargetIds,
  onTileClick,
  onPlayerTargetClick,
  onSetLife,
  onHoverCard,
  onLeaveCard,
  onContextMenuCard,
  onHoverDungeon,
  onMoveClick,
  commanders = [],
  command = [],
  commanderDamageLimit = null,
  dungeons = [],
  roomChoice = null,
  onChooseRoom,
  playerNames = [],
  hasLeft = false,
  seatTags = [],
  seatMenu,
}: SeatBattlefieldProps) {
  const [editingLife, setEditingLife] = useState(false);
  const [lifeInput, setLifeInput] = useState(life);

  const seatRef = useRef<HTMLDivElement>(null);
  usePartReturn(seatRef);
  const rowRef = useRowScroll();
  const phasedOutIds = new Set(phasedOut.map((g) => g.id));
  const permanents = [...battlefield, ...phasedOut];
  const attachments = attachmentsByHost(permanents);
  const tucked = tuckedIds(attachments);
  const seatPermanents = permanents.filter(
    (g) => g.state.controller === seatIndex && !tucked.has(g.id),
  );

  const creatures: (GroupView | Group)[] = [];
  const lands: (GroupView | Group)[] = [];
  const others: (GroupView | Group)[] = [];

  for (const group of seatPermanents) {
    const lane = laneOf(group, cardCache, tokenArt);
    if (lane === 'creatures') {
      creatures.push(group);
    } else if (lane === 'lands') {
      lands.push(group);
    } else {
      others.push(group);
    }
  }

  const handleLifeSubmit = (e: SyntheticEvent<HTMLFormElement>) => {
    e.preventDefault();
    if (onSetLife) {
      onSetLife(seatIndex, lifeInput);
    }
    setEditingLife(false);
  };

  const hasMana =
    manaPool &&
    (manaPool.white !== '0' ||
      manaPool.blue !== '0' ||
      manaPool.black !== '0' ||
      manaPool.red !== '0' ||
      manaPool.green !== '0' ||
      manaPool.colorless !== '0');

  const isTarget = isSeatTargetCandidate || isAttackCandidate;
  const whoHeaderClass = isAttackCandidate
    ? 'who target-legal attack-target'
    : isSeatTargetCandidate
      ? `who target-legal${isSeatPicked ? ' picked' : ''}`
      : 'who';

  const lifeDisplay =
    isSandbox && editingLife ? (
      <form onSubmit={handleLifeSubmit} className="life-form">
        <input
          type="text"
          className="life-input"
          value={lifeInput}
          onChange={(e) => {
            setLifeInput(e.target.value);
          }}
          autoFocus
          aria-label={`Set life for ${seatName}`}
        />
        <button type="submit" className="life-btn">
          Set
        </button>
      </form>
    ) : (
      <span
        className={isSandbox ? 'life editable' : 'life'}
        onClick={() => {
          if (isSandbox) {
            setLifeInput(life);
            setEditingLife(true);
          }
        }}
        title={isSandbox ? 'Click to edit life' : undefined}
        aria-label={`Life: ${formatQty(life)}`}
      >
        {formatQty(life)}
      </span>
    );

  const manaPoolDisplay = hasMana && (
    <div className="mana-pool-display" aria-label={`Mana pool for ${seatName}`}>
      {manaPool.white !== '0' && (
        <span className="mana-chip mana-w" title="White mana">
          {formatQty(manaPool.white)}W
        </span>
      )}
      {manaPool.blue !== '0' && (
        <span className="mana-chip mana-u" title="Blue mana">
          {formatQty(manaPool.blue)}U
        </span>
      )}
      {manaPool.black !== '0' && (
        <span className="mana-chip mana-b" title="Black mana">
          {formatQty(manaPool.black)}B
        </span>
      )}
      {manaPool.red !== '0' && (
        <span className="mana-chip mana-r" title="Red mana">
          {formatQty(manaPool.red)}R
        </span>
      )}
      {manaPool.green !== '0' && (
        <span className="mana-chip mana-g" title="Green mana">
          {formatQty(manaPool.green)}G
        </span>
      )}
      {manaPool.colorless !== '0' && (
        <span className="mana-chip mana-c" title="Colorless mana">
          {formatQty(manaPool.colorless)}C
        </span>
      )}
    </div>
  );

  const hasCommanders = commanders.some((c) => c.owner === seatIndex);
  const commanderDamage = (
    <SeatCommanderDamage
      seatIndex={seatIndex}
      seatName={seatName}
      playerNames={playerNames}
      commanders={commanders}
      damageLimit={commanderDamageLimit}
      cardCache={cardCache}
    />
  );
  const commandZone = (
    <SeatCommandZone
      seatIndex={seatIndex}
      seatName={seatName}
      commanders={commanders}
      command={command}
      cardCache={cardCache}
      onHoverCard={onHoverCard}
      onLeaveCard={onLeaveCard}
      onContextMenuCard={onContextMenuCard}
    />
  );
  const dungeonCards = dungeons
    .filter((d) => d.owner === seatIndex)
    .map((d) => {
      const card = cardCache[d.cardId];
      const texts = roomTexts(d, card?.oracleText);
      const art = dungeonArt(card, d.rooms.length);
      return (
        <SeatDungeon
          key={d.group}
          dungeon={d}
          texts={texts}
          art={art}
          choice={roomChoice}
          onChooseRoom={(room) => {
            onChooseRoom?.(room);
          }}
          onHover={(view, rect) => {
            onHoverDungeon?.({ view, texts, art }, rect);
          }}
          onLeave={onLeaveCard}
        />
      );
    });
  const leftBadge = hasLeft && (
    <span className="left-badge" title="This seat left the game">
      Left the game
    </span>
  );
  const tagBadges = seatTags.map((tag) => (
    <span key={`${tag.kind}-${tag.text}`} className={`seat-tag ${tag.kind}`} title={tag.title}>
      {tag.text}
    </span>
  ));
  const seatMenuButton = seatMenu && !hasLeft && (
    <SeatMenu
      seatName={seatName}
      hasCommander={hasCommanders}
      alwaysMoveToCommandZone={seatMenu.alwaysMoveToCommandZone}
      onToggleAlwaysMove={seatMenu.onToggleAlwaysMove}
      onConcede={seatMenu.onConcede}
    />
  );

  const whoHeader = (
    <div
      className={whoHeaderClass}
      aria-label={`${seatName} information`}
      onClick={(e) => {
        if ((e.target as HTMLElement).closest('.life-input, .life-btn')) return;
        if (isTarget && onPlayerTargetClick) {
          onPlayerTargetClick(seatIndex);
        }
      }}
      role={isTarget ? 'button' : undefined}
      tabIndex={isTarget ? 0 : undefined}
    >
      {commandZone}
      <b>{seatName}</b>
      {seatDivision && <DivisionStepper control={seatDivision} />}
      {lifeDisplay}
      <SeatCounterBadges seatName={seatName} counters={counters} />
      {manaPoolDisplay}
      {!isViewer && <HandBacks seatName={seatName} count={handCount} />}
      {leftBadge}
      {tagBadges}
      {commanderDamage}
      {dungeonCards}
      {seatMenuButton}
    </div>
  );

  const headerClass = [
    'seat-header',
    'who',
    isAttackCandidate ? 'target-legal attack-target' : isSeatTargetCandidate ? 'target-legal' : '',
    isSeatPicked ? 'picked' : '',
    isActivePlayer ? 'active-player' : '',
    hasLeft ? 'left' : '',
  ]
    .filter(Boolean)
    .join(' ');

  const compactHeader = (
    <div
      className={headerClass}
      aria-label={`${seatName} information`}
      onClick={(e) => {
        if ((e.target as HTMLElement).closest('.life-input, .life-btn, .pile, .gy-list')) return;
        if (isTarget && onPlayerTargetClick) {
          onPlayerTargetClick(seatIndex);
        }
      }}
      role={isTarget ? 'button' : undefined}
      tabIndex={isTarget ? 0 : undefined}
    >
      <div className="seat-header-main">
        {commandZone}
        <div className="seat-identity">
          <b>{seatName}</b>
          {isActivePlayer && <span className="sr-only">Active player</span>}
          {leftBadge}
          {seatDivision && <DivisionStepper control={seatDivision} />}
          {tagBadges}
        </div>
        <div className="seat-stats">
          {lifeDisplay}
          <SeatCounterBadges seatName={seatName} counters={counters} />
          {!isViewer && <HandBacks seatName={seatName} count={handCount} />}
          {manaPoolDisplay}
        </div>
        {commanderDamage}
        {seatMenuButton}
      </div>
      {!hasLeft && (
        <div className="seat-header-right">
          {dungeonCards}
          <LibraryGraveyardPiles
            seatName={seatName}
            libraryCount={libraryCount}
            libraryShuffles={libraryShuffles}
            libraryTop={libraryTop}
            graveyard={graveyard}
            exile={exile}
            cardCache={cardCache}
            onHoverCard={onHoverCard}
            onLeaveCard={onLeaveCard}
            onContextMenuCard={onContextMenuCard}
          />
        </div>
      )}
    </div>
  );

  const tile = (g: GroupView | Group, part: PendingPart | null, key: string) => (
    <BattlefieldTile
      key={key}
      group={g}
      part={part ?? undefined}
      cardCache={cardCache}
      tokenArt={tokenArt}
      isSandbox={isSandbox}
      isTargetCandidate={legalTargetIds?.includes(g.id)}
      isAttacking={part?.role === 'attack' || g.state.attacking !== null}
      isDeclaredAttacker={part?.role === 'attack'}
      isLegalAttacker={legalAttackerIds?.includes(g.id)}
      isLegalBlocker={legalBlockerIds?.includes(g.id)}
      isSelectedBlocker={selectedBlockerId === g.id && part === null}
      pickedQty={part === null ? pickedQty?.get(g.id) : undefined}
      timeChange={part === null ? timeChanges?.get(g.id) : undefined}
      boardPickKind={boardPickKind}
      isManaClickable={clickableManaSourceIds?.includes(g.id)}
      division={part === null ? divisionByGroup?.get(g.id) : undefined}
      canActivate={activatableIds?.includes(g.id)}
      activatableIds={activatableIds}
      pickableDoors={
        part === null ? doorPicks?.filter((d) => d.groupId === g.id).map((d) => d.door) : undefined
      }
      doorAction={doorAction}
      onDoorClick={onDoorClick}
      isAttackTarget={attackTargetIds?.includes(g.id)}
      phasedOutIds={phasedOutIds}
      attachments={key === g.id.toString() ? attachments.get(g.id) : undefined}
      legalTargetIds={legalTargetIds}
      onTileClick={onTileClick}
      onHoverCard={onHoverCard}
      onLeaveCard={onLeaveCard}
      onContextMenuCard={onContextMenuCard}
      onMoveClick={onMoveClick}
    />
  );

  const renderTile = (g: GroupView | Group) => {
    const parts = pendingParts?.get(g.id) ?? [];
    if (parts.length === 0) return [tile(g, null, g.id.toString())];
    const id = g.id.toString();
    const rest = BigInt(g.qty) - parts.reduce((sum, p) => sum + BigInt(p.qty), 0n);
    return [
      ...(rest > 0n ? [tile({ ...g, qty: rest.toString() }, null, id)] : []),
      ...parts.map((p, i) =>
        tile({ ...g, qty: p.qty }, p, rest <= 0n && i === 0 ? id : `${id}-${p.key}`),
      ),
    ];
  };

  const creatureTiles = creatures.flatMap(renderTile);
  const landTiles = lands.flatMap(renderTile);
  const otherTiles = others.flatMap(renderTile);
  const laneStyle = (count: number) => ({ '--lane-n': Math.max(1, count) }) as CSSProperties;

  const creaturesLane = (
    <div className="lane creature-lane" style={laneStyle(creatureTiles.length)}>
      <div ref={rowRef} className="row" data-row="creatures">
        {creatureTiles}
      </div>
    </div>
  );

  const revealedCards = useMemo(() => {
    if (!revealedHand || revealedHand.length === 0) return [];
    const list: { group: GroupView | Group; copyIndex: number }[] = [];
    for (const group of revealedHand) {
      const count = Math.max(1, Number(group.qty));
      for (let i = 0; i < count; i++) {
        list.push({ group, copyIndex: i });
      }
    }
    return list;
  }, [revealedHand]);

  const revealedHandRow = !isViewer && revealedCards.length > 0 && (
    <div className="revealed-hand-row" aria-label={`${seatName} hand cards`}>
      {revealedCards.map(({ group, copyIndex }) => {
        const info = getGroupCardInfo(group, cardCache, tokenArt);
        const gridUrl = info.printingId ? cardImageUrl(info.printingId, 0, 'grid') : null;
        const zoomSrcs = zoomUrls(info);
        return (
          <div
            key={`${group.id.toString()}-${copyIndex.toString()}`}
            className="revealed-hand-card"
            data-group-id={group.id.toString()}
            title={info.name}
            onMouseEnter={(e) => {
              if (zoomSrcs.length > 0 && onHoverCard) {
                onHoverCard(zoomSrcs, e.currentTarget.getBoundingClientRect());
              }
            }}
            onMouseLeave={onLeaveCard}
            onContextMenu={(e) => {
              if (zoomSrcs.length > 0 && onContextMenuCard) {
                e.preventDefault();
                onContextMenuCard(zoomSrcs, e.currentTarget.getBoundingClientRect());
              }
            }}
          >
            {gridUrl ? (
              <img src={gridUrl} alt={info.name} className="revealed-hand-img" draggable={false} />
            ) : (
              <div className="revealed-hand-fallback">{info.name}</div>
            )}
          </div>
        );
      })}
    </div>
  );

  const edgeLane = (
    <div className="lane edge-lane" style={laneStyle(landTiles.length + otherTiles.length)}>
      <div ref={rowRef} className="row lands-row" data-row="lands">
        {landTiles}
      </div>
      <div ref={rowRef} className="row end others-row" data-row="others">
        {otherTiles}
      </div>
    </div>
  );

  if (playerCount > 2) {
    return (
      <div
        ref={seatRef}
        className={[isViewer ? 'seat viewer-seat' : 'seat opponent-seat', hasLeft ? 'left' : '']
          .filter(Boolean)
          .join(' ')}
        data-seat={seatIndex.toString()}
        id={`seat-${seatIndex.toString()}`}
        aria-label={`${seatName} battlefield`}
      >
        {!isViewer && compactHeader}

        <div className="lanes">
          {!isViewer && revealedHandRow}
          {!isViewer && edgeLane}
          {!isViewer && creaturesLane}

          {isViewer && creaturesLane}
          {isViewer && edgeLane}
        </div>

        {isViewer && compactHeader}
      </div>
    );
  }

  return (
    <div
      ref={seatRef}
      className={[isViewer ? 'seat viewer-seat' : 'seat opponent-seat', hasLeft ? 'left' : '']
        .filter(Boolean)
        .join(' ')}
      data-seat={seatIndex.toString()}
      id={`seat-${seatIndex.toString()}`}
      aria-label={`${seatName} battlefield`}
    >
      {!isViewer && whoHeader}

      <div className="lanes">
        {!isViewer && revealedHandRow}
        {!isViewer && edgeLane}
        {!isViewer && creaturesLane}

        {isViewer && creaturesLane}
        {isViewer && edgeLane}
      </div>

      <LibraryGraveyardPiles
        seatName={seatName}
        libraryCount={libraryCount}
        libraryShuffles={libraryShuffles}
        libraryTop={libraryTop}
        graveyard={graveyard}
        exile={exile}
        cardCache={cardCache}
        onHoverCard={onHoverCard}
        onLeaveCard={onLeaveCard}
        onContextMenuCard={onContextMenuCard}
      />

      {isViewer && whoHeader}
    </div>
  );
}
