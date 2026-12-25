import type { CSSProperties } from 'react';
import type { Color } from '../../generated/Color';
import type { KeywordId } from '../../generated/KeywordId';
import { markTitle } from './keywordLabels';
import type { KeywordMark } from './keywordLabels';
import { KEYWORD_NAMES } from './keywordNames';

export const MAX_KEYWORD_ICONS = 6;
export const SMALL_TILE_KEYWORD_ICONS = 3;

const ICONS: Partial<Record<KeywordId, string>> = {
  deathtouch:
    'M12 3a7.5 7.5 0 0 0-7.5 7.5c0 2.4 1.2 4.1 3 5.2V20h9v-4.3c1.8-1.1 3-2.8 3-5.2A7.5 7.5 0 0 0 12 3ZM9 10v1.5M15 10v1.5M12 20v-3',
  banding: 'M9 7a5 5 0 1 0 0 10a5 5 0 0 0 0-10ZM15 7a5 5 0 1 0 0 10a5 5 0 0 0 0-10Z',
  bandsWithOther:
    'M8.5 9a4.500 4.500 0 1 0 0 9a4.500 4.500 0 0 0 0-9ZM15.500 9a4.500 4.500 0 1 0 0 9a4.500 4.500 0 0 0 0-9ZM9 4h6M12 2v4',
  cumulativeUpkeep: 'M4 20h16M5 20v-4h4v4M10 20v-8h4v8M15 20V7h4v13M12 8V3M9.5 5.5L12 3l2.5 2.5',
  bushido: 'M19 3c-3 7-7 11-13 14M7.500 12.500l4 4M9 15l-5 5M12 21a9 9 0 0 0 9-9',
  modular: 'M4 9h5V7a2 2 0 1 1 4 0v2h5v4h-1a2 2 0 1 0 0 4h1v3H4Z',
  provoke: 'M4 13V9l11-5v14L4 13ZM7 14v5h3v-4M18.500 8a4 4 0 0 1 0 6',
  soulshift:
    'M12 21c-5-2-6-6-4-9 1 1.500 2 2 3 2-1.500-4 0-8 4-11-.5 4 3 6 3 11 0 4-2.500 6-6 7ZM4 6h5M9 6L7 4M9 6L7 8',
  defender: 'M4 20V6h4v3.5h2.2V6h3.6v3.5H16V6h4v14ZM4 14.5h16',
  doubleStrike: 'M4 4l12.5 12.5M20 4L7.5 16.5M14 19l5-5M5 14l5 5M17 17l3 3M7 17l-3 3',
  echo: 'M6 10v4M9.5 7.5v9M13 5a9 9 0 0 1 0 14M16.5 3a12 12 0 0 1 0 18',
  evolve:
    'M7 3c0 6 10 6 10 12 0 3-2 5-4 6M17 3c0 6-10 6-10 12 0 3 2 5 4 6M8.500 6h7M8.500 14.500h7',
  extort:
    'M12 3a9 9 0 1 0 0 18a9 9 0 0 0 0-18ZM14.800 9c-.8-1.700-5.300-1.700-5.300.7 0 2.700 5.300 1.700 5.300 4.400 0 2.500-4.700 2.500-5.500.6M12 6v12',
  dethrone: 'M4 19V8l4 4 4-7 4 7 4-4v11ZM12 5l-1.500 6 3 2.500L12 19',
  prowess: 'M12 3l6.500 6.500H15V15H9V9.500H5.500ZM6.500 18h11M8.500 21h7',
  renown:
    'M12 9.500a5.700 5.700 0 1 0 0 11.400a5.700 5.700 0 0 0 0-11.400ZM8.500 10L5 3h4l3 6.500L15 3h4l-3.500 7M12 12.700v5M9.500 15.200h5',
  ingest:
    'M4 4c2 4.500 5 6.500 8 6.500s6-2 8-6.500M4 20c2-4.500 5-6.500 8-6.500s6 2 8 6.500M8.500 9.500V12M15.500 9.500V12M12 13.500V11',
  myriad:
    'M12 4a2.500 2.500 0 1 0 0 5a2.500 2.500 0 0 0 0-5ZM8 20v-5a4 4 0 0 1 8 0v5M5 8.500a1.700 1.700 0 1 0 0 3.400M19 8.500a1.700 1.700 0 1 1 0 3.400M2.500 19v-2.500c0-1.300 1-2 2.500-2M21.500 19v-2.500c0-1.300-1-2-2.500-2',
  skulk:
    'M3 17c2.500-8.500 5.500-12 9-12s6.500 3.500 9 12c-3-2-6-3-9-3s-6 1-9 3ZM9.500 10v1M14.500 10v1M4 20.500h16',
  melee: 'M5 20L17 8M14 4.500l5.500 5.500M19 20L7 8M10 4.500L4.500 10',
  graft: 'M12 21v-9M12 12c0-4 3-6 8-6 0 4-3 6-8 6ZM12 15c0-3-2.500-5-7-5 0 3 2.500 5 7 5ZM8 21h8',
  vanishing:
    'M12 7.500a7 7 0 1 0 7 7M12 14.500V10M12 14.500h3M10 3h4M12 3v4.500M16 8.500h.01M19 11.500h.01',
  persist:
    'M5 12a7 7 0 1 1 2.500 5.400M5 12H2.500M5 12l2.500-3M12 9v6M9 12h0M9.500 15l2.500 2 2.500-2',
  undying:
    'M5 12a7 7 0 1 1 2.500 5.400M5 12H2.500M5 12l2.500-3M12 16V9M9.500 11l2.500-2.500 2.500 2.500',
  wither:
    'M12 21c0-6 0-9 4-13M16 8c-4 0-7-2-8-5 4-1 8 1 8 5ZM12.500 13c-3-1-6 0-7 3 3 1 6 0 7-3ZM16 15l4 4M20 15l-4 4',
  exalted: 'M12 9l3 8H9ZM12 3v3M5 6l2 2M19 6l-2 2M3 12h3M18 12h3M7 21h10',
  annihilator:
    'M12 3v5M12 16v5M3 12h5M16 12h5M5.500 5.500l3.500 3.500M15 15l3.500 3.500M18.500 5.500L15 9M9 15l-3.500 3.500M12 10.500v3M10.500 12h3',
  umbraArmor:
    'M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6ZM12 8c-2 0-3 1.500-3 3.500V16l1.500-1 1.500 1 1.500-1 1.500 1v-4.500C15 9.500 14 8 12 8Z',
  infect:
    'M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8ZM12 3v5M12 16v5M3.500 8l4.600 2.300M15.900 13.700l4.600 2.300M20.500 8l-4.600 2.300M8.100 13.700L3.500 16',
  soulbond: 'M9 7a5 5 0 1 0 0 10 5 5 0 0 0 0-10ZM15 7a5 5 0 1 0 0 10 5 5 0 0 0 0-10Z',
  battleCry: 'M6 21V4M6 4c5-2 7 3 13 0v8c-6 3-8-2-13 0',
  unleash:
    'M9 8a3.500 3.500 0 1 0-4 4M5 12a3.500 3.500 0 0 0 5 2M15 10a3.500 3.500 0 1 1 1 6a3.500 3.500 0 0 1-3-1M11 5l1-2M15 6l2-2M8 18l-1 2',
  absorb: 'M12 3l7 3v5c0 5-3 8-7 10-4-2-7-5-7-10V6ZM12 7v7M9 11.500l3 3 3-3',
  frenzy: 'M5 4c1 5 1 9-1 15M11 3c1 6 1 11-1 18M17 4c1 5 1 9-1 15M20 8c.5 3 .5 5-.5 8',
  poisonous:
    'M4 5c5-2 11-2 16 0M7 4.500L8.500 13 11 4M13 4l2.500 9L17 4.500M15.500 16c-1.500 2-1.500 4 0 4s1.500-2 0-4Z',
  afflict:
    'M12 3v18M12 3L8.500 7.500M12 3l3.500 4.500M5 9c0 5 3 8 7 8s7-3 7-8M5 9L3 11.500M5 9l2.500 2',
  ascend: 'M3 20h18M5 20v-6h4v6M10 20V9h4v11M15 20v-8h4v8M12 9V3M9.500 5.500L12 3l2.500 2.500',
  mentor:
    'M8 5a2.500 2.500 0 1 0 0 5 2.500 2.500 0 0 0 0-5ZM3.500 20v-4a4.500 4.500 0 0 1 9 0v4M17 11a2 2 0 1 0 0 4 2 2 0 0 0 0-4ZM13.500 20a3.500 3.500 0 0 1 7 0',
  daybound:
    'M12 8a4 4 0 1 0 0 8a4 4 0 0 0 0-8ZM12 2.500v2.500M12 19v2.500M2.500 12h2.500M19 12h2.500M5.300 5.300l1.800 1.800M16.900 16.900l1.800 1.800M18.700 5.300l-1.800 1.800M7.100 16.900l-1.800 1.800',
  nightbound: 'M19.500 14.500A8 8 0 1 1 9.500 4.500a6.500 6.500 0 0 0 10 10Z',
  toxic:
    'M12 3c4 5 6 8 6 11.500a6 6 0 0 1-12 0C6 11 8 8 12 3ZM9.500 13v1.500M14.500 13v1.500M10 18h4',
  decayed:
    'M5 20c1-6 1-10 3-15M9 5c4-2 9 0 10 4-1 3-5 4-8 3M10 12c-1 3 0 6 2 8M15 15v.01M18 17v.01M16 20v.01',
  mobilize:
    'M8 6a2.500 2.500 0 1 0 0 5a2.500 2.500 0 0 0 0-5ZM16 6a2.500 2.500 0 1 0 0 5a2.500 2.500 0 0 0 0-5ZM3 20c0-4 2-6 5-6s4 2 4 6M12 20c0-4 1-6 4-6s5 2 5 6',
  firebending:
    'M12 21c-4 0-7-2.500-7-6 0-4 4-5 4-11 4 1.500 5 4.500 5 7 1-.5 1.500-1.500 1.500-3 2.500 2 3.500 4.500 3.500 7 0 3.500-3 6-7 6Z',
  increment: 'M4 20h4v-4h4v-4h4V8h4M5 11V4M2 7l3-3 3 3',
  storied:
    'M12 7c-2-2-5-2.500-8-2.500V18c3 0 6 .5 8 2.500 2-2 5-2.500 8-2.500V4.500c-3 0-6 .5-8 2.500ZM12 7v13',
  training: 'M3 10v4M6 7v10M18 7v10M21 10v4M6 12h12M12 9V3M9.500 5.500L12 3l2.500 2.500',
  enlist:
    'M9 5a2.500 2.500 0 1 0 0 5 2.500 2.500 0 0 0 0-5ZM4 20v-3a5 5 0 0 1 10 0v3M18 8v8M14.500 12h7',
  livingMetal:
    'M12 8.500a3.500 3.500 0 1 0 0 7a3.500 3.500 0 0 0 0-7ZM12 3v3M12 18v3M3 12h3M18 12h3M5.600 5.600l2.100 2.100M16.300 16.300l2.100 2.100M18.400 5.600l-2.100 2.100M7.700 16.300l-2.100 2.100',
  afterlife:
    'M6 21V11a6 6 0 0 1 12 0v10l-3-2-3 2-3-2ZM10 11v1.500M14 11v1.500M7.500 3.500C10 2 14 2 16.500 3.500',
  changeling:
    'M4 8a4 4 0 0 1 8 0 4 4 0 0 1-8 0ZM13 13h7v7h-7zM15 5h3a2 2 0 0 1 2 2v2.500M9 19H6a2 2 0 0 1-2-2v-2.500',
  fading: 'M6 3h12M6 21h12M7.5 3c0 5 4.5 6 4.5 9s-4.5 4-4.5 9M16.5 3c0 5-4.5 6-4.5 9s4.5 4 4.5 9',
  fear: 'M12 3a8 8 0 0 0-8 8v10l2.7-2 2.6 2 2.7-2 2.7 2 2.6-2 2.7 2V11a8 8 0 0 0-8-8ZM9 10v2M15 10v2M10 16.5c1.2-1.2 2.8-1.2 4 0',
  firstStrike: 'M20 4L9.5 14.5M20 4v4.5M20 4h-4.5M6 11l7 7M9 15l-5 5',
  flanking:
    'M12 20V8M12 8l-3 3M12 8l3 3M4 19c0-6 1-9 4-13M8 6H4.500M8 6v3.500M20 19c0-6-1-9-4-13M16 6h3.500M16 6v3.5',
  flying: 'M3 18c8 1 15-3 18-13-5 0-8 1-10 3.5-2 2.5-3 6.5-8 9.5ZM10 17c1-3 3-5 6-6',
  haste: 'M14 3L5.5 13.5H11L9.5 21 18.5 10H13Z',
  hexproof: 'M12 3l7.8 4.5v9L12 21l-7.8-4.5v-9ZM8 9.7l8 4.6M16 9.7l-8 4.6M12 7.5v9',
  phasing: 'M4 4h10v10H4zM10 17v3h3M17 10h3v3M16.500 20H20v-3.500',
  horsemanship: 'M7 21c0-5 3-6 3-9l-4 2-2-2.500L9 5l1-2 2.5 2C17 6 19 10 19 15v6M12 8.500v.5',
  indestructible: 'M7 4h10l4 5.5L12 21 3 9.5ZM3 9.5h18M8.5 9.5L12 21l3.5-11.5',
  intimidate: 'M4 6l6 4M20 6l-6 4M4 18l3-4 2.5 4 2.5-4 2.5 4 2.5-4 3 4',
  landwalk: 'M7 3h6.5v8.5l4.5 2c1.2.6 2 1.6 2 3V18H7ZM4 21.5h17M13.5 7H10.5',
  lifelink:
    'M12 20.5S3.5 15.5 3.5 9.3A4.4 4.4 0 0 1 12 7.3a4.4 4.4 0 0 1 8.5 2C20.5 15.5 12 20.5 12 20.5ZM12 10.5v5M9.5 13h5',
  menace:
    'M4 3c0 5 1.5 7 4 8M20 3c0 5-1.5 7-4 8M8 11c2.5-1.5 5.5-1.5 8 0 .8 4-1 7.5-4 10-3-2.5-4.8-6-4-10Z',
  protection: 'M12 3l8 3v5.5c0 4.5-3.2 7.8-8 9.5-4.8-1.7-8-5-8-9.5V6Z',
  rampage: 'M12 21V9M12 9l-4 4M12 9l4 4M5 13l7-7 7 7M8 6l4-3.500L16 6',
  reach: 'M6 3c9 1 14 6 15 15M6 3l15 15M3 21L14 10M14 10h-4M14 10v4',
  shadow: 'M15 3a9 9 0 1 0 6 13A8 8 0 0 1 15 3ZM17 6l1 2 2 1-2 1-1 2-1-2-2-1 2-1Z',
  shroud: 'M12 3C7 5 5 10 4 21h16C19 10 17 5 12 3ZM12 9c-2 1.5-3 3.5-3 6.5h6c0-3-1-5-3-6.5Z',
  trample: 'M5 5l7 7-7 7M12.5 5l7 7-7 7',
  trampleOverPlaneswalkers: 'M3 6l6 6-6 6M9.5 6l6 6-6 6M20.5 4v16',
  vigilance:
    'M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12ZM12 9.2a2.8 2.8 0 1 0 0 5.6 2.8 2.8 0 0 0 0-5.6Z',
  ward: 'M12 3a9 9 0 1 0 0 18 9 9 0 0 0 0-18ZM12 7.5l4 7H8Z',
};

