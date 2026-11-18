import { useEffect, useRef } from 'react';

import { groupDigitsInText } from '../cardStackUtils';

interface GameLogPanelProps {
  log: string[];
}

export function GameLogPanel({ log }: GameLogPanelProps) {
  const containerRef = useRef<HTMLDivElement | null>(null);

  useEffect(() => {
    if (containerRef.current) {
      containerRef.current.scrollTop = containerRef.current.scrollHeight;
    }
  }, [log]);

  return (
    <div className="log-panel">
      <h4>Log</h4>
      <div ref={containerRef} className="log" aria-label="Game log">
        {log.length === 0 ? (
          <div className="log-empty">No events yet</div>
        ) : (
          log.map((entry, idx) => (
            <div key={idx} className="log-entry">
              {groupDigitsInText(entry)}
            </div>
          ))
        )}
      </div>
    </div>
  );
}
