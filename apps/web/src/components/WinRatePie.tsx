import { useState } from 'react';
import {
  intervalText,
  pieSlices,
  placeStat,
  placementInterval,
  plusMinus,
  type PlacementInterval,
} from './chartMath';
import type { ChartDeck } from './ChartDeck';
import { KeyStat } from './KeyStat';
import { formatPercent, ordinal } from './runFormat';

const RADIUS = 100;
const DRAWS = 'draws';

interface WinRatePieProps {
  decks: ChartDeck[];
  /** The games of the run, to count the drawn ones. */
  games: number;
  places: number;
  showBot: boolean;
  onShowGames: (deck: string) => void;
}

interface Entry {
  id: string;
  name: string;
  bot: string | null;
  color: string;
  hatched: boolean;
  count: number;
  rate: number;
  plusMinus: string | null;
  /** The average place, with its interval. Draws have none. */
  placement: PlacementInterval | null;
  title: string;
  deck: string | null;
}

function deckEntry(d: ChartDeck, place: number, showBot: boolean): Entry {
  const stat = placeStat(d.stats, place);
  const mulligans = d.stats.mean_mulligans.toFixed(2);
  return {
    id: d.stats.label,
    name: d.name,
    bot: showBot ? d.stats.bot : null,
    color: d.color,
    hatched: false,
    count: stat.count,
    rate: stat.rate,
    plusMinus: plusMinus(stat.rate, stat),
    placement: placementInterval(d.stats.placement_counts, d.stats.games),
    title: `${d.name}: ${formatPercent(stat.rate)}, ${intervalText(stat)}. ${d.stats.games.toString()} games, ${mulligans} mulligans per game.`,
    deck: d.stats.deck,
  };
}

/** The games with no sole winner: every game not won by one deck. */
function drawsEntry(decks: ChartDeck[], games: number): Entry | null {
  const count = games - decks.reduce((sum, d) => sum + d.stats.wins, 0);
  if (count <= 0) return null;
  return {
    id: DRAWS,
    name: 'Draws',
    bot: null,
    color: 'url(#draws-hatch)',
    hatched: true,
    count,
    rate: count / games,
    plusMinus: null,
    placement: null,
    title: `Draws: ${count.toString()} of ${games.toString()} games had no sole winner.`,
    deck: null,
  };
}

/** The average place and the wider half of its 95% interval: "1.87" and "± 0.12". */
function PlaceStat({ placement }: { placement: PlacementInterval | null }) {
  if (!placement) return <span className="key-stat" />;
  const half = Math.max(placement.mean - placement.low, placement.high - placement.mean);
  return <KeyStat value={placement.mean.toFixed(2)} plusMinus={`± ${half.toFixed(2)}`} />;
}

export function WinRatePie({ decks, games, places, showBot, onShowGames }: WinRatePieProps) {
  const [place, setPlace] = useState(0);
  const [active, setActive] = useState<string | null>(null);

  const entries = decks
    .map((d) => deckEntry(d, place, showBot))
    .sort((a, b) => b.rate - a.rate || a.name.localeCompare(b.name));
  const draws = place === 0 ? drawsEntry(decks, games) : null;
  const all = draws ? [...entries, draws] : entries;
  const slices = pieSlices(
    all.map((e) => e.count),
    RADIUS,
  );

  return (
    <div className={active === null ? 'win-rates' : 'win-rates has-active'}>
      <div className="chart-head">
        <h3>Win rates</h3>
        <select
          className="place-select"
          aria-label="Place"
          value={place}
          onChange={(e) => {
            setPlace(Number(e.target.value));
          }}
        >
          {Array.from({ length: places }, (_, i) => (
            <option key={i} value={i}>
              {ordinal(i + 1)} place
            </option>
          ))}
        </select>
      </div>
      <div className="pie-and-key">
        <svg className="pie" viewBox="-110 -110 220 220" aria-hidden="true">
          <defs>
            <pattern
              id="draws-hatch"
              width="8"
              height="8"
              patternUnits="userSpaceOnUse"
              patternTransform="rotate(45)"
            >
              <rect width="8" height="8" fill="#2b333d" />
              <rect width="3" height="8" fill="#6b7580" />
            </pattern>
          </defs>
          {slices.map((slice) => {
            const entry = all[slice.index];
            if (!entry) return null;
            const className = active === entry.id ? 'pie-slice active' : 'pie-slice';
            return (
              <path
                key={entry.id}
                d={slice.path}
                fill={entry.color}
                className={className}
                data-deck={entry.deck ?? undefined}
                onPointerEnter={() => {
                  setActive(entry.id);
                }}
                onPointerLeave={() => {
                  setActive(null);
                }}
                onClick={() => {
                  if (entry.deck !== null) onShowGames(entry.deck);
                }}
              >
                <title>{entry.title}</title>
              </path>
            );
          })}
        </svg>
        <ul className="chart-key">
          <li className="key-head" aria-hidden="true">
            <span className="key-head-rate">
              {place === 0 ? 'Win rate' : `${ordinal(place + 1)} place`}
            </span>
            <span className="key-head-place">Average place</span>
          </li>
          {all.map((entry) => {
            const content = (
              <>
                <i
                  className={entry.hatched ? 'swatch hatched' : 'swatch'}
                  style={entry.hatched ? undefined : { background: entry.color }}
                />
                <span className="key-name">
                  {entry.name}
                  {entry.bot !== null && <span className="key-bot">{entry.bot}</span>}
                </span>
                <KeyStat value={formatPercent(entry.rate)} plusMinus={entry.plusMinus} />
                <PlaceStat placement={entry.placement} />
              </>
            );
            const events = {
              onPointerEnter: () => {
                setActive(entry.id);
              },
              onPointerLeave: () => {
                setActive(null);
              },
            };
            return (
              <li key={entry.id}>
                {entry.deck !== null ? (
                  <button
                    type="button"
                    className={active === entry.id ? 'key-entry active' : 'key-entry'}
                    title={entry.title}
                    data-deck={entry.deck}
                    onFocus={() => {
                      setActive(entry.id);
                    }}
                    onBlur={() => {
                      setActive(null);
                    }}
                    onClick={() => {
                      if (entry.deck !== null) onShowGames(entry.deck);
                    }}
                    {...events}
                  >
                    {content}
                  </button>
                ) : (
                  <div
                    className={active === entry.id ? 'key-entry active' : 'key-entry'}
                    title={entry.title}
                    {...events}
                  >
                    {content}
                  </div>
                )}
              </li>
            );
          })}
        </ul>
      </div>
    </div>
  );
}
