import { useState } from 'react';
import type { Group } from '../../generated/Group';
import type { GroupView } from '../../generated/GroupView';
import type { Layer } from '../../generated/Layer';
import type { LayerTraceStep } from '../../generated/LayerTraceStep';
import { CardImage } from '../CardImage';
import { TableDialog } from './TableDialog';
import { useSpaceConfirms } from './useSpaceConfirms';

interface WhyInspectorDialogProps {
  group: GroupView | Group;
  cardName: string;
  /** The art the permanent shows: its own, or that of what it copies. */
  artUrl?: string | null;
  onClose: () => void;
}

type FilterCategory = 'all' | 'pt' | 'type' | 'color' | 'ability' | 'control';

const LAYER_LABELS: Record<Layer, string> = {
  copy: 'Layer 1 (Copy)',
  control: 'Layer 2 (Control)',
  text: 'Layer 3 (Text)',
  type: 'Layer 4 (Type)',
  color: 'Layer 5 (Color)',
  ability: 'Layer 6 (Ability)',
  pt7aCda: 'Layer 7a (CDA)',
  pt7bSet: 'Layer 7b (Set P/T)',
  pt7cModify: 'Layer 7c (Modify P/T)',
  pt7dSwitch: 'Layer 7d (Switch P/T)',
  rules: 'Rules',
};

function layerLabel(step: LayerTraceStep): string {
  return step.characteristic === 'base' ? 'Printed' : LAYER_LABELS[step.layer];
}

/** How long the step lasts and, for a permanent's own effect, where it comes from. */
function durationLabel(step: LayerTraceStep): string {
  const source = step.sourceName ?? 'its source';
  switch (step.duration) {
    case 'untilEndOfTurn':
      return 'Until end of turn';
    case 'untilYourNextTurn':
      return 'Until your next turn';
    case 'whileSourceOnBattlefield':
      return `While ${source} is on the battlefield`;
    case 'untilSourceLeaves':
      return `Until ${source} leaves the battlefield`;
    case 'indefinite':
      return 'Indefinitely';
    default:
      return step.characteristic.toLowerCase().includes('counter') ? 'While the counters stay' : '';
  }
}

function matchesCategory(step: LayerTraceStep, category: FilterCategory): boolean {
  if (category === 'all') return true;
  const l = step.layer;
  const c = step.characteristic.toLowerCase();
  switch (category) {
    case 'pt':
      return (
        l === 'copy' ||
        l === 'pt7aCda' ||
        l === 'pt7bSet' ||
        l === 'pt7cModify' ||
        l === 'pt7dSwitch' ||
        c.includes('base') ||
        c.includes('counter') ||
        c.includes('power') ||
        c.includes('toughness')
      );
    case 'type':
      return l === 'type' || c.includes('type');
    case 'color':
      return l === 'color' || c.includes('color');
    case 'ability':
      return l === 'ability' || c.includes('ability') || c.includes('keyword');
    case 'control':
      return l === 'control' || c.includes('control') || c.includes('seat');
    default:
      return true;
  }
}

