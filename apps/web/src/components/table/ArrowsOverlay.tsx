import { useEffect, useState } from 'react';
import type { Group } from '../../generated/Group';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';

interface ArrowsOverlayProps {
  hoveredGroupId: GroupId | null;
  stack: (GroupView | Group)[];
}

interface Point {
  x: number;
  y: number;
}

interface ArrowLine {
  from: Point;
  to: Point;
  color: 'blue' | 'red';
}

export function ArrowsOverlay({ hoveredGroupId, stack }: ArrowsOverlayProps) {
  const [arrows, setArrows] = useState<ArrowLine[]>([]);

  useEffect(() => {
    if (hoveredGroupId === null) {
      return;
    }

    const item = stack.find((g) => g.id === hoveredGroupId);
    if (!item) {
      return;
    }

    let outlinedEls: HTMLElement[] = [];
    const frameId = requestAnimationFrame(() => {
      const stackEl = document.querySelector<HTMLElement>(
        `[data-stack-group-id="${hoveredGroupId.toString()}"]`,
      );
      if (!stackEl) {
        return;
      }

      const stackRect = stackEl.getBoundingClientRect();
      const stackCenter: Point = {
        x: stackRect.left + stackRect.width / 2,
        y: stackRect.top + stackRect.height / 2,
      };

      const newArrows: ArrowLine[] = [];
      outlinedEls = [];

      // Target arrows (red): from stack entry to each target
      if (item.state.targets.length > 0) {
        for (const target of item.state.targets) {
          let targetEl: HTMLElement | null = null;
          if (target.kind === 'object') {
            targetEl = document.querySelector<HTMLElement>(
              `.bf-tile[data-group-id="${target.value.toString()}"]`,
            );
          } else {
            targetEl = document.querySelector<HTMLElement>(
              `.seat[data-seat="${target.value.toString()}"] .who`,
            );
          }

          if (targetEl) {
            targetEl.classList.add('stack-target-outline');
            outlinedEls.push(targetEl);
            const tRect = targetEl.getBoundingClientRect();
            newArrows.push({
              from: stackCenter,
              to: {
                x: tRect.left + tRect.width / 2,
                y: tRect.top + tRect.height / 2,
              },
              color: 'red',
            });
          }
        }
      }

      // Source arrow (blue): from source permanent on battlefield (if still there) to stack entry
      if (item.state.kind?.kind === 'card') {
        const cardId = item.state.kind.value;
        const sourceEl = document.querySelector<HTMLElement>(
          `.bf-tile[data-card-id="${CSS.escape(cardId)}"]`,
        );
        if (sourceEl) {
          sourceEl.classList.add('stack-source-outline');
          outlinedEls.push(sourceEl);
          const sRect = sourceEl.getBoundingClientRect();
          newArrows.push({
            from: {
              x: sRect.left + sRect.width / 2,
              y: sRect.top + sRect.height / 2,
            },
            to: stackCenter,
            color: 'blue',
          });
        }
      }

      setArrows(newArrows);
    });

    return () => {
      cancelAnimationFrame(frameId);
      for (const el of outlinedEls) {
        el.classList.remove('stack-source-outline', 'stack-target-outline');
      }
    };
  }, [hoveredGroupId, stack]);

  if (hoveredGroupId === null || arrows.length === 0) {
    return null;
  }

  return (
    <svg
      className="table-arrows-overlay"
      style={{
        position: 'fixed',
        inset: 0,
        width: '100vw',
        height: '100vh',
        pointerEvents: 'none',
        zIndex: 999,
      }}
    >
      <defs>
        <marker
          id="arrow-head-blue"
          markerWidth="8"
          markerHeight="8"
          refX="6"
          refY="3.5"
          orient="auto"
        >
          <polygon points="0 0, 8 3.5, 0 7" fill="#3b82f6" />
        </marker>
        <marker
          id="arrow-head-red"
          markerWidth="8"
          markerHeight="8"
          refX="6"
          refY="3.5"
          orient="auto"
        >
          <polygon points="0 0, 8 3.5, 0 7" fill="#ef4444" />
        </marker>
      </defs>
      {arrows.map((a, idx) => (
        <line
          key={idx}
          x1={a.from.x}
          y1={a.from.y}
          x2={a.to.x}
          y2={a.to.y}
          stroke={a.color === 'blue' ? '#3b82f6' : '#ef4444'}
          strokeWidth="3"
          strokeDasharray={a.color === 'blue' ? '6 4' : undefined}
          markerEnd={a.color === 'blue' ? 'url(#arrow-head-blue)' : 'url(#arrow-head-red)'}
        />
      ))}
    </svg>
  );
}
