interface PassPriorityControlProps {
  priorityPlayerName: string | null;
  canPass: boolean;
  onPass: () => void;
}

export function PassPriorityControl({
  priorityPlayerName,
  canPass,
  onPass,
}: PassPriorityControlProps) {
  return (
    <div className="pass">
      <span>{priorityPlayerName ? `${priorityPlayerName} has priority` : 'Waiting...'}</span>
      <button type="button" disabled={!canPass} onClick={onPass} aria-label="Pass priority">
        Pass priority
      </button>
    </div>
  );
}
