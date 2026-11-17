import type { CardStatusResponse } from '../generated/CardStatusResponse';
import { formatCheckTime } from '../time';

interface FooterProps {
  engineVersion: string | null;
  cardStatus: CardStatusResponse | null;
  serverError: string | null;
  isChecking: boolean;
  notice: string | null;
  onTriggerUpdate: () => void;
}

export function Footer({
  engineVersion,
  cardStatus,
  serverError,
  isChecking,
  notice,
  onTriggerUpdate,
}: FooterProps) {
  const isUpdating = cardStatus !== null && cardStatus.state === 'updating';
  const hasCardData = cardStatus !== null && cardStatus.cardDataDate !== null;
  const formattedCheck = formatCheckTime(cardStatus?.lastCheckTime);

  return (
    <footer className="footer" role="status">
      <div>
        Engine{' '}
        {engineVersion ? (
          <b className="version-accent">{engineVersion}</b>
        ) : serverError ? (
          <span className="error-danger">error</span>
        ) : (
          '...'
        )}
      </div>

      <span>-</span>

      {isUpdating ? (
        <div>
          Updating card data
          {cardStatus.progress?.phase === 'importing'
            ? ', importing'
            : cardStatus.progress
              ? `, file ${cardStatus.progress.fileIndex.toString()} of ${cardStatus.progress.fileCount.toString()}`
              : '...'}
        </div>
      ) : hasCardData ? (
        <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
          <span>
            Card data <b>{cardStatus.cardDataDate}</b>
            {formattedCheck ? ` ${formattedCheck}` : ''}
          </span>
          <button
            type="button"
            className="footer-btn"
            onClick={onTriggerUpdate}
            disabled={isChecking}
          >
            Check for updates
          </button>
        </div>
      ) : (
        <div style={{ display: 'flex', gap: '8px', alignItems: 'center' }}>
          <span>No card data</span>
          <button
            type="button"
            className="footer-btn"
            onClick={onTriggerUpdate}
            disabled={isChecking}
          >
            Download card data
          </button>
        </div>
      )}

      {notice && <span style={{ color: 'var(--t-accent)' }}>{notice}</span>}

      {cardStatus?.lastError && (
        <span className="error-danger">Update failed: {cardStatus.lastError}</span>
      )}

      {serverError && !cardStatus?.lastError && <span className="error-danger">{serverError}</span>}
    </footer>
  );
}
