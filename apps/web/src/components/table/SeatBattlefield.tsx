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
import { BattlefieldTile } from './BattlefieldTile';
import type { DoorAction } from './BattlefieldTile';
import { usePartReturn } from './usePartReturn';
import { useRowScroll } from './rowScroll';
import { LibraryGraveyardPiles } from './LibraryGraveyardPiles';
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

/** A designation shown in a seat header. */
export interface SeatTag {
  kind: 'controlled' | 'monarch' | 'initiative';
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
  libraryCount: Qty;
  /** The top card of the library when an effect has its player play with it revealed. */
  libraryTop?: GroupView | Group | null | undefined;
  graveyard: (GroupView | Group)[];
  cardCache: Record<string, CardDetail>;
  /** Token art printings, by `tokenArtKey`. */
  tokenArt?: Record<string, string | null> | undefined;
  legalTargetIds?: GroupId[] | undefined;
  isSeatTargetCandidate?: boolean | undefined;
  isAttackCandidate?: boolean | undefined;
  isActivePlayer?: boolean | undefined;
  isMustDecide?: boolean | undefined;
  playerCount?: number | undefined;
  legalAttackerIds?: GroupId[] | undefined;
  /** Parts of piles picked to attack or block but not declared yet. */
  /** Parts of piles picked to attack or block, or taken by a block, shown as tiles of their own. */
  pendingParts?: ReadonlyMap<GroupId, readonly PendingPart[]> | undefined;
  legalBlockerIds?: GroupId[] | undefined;
  /** The creature in hand, a blocker or an attacker about to be placed. */
  selectedBlockerId?: GroupId | null | undefined;
  /** The permanents picked for a cost on the board, each pile with how many of it. */
  pickedQty?: ReadonlyMap<GroupId, Qty> | undefined;
  /** Which board pick is active. */
  boardPickKind?: BoardPick['kind'] | undefined;
  clickableManaSourceIds?: GroupId[] | undefined;
  /** The parts of a division among targets, on the tiles of the permanents that are targets. */
  divisionByGroup?: ReadonlyMap<GroupId, DivisionControl> | undefined;
  /** The part of a division that this seat takes as a target. */
  seatDivision?: DivisionControl | undefined;
  /** Permanents with a non-mana ability the player can activate now: they glow green. */
  activatableIds?: GroupId[] | undefined;
  /** The doors of Rooms that a click on their half picks: see `BattlefieldTile`. */
  doorPicks?: readonly { groupId: GroupId; door: number }[] | undefined;
  doorAction?: DoorAction | undefined;
  onDoorClick?: ((group: GroupView | Group, door: number) => void) | undefined;
  /** The planeswalkers and battles that the attacker being placed can attack. */
  attackTargetIds?: GroupId[] | undefined;
  onTileClick?: ((group: GroupView | Group, part?: PendingPart) => void) | undefined;
  onPlayerTargetClick?: ((seat: number) => void) | undefined;
  onSetLife?: ((seat: number, newLife: string) => void) | undefined;
  onHoverCard?: CardZoomHandler | undefined;
  onLeaveCard?: (() => void) | undefined;
  onContextMenuCard?: CardPinHandler | undefined;
  onHoverDungeon?: DungeonZoomHandler | undefined;
  onMoveClick?: ((group: GroupView | Group, cardName: string, rect?: DOMRect) => void) | undefined;
  /** Every commander of the game, for the command zone and the commander damage of this seat. */
  commanders?: readonly CommanderView[] | undefined;
  /** The command zone of the whole table. */
  command?: readonly (GroupView | Group)[] | undefined;
  /** The combat damage from one commander that makes a player lose. */
  commanderDamageLimit?: Qty | null | undefined;
  /** The dungeon cards of the command zone, of every seat. */
  dungeons?: readonly DungeonView[] | undefined;
  /** The room choice that waits for a dungeon, answered by clicking a room on its card. */
  roomChoice?: { dungeon: number; options: readonly number[] } | null | undefined;
  onChooseRoom?: ((room: number) => void) | undefined;
  playerNames?: readonly string[] | undefined;
  /** This seat left the game: it lost or conceded. */
  hasLeft?: boolean | undefined;
  /** Designations of this seat that show in its header, such as being controlled by another
   *  player (rule 724.1), the monarch (rule 726) or the initiative (rule 727). */
  seatTags?: readonly SeatTag[] | undefined;
  /** The menu of the seat on view. It is left out for a seat that cannot act. */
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
  libraryCount,
  libraryTop,
  graveyard,
  cardCache,
  tokenArt,
  legalTargetIds,
  isSeatTargetCandidate = false,
  isAttackCandidate = false,
  isActivePlayer = false,
  isMustDecide = false,
  playerCount = 2,
  legalAttackerIds,
  pendingParts,
  legalBlockerIds,
  selectedBlockerId,
  pickedQty,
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

