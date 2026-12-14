import { useState, type ReactNode } from 'react';
import { NO_GAME_FILTERS, type GameFilters, type GameSource } from '../api';
import type { PackInfo } from '../generated/PackInfo';
import { GameList } from './GameList';
import { packFacts, usePackInfo } from './packInfo';
import './replayBrowser.css';

interface GameBrowserProps {
  source: GameSource;
  closeLabel: string;
  onClose: () => void;
  onOpen: (game: number) => void;
  busy?: boolean;
}

export function TruncatedNotice({ info }: { info: PackInfo | null }) {
  if (!info?.truncated) return null;
  return (
    <div className="replay-notice" role="status">
      This pack was cut short: {info.truncationReason ?? 'its index is missing'}. The games found
      are listed.
    </div>
  );
}

interface BrowserHeadProps {
  backLabel: string;
  onBack: () => void;
  title: ReactNode;
  facts?: string | null;
  action?: ReactNode;
}

export function BrowserHead({ backLabel, onBack, title, facts, action }: BrowserHeadProps) {
  return (
    <div className="browser-head">
      <button type="button" className="text-btn browser-back" onClick={onBack}>
        <span aria-hidden="true">&larr; </span>
        {backLabel}
      </button>
      {title}
      {facts && <p className="browser-facts">{facts}</p>}
      {action}
    </div>
  );
}

export function GameBrowser({
  source,
  closeLabel,
  onClose,
  onOpen,
  busy = false,
}: GameBrowserProps) {
  const { info, error } = usePackInfo(source);
  const [filters, setFilters] = useState<GameFilters>(NO_GAME_FILTERS);
  const title = source.kind === 'run' ? source.name : 'Uploaded pack';

  return (
    <div className="replay-browser" role="region" aria-label="Games">
      <BrowserHead
        backLabel={closeLabel}
        onBack={onClose}
        title={<h2 className="browser-name">{title}</h2>}
        facts={info && packFacts(info)}
      />
      <TruncatedNotice info={info} />
      {error && <div className="replay-error">{error}</div>}
      <GameList
        source={source}
        info={info}
        filters={filters}
        onFiltersChange={setFilters}
        onOpen={onOpen}
        busy={busy}
      />
    </div>
  );
}
