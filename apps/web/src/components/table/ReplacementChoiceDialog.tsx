import { useState } from 'react';
import type { ReplacementOption } from '../../generated/ReplacementOption';
import { TableDialog } from './TableDialog';
import { useSpaceConfirms } from './useSpaceConfirms';

interface ReplacementChoiceDialogProps {
  options: ReplacementOption[];
  onChoose: (optionIndex: number) => void;
}

export function ReplacementChoiceDialog({ options, onChoose }: ReplacementChoiceDialogProps) {
  const [selectedIndex, setSelectedIndex] = useState(0);

  const handleConfirm = () => {
    if (selectedIndex >= 0 && selectedIndex < options.length) {
      onChoose(selectedIndex);
    }
  };

  useSpaceConfirms();

  return (
    <TableDialog
      title="Choose Replacement Effect"
      subtitle="Multiple replacement effects apply to this event. Choose which one to apply first."
    >
      <div className="replacement-choice-body">
        <div className="replacement-option-list" role="radiogroup" aria-label="Replacement options">
          {options.map((opt, idx) => {
            const isSelected = selectedIndex === idx;
            return (
              <div
                key={opt.effectId.toString()}
                className={`replacement-option-card ${isSelected ? 'selected' : ''}`}
                onClick={() => {
                  setSelectedIndex(idx);
                }}
                onDoubleClick={() => {
                  onChoose(idx);
                }}
                role="radio"
                aria-checked={isSelected}
                tabIndex={0}
                onKeyDown={(e) => {
                  if (e.key === 'Enter') {
                    onChoose(idx);
                  } else if (e.key === 'ArrowDown') {
                    e.preventDefault();
                    setSelectedIndex((prev) => Math.min(options.length - 1, prev + 1));
                  } else if (e.key === 'ArrowUp') {
                    e.preventDefault();
                    setSelectedIndex((prev) => Math.max(0, prev - 1));
                  }
                }}
              >
                <div className="replacement-card-head">
                  <span className="replacement-radio">{isSelected ? '◉' : '○'}</span>
                  <span className="replacement-source-name">{opt.sourceName}</span>
                </div>
                <div className="replacement-card-desc">{opt.description}</div>
              </div>
            );
          })}
        </div>

        <div className="replacement-dialog-actions">
          <button
            type="button"
            className="btn btn-primary"
            data-space-primary="true"
            onClick={handleConfirm}
            aria-label="Apply chosen replacement effect"
          >
            Apply Choice (Space)
          </button>
        </div>
      </div>
    </TableDialog>
  );
}
