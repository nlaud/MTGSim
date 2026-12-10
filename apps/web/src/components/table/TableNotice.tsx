import type { Notice } from './useTableNotice';

/** Shows the message of the table above the hand, where the player acts. */
export function TableNotice({ notice }: { notice: Notice | null }) {
  // The region is always there, so a screen reader announces each message as it appears.
  return (
    <div className="table-notice" role="alert">
      {notice && (
        <span key={notice.id} className="table-notice-text">
          {notice.text}
        </span>
      )}
    </div>
  );
}
