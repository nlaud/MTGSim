interface RefusalNoticeProps {
  /** Why the server refused the last action. */
  message: string;
  onDismiss: () => void;
}

/** Says why an action was refused. The game goes on, so the notice floats over the table. */
export function RefusalNotice({ message, onDismiss }: RefusalNoticeProps) {
  return (
    <div className="refusal-notice" role="alert">
      <span>{message}</span>
      <button type="button" className="btn2 quiet" aria-label="Dismiss" onClick={onDismiss}>
        ×
      </button>
    </div>
  );
}