export function WhyInspectorDialog({
  group,
  cardName,
  artUrl = null,
  onClose,
}: WhyInspectorDialogProps) {
  const [category, setCategory] = useState<FilterCategory>('all');
  useSpaceConfirms();

  const trace: LayerTraceStep[] =
    'trace' in group.state && Array.isArray(group.state.trace) ? group.state.trace : [];
  const filteredSteps = trace.filter((step) => matchesCategory(step, category));

  const effectivePower = 'effectivePower' in group.state ? group.state.effectivePower : null;
  const effectiveToughness =
    'effectiveToughness' in group.state ? group.state.effectiveToughness : null;
  const effectiveKeywords =
    'effectiveKeywords' in group.state && Array.isArray(group.state.effectiveKeywords)
      ? group.state.effectiveKeywords
      : [];

  const ptText =
    effectivePower !== null && effectiveToughness !== null
      ? `${effectivePower.toString()}/${effectiveToughness.toString()}`
      : null;

  const stepCount = trace.length;
  const stepsLabel = `${stepCount.toString()} step${stepCount === 1 ? '' : 's'} recorded`;

  return (
    <TableDialog
      title={`Characteristics Trace: ${cardName}`}
      subtitle={`Rule 613 layer evaluation trace (${stepsLabel})`}
      className="why-inspector-dialog"
      onCancel={onClose}
    >
      <div className="why-inspector-body">
        <div className="why-summary-row">
          {artUrl && (
            <div className="why-art">
              <CardImage src={artUrl} alt={cardName} priority />
            </div>
          )}
          <div className="why-summary-item">
            <span className="summary-lbl">Controller:</span>
            <b>Seat {(group.state.controller + 1).toString()}</b>
          </div>
          {ptText && (
            <div className="why-summary-item">
              <span className="summary-lbl">P/T:</span>
              <b>{ptText}</b>
            </div>
          )}
          {effectiveKeywords.length > 0 && (
            <div className="why-summary-item">
              <span className="summary-lbl">Keywords:</span>
              <span>{effectiveKeywords.join(', ')}</span>
            </div>
          )}
        </div>

        <div className="why-filter-tabs" role="tablist" aria-label="Filter characteristics trace">
          <button
            type="button"
            role="tab"
            aria-selected={category === 'all'}
            className={`tab-btn ${category === 'all' ? 'active' : ''}`}
            onClick={() => {
              setCategory('all');
            }}
          >
            All
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={category === 'pt'}
            className={`tab-btn ${category === 'pt' ? 'active' : ''}`}
            onClick={() => {
              setCategory('pt');
            }}
          >
            Power &amp; Toughness
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={category === 'type'}
            className={`tab-btn ${category === 'type' ? 'active' : ''}`}
            onClick={() => {
              setCategory('type');
            }}
          >
            Types
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={category === 'color'}
            className={`tab-btn ${category === 'color' ? 'active' : ''}`}
            onClick={() => {
              setCategory('color');
            }}
          >
            Colors
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={category === 'ability'}
            className={`tab-btn ${category === 'ability' ? 'active' : ''}`}
            onClick={() => {
              setCategory('ability');
            }}
          >
            Abilities
          </button>
          <button
            type="button"
            role="tab"
            aria-selected={category === 'control'}
            className={`tab-btn ${category === 'control' ? 'active' : ''}`}
            onClick={() => {
              setCategory('control');
            }}
          >
            Controller
          </button>
        </div>

        {filteredSteps.length === 0 ? (
          <div className="why-empty">No trace steps for this category.</div>
        ) : (
          <table className="why-trace-table" aria-label="Layer trace steps">
            <thead>
              <tr>
                <th>Layer</th>
                <th>Source</th>
                <th>Characteristic</th>
                <th>Lasts</th>
                <th>Value After Effect</th>
              </tr>
            </thead>
            <tbody>
              {filteredSteps.map((step, idx) => (
                <tr key={`${step.layer}-${idx.toString()}`}>
                  <td className="col-layer">
                    <span className="layer-pill">{layerLabel(step)}</span>
                  </td>
                  <td className="col-source">{step.sourceName ?? 'Base'}</td>
                  <td className="col-char">{step.characteristic}</td>
                  <td className="col-duration">{durationLabel(step)}</td>
                  <td className="col-val">
                    <b>{step.valueAfter}</b>
                  </td>
                </tr>
              ))}
            </tbody>
          </table>
        )}

        <div className="modal-foot">
          <span className="modal-hint" role="status" />
          <span className="table-dialog-buttons">
            <button
              type="button"
              className="btn2 pri"
              data-space-primary="true"
              data-sound="confirm"
              onClick={onClose}
              aria-label="Close inspector"
            >
              Close
              <kbd>Space</kbd>
            </button>
          </span>
        </div>
      </div>
    </TableDialog>
  );
}
