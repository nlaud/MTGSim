import { useEffect } from 'react';
import { createPortal } from 'react-dom';
import type { CardStatusResponse } from '../generated/CardStatusResponse';

interface CardDataBannerProps {
  cardStatus: CardStatusResponse | null;
  isChecking: boolean;
  onTriggerUpdate: () => void;
}

function ImportOverlay() {
  useEffect(() => {
    const page = document.getElementById('root');
    page?.setAttribute('inert', '');
    return () => {
      page?.removeAttribute('inert');
    };
  }, []);

  return createPortal(
    <div className="import-overlay">
      <div
        className="import-card"
        role="alertdialog"
        aria-modal="true"
        aria-label="Importing card data"
      >
        <b>Importing card data</b>
        <div className="track indeterminate">
          <i />
        </div>
        <div className="muted">
          The download is complete. Building the card database takes about a minute.
        </div>
      </div>
    </div>,
    document.body,
  );
}

export function CardDataBanner({ cardStatus, isChecking, onTriggerUpdate }: CardDataBannerProps) {
  if (!cardStatus) {
    return null;
  }

  if (cardStatus.state === 'updating' && cardStatus.progress?.phase === 'importing') {
    return <ImportOverlay />;
  }

  if (cardStatus.state === 'updating') {
    const progress = cardStatus.progress;
    let percent = 20;
    let label = 'Downloading card data...';

    if (progress) {
      const bytesDoneNum = Number(progress.bytesDone);
      const doneMB = (bytesDoneNum / (1024 * 1024)).toFixed(1);
      if (progress.bytesTotal !== null && progress.bytesTotal > 0n) {
        const bytesTotalNum = Number(progress.bytesTotal);
        const totalMB = (bytesTotalNum / (1024 * 1024)).toFixed(1);
        percent = Math.min(100, Math.round((bytesDoneNum / bytesTotalNum) * 100));
        label = `${doneMB} of ${totalMB} MB - file ${progress.fileIndex.toString()} of ${progress.fileCount.toString()}`;
      } else {
        label = `${doneMB} MB downloaded - file ${progress.fileIndex.toString()} of ${progress.fileCount.toString()}`;
      }
    }

    return (
      <div className="banner" role="region" aria-label="Card data download in progress">
        <div>
          <b>Downloading card data</b>
          {progress?.currentFile ? ` (${progress.currentFile})` : ''}
        </div>
        <div className="track">
          <i style={{ width: `${percent.toString()}%` }} />
        </div>
        <div className="muted">{label}</div>
      </div>
    );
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