const TINT: Record<Color, string> = {
  white: '#e9dfb8',
  blue: '#3f87c9',
  black: '#6b5b78',
  red: '#c9503f',
  green: '#3f9a5f',
};

const initials = (kind: KeywordId) =>
  KEYWORD_NAMES[kind]
    .split(' ')
    .slice(0, 2)
    .map((word) => word.charAt(0).toUpperCase())
    .join('');

function tint(colors: readonly Color[]): CSSProperties | undefined {
  if (colors.length === 0) return undefined;
  const step = 100 / colors.length;
  const stops = colors.map(
    (color, i) => `${TINT[color]} ${(i * step).toFixed(1)}% ${((i + 1) * step).toFixed(1)}%`,
  );
  return { '--kw-tint': `linear-gradient(90deg, ${stops.join(', ')})` } as CSSProperties;
}

function KeywordIcon({ mark }: { mark: KeywordMark }) {
  const title = markTitle(mark);
  const path = ICONS[mark.kind];
  return (
    <span
      className="kw-icon"
      data-keyword={mark.kind}
      data-tinted={mark.colors.length > 0 ? 'true' : undefined}
      role="img"
      aria-label={title}
      title={title}
      style={tint(mark.colors)}
    >
      {path === undefined ? (
        <b aria-hidden="true">{initials(mark.kind)}</b>
      ) : (
        <svg viewBox="0 0 24 24" aria-hidden="true">
          <path d={path} />
        </svg>
      )}
      {mark.counters !== null && <em aria-hidden="true">{mark.counters}</em>}
    </span>
  );
}

function MoreIcon({ rest, small }: { rest: readonly KeywordMark[]; small?: boolean }) {
  const title = rest.map(markTitle).join(', ');
  return (
    <span
      className={small ? 'kw-icon kw-more-small' : 'kw-icon kw-more'}
      role="img"
      aria-label={title}
      title={title}
    >
      <b aria-hidden="true">+{rest.length}</b>
    </span>
  );
}

export function KeywordIcons({ marks }: { marks: readonly KeywordMark[] }) {
  if (marks.length === 0) return null;
  const shown = marks.length > MAX_KEYWORD_ICONS ? marks.slice(0, MAX_KEYWORD_ICONS - 1) : marks;
  const rest = marks.slice(shown.length);
  return (
    <span
      className="kw-icons"
      data-many={marks.length > SMALL_TILE_KEYWORD_ICONS ? 'true' : undefined}
    >
      {shown.map((mark) => (
        <KeywordIcon key={mark.kind} mark={mark} />
      ))}
      {rest.length > 0 && <MoreIcon rest={rest} />}
      {marks.length > SMALL_TILE_KEYWORD_ICONS && (
        <MoreIcon rest={marks.slice(SMALL_TILE_KEYWORD_ICONS - 1)} small />
      )}
    </span>
  );
}
