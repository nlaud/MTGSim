import { useEffect, useState } from 'react';
import type { Group } from '../../generated/Group';
import type { GroupId } from '../../generated/GroupId';
import type { GroupView } from '../../generated/GroupView';
import { edgePoint } from './arrowGeometry';
import type { Point } from './arrowGeometry';

interface ArrowsOverlayProps {
  hoveredGroupId: GroupId | null;
  stack: (GroupView | Group)[];
}

interface ArrowLine {
  from: Point;
  to: Point;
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

      const newArrows: ArrowLine[] = [];
      outlinedEls = [];

      // Target arrows: from the stack entry to each target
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
            // The stack sits in the side column, so arrows leave from the middle of the
            // entry's side that faces the battlefield.
            const from = { x: stackRect.left, y: stackRect.top + stackRect.height / 2 };
            newArrows.push({
              from,
              to: edgePoint(tRect, from),
            });
          }
        }
      }

      setArrows(newArrows);
    });

    return () => {
      cancelAnimationFrame(frameId);
      for (const el of outlinedEls) {
        el.classList.remove('stack-target-outline');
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
          id="arrow-head-target"
          markerWidth="8"
          markerHeight="8"
          refX="6"
          refY="3.5"
          orient="auto"
        >
          <polygon points="0 0, 8 3.5, 0 7" style={{ fill: 'var(--t-danger)' }} />
        </marker>
      </defs>
      {arrows.map((a, idx) => (
        <line
          key={idx}
          x1={a.from.x}
          y1={a.from.y}
          x2={a.to.x}
          y2={a.to.y}
          style={{ stroke: 'var(--t-danger)' }}
          strokeWidth="3"
          markerEnd="url(#arrow-head-target)"
        />
      ))}
    </svg>
  );
}
