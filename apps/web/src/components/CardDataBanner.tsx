import { useEffect } from 'react';
import { createPortal } from 'react-dom';
import type { CardStatusResponse } from '../generated/CardStatusResponse';
import type { CardUpdateProgress } from '../generated/CardUpdateProgress';

interface CardDataBannerProps {
  cardStatus: CardStatusResponse | null;
  isChecking: boolean;
  onTriggerUpdate: () => void;
}

function downloadProgress(progress: CardUpdateProgress | null): { percent: number; label: string } {
  if (!progress) return { percent: 20, label: 'Downloading card data...' };
  const bytesDone = Number(progress.bytesDone);
  const doneMB = (bytesDone / (1024 * 1024)).toFixed(1);
  const file = `file ${progress.fileIndex.toString()} of ${progress.fileCount.toString()}`;
  if (progress.bytesTotal !== null && progress.bytesTotal > 0n) {
    const bytesTotal = Number(progress.bytesTotal);
    const totalMB = (bytesTotal / (1024 * 1024)).toFixed(1);
    return {
      percent: Math.min(100, Math.round((bytesDone / bytesTotal) * 100)),
      label: `${doneMB} of ${totalMB} MB - ${file}`,
    };
  }
  return { percent: 20, label: `${doneMB} MB downloaded - ${file}` };
}

export function CardUpdateOverlay({ cardStatus }: { cardStatus: CardStatusResponse | null }) {
  const updating = cardStatus?.state === 'updating';

  useEffect(() => {
    if (!updating) return;
    const page = document.getElementById('root');
    page?.setAttribute('inert', '');
    return () => {
      page?.removeAttribute('inert');
    };
  }, [updating]);

  if (!updating) return null;

  const progress = cardStatus.progress;
  const importing = progress?.phase === 'importing';
  const title = importing ? 'Importing card data' : 'Downloading card data';
  const download = importing ? null : downloadProgress(progress);

  return createPortal(
    <div className="import-overlay">
      <div className="import-card" role="alertdialog" aria-modal="true" aria-label={title}>
        <b>{title}</b>
        {download ? (
          <div className="track">
            <i style={{ width: `${download.percent.toString()}%` }} />
          </div>
        ) : (
          <div className="track indeterminate">
            <i />
          </div>
        )}
        <div className="muted">
          {download ? download.label : 'Building the card database takes about a minute.'}
        </div>
      </div>
    </div>,
    document.body,
  );
}

export function CardDataBanner({ cardStatus, isChecking, onTriggerUpdate }: CardDataBannerProps) {
  if (!cardStatus || cardStatus.state === 'updating') {
    return null;
  }

  if (cardStatus.state === 'none' && !cardStatus.cardDataDate) {
    return (
      <div className="banner" role="region" aria-label="Card data required notice">
        <div>
          <b>Card data is not downloaded.</b>
        </div>
        <div className="muted">
          The download is about 112 MB from Scryfall. After that the app works offline.
        </div>
        <div>
          <button
            type="button"
            className="btn2 pri"
            onClick={onTriggerUpdate}
            disabled={isChecking}
          >
            Download card data
          </button>
        </div>
      </div>
    );
  }

  if (cardStatus.lastError) {
    return (
      <div className="banner" role="alert" aria-label="Card data update error">
        <div style={{ color: 'var(--t-danger)' }}>
          <b>Card update error:</b> {cardStatus.lastError}
        </div>
        <div className="muted">Earlier card data remains in use. You can retry anytime.</div>
        <div>
          <button type="button" className="btn2" onClick={onTriggerUpdate} disabled={isChecking}>
            Retry update
          </button>
        </div>
      </div>
    );
  }

  return null;
}