  // Filter permanents controlled by this seat
  const seatRef = useRef<HTMLDivElement>(null);
  usePartReturn(seatRef);
  const rowRef = useRowScroll();
  // An attachment is drawn tucked under its host, whoever controls it.
  const attachments = attachmentsByHost(battlefield);
  const tucked = tuckedIds(attachments);
  const seatPermanents = battlefield.filter(
    (g) => g.state.controller === seatIndex && !tucked.has(g.id),
  );

  // Group permanents into Creatures, Lands, Others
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
      ? 'who target-legal'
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
    <span key={tag.kind} className={`seat-tag ${tag.kind}`} title={tag.title}>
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
      <b>{seatName}</b>
      {seatDivision && <DivisionStepper control={seatDivision} />}
      {lifeDisplay}
      <SeatCounterBadges seatName={seatName} counters={counters} />
      {manaPoolDisplay}
      {!isViewer && <span className="hand-count">Hand {formatQty(handCount)}</span>}
      {leftBadge}
      {tagBadges}
      {commanderDamage}
      {commandZone}
      {dungeonCards}
      {seatMenuButton}
    </div>
  );

  const headerClass = [
    'seat-header',
    'who',
    isAttackCandidate ? 'target-legal attack-target' : isSeatTargetCandidate ? 'target-legal' : '',
    isActivePlayer ? 'active-player' : '',
    isMustDecide ? 'must-decide' : '',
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
        <div className="seat-identity">
          <b>{seatName}</b>
          {/* The header's left bar marks the active player and its outline the seat that must
              decide. Screen readers get the same as text. */}
          {isActivePlayer && <span className="sr-only">Active player</span>}
          {isMustDecide && <span className="sr-only">Must decide</span>}
          {leftBadge}
          {seatDivision && <DivisionStepper control={seatDivision} />}
          {tagBadges}
        </div>
        <div className="seat-stats">
          {lifeDisplay}
          <SeatCounterBadges seatName={seatName} counters={counters} />
          {!isViewer && <span className="hand-count">Hand {formatQty(handCount)}</span>}
          {manaPoolDisplay}
        </div>
        {commanderDamage}
        {seatMenuButton}
      </div>
      {/* A seat that left the game owns nothing (rule 800.4a), so its empty piles are left out. */}
      {!hasLeft && (
        <div className="seat-header-right">
          {commandZone}
          {dungeonCards}
          <LibraryGraveyardPiles
            seatName={seatName}
            libraryCount={libraryCount}
            libraryTop={libraryTop}
            graveyard={graveyard}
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
      attachments={key === g.id.toString() ? attachments.get(g.id) : undefined}
      legalTargetIds={legalTargetIds}
      onTileClick={onTileClick}
      onHoverCard={onHoverCard}
      onLeaveCard={onLeaveCard}
      onContextMenuCard={onContextMenuCard}
      onMoveClick={onMoveClick}
    />
  );

  // A pile with parts picked shows as several tiles: the rest that stays, and each part that
  // attacks, blocks or is blocked, so the counts are clear before the declaration goes out.
  const renderTile = (g: GroupView | Group) => {
    const parts = pendingParts?.get(g.id) ?? [];
    // Always a list, so a pile's tile stays the same element when a part is picked, and its
    // turn shows instead of a new tile appearing turned.
    if (parts.length === 0) return [tile(g, null, g.id.toString())];
    const id = g.id.toString();
    const rest = BigInt(g.qty) - parts.reduce((sum, p) => sum + BigInt(p.qty), 0n);
    // A pile picked whole keeps its tile, so the tile does not come and go.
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
  // A lane gives its tiles the width it has, so --lane-n is how many tiles share it.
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
        style={{ '--vt-seat': `seat-${seatIndex.toString()}` } as CSSProperties}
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
      style={{ '--vt-seat': `seat-${seatIndex.toString()}` } as CSSProperties}
      aria-label={`${seatName} battlefield`}
    >
      {/* For opponent seats, who is at top */}
      {!isViewer && whoHeader}

      <div className="lanes">
        {/* For opponent: revealed hand row is top, edge lane (lands) is next, creature lane is bottom */}
        {!isViewer && revealedHandRow}
        {!isViewer && edgeLane}
        {!isViewer && creaturesLane}

        {/* For viewer: creature lane is top (nearest middle), edge lane (lands) is bottom */}
        {isViewer && creaturesLane}
        {isViewer && edgeLane}
      </div>

      <LibraryGraveyardPiles
        seatName={seatName}
        libraryCount={libraryCount}
        libraryTop={libraryTop}
        graveyard={graveyard}
        cardCache={cardCache}
        onHoverCard={onHoverCard}
        onLeaveCard={onLeaveCard}
        onContextMenuCard={onContextMenuCard}
      />

      {/* For viewer seat, who is at bottom */}
      {isViewer && whoHeader}
    </div>
  );
}
