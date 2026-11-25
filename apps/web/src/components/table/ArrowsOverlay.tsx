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
  isSource?: boolean | undefined;
}

export function ArrowsOverlay({ hoveredGroupId, stack }: ArrowsOverlayProps) {
  const [arrows, setArrows] = useState<ArrowLine[]>([]);
  // A lane that scrolls moves its tiles, so the arrows are measured again after a scroll.
  const [scrolled, setScrolled] = useState(0);

  useEffect(() => {
    if (hoveredGroupId === null) {
      return undefined;
    }
    const onScroll = () => {
      setScrolled((n) => n + 1);
    };
    window.addEventListener('scroll', onScroll, { capture: true, passive: true });
    return () => {
      window.removeEventListener('scroll', onScroll, { capture: true });
    };
  }, [hoveredGroupId]);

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

      // Source arrow: if item is an ability on stack, draw accent arrow from source permanent
      if (item.state.kind?.kind === 'ability') {
        const sourceGroupId = item.state.kind.value.sourceGroupId;
        const sourceEl = document.querySelector<HTMLElement>(
          `.bf-tile[data-group-id="${sourceGroupId.toString()}"]`,
        );
        if (sourceEl) {
          sourceEl.classList.add('stack-source-outline');
          outlinedEls.push(sourceEl);
          const sRect = sourceEl.getBoundingClientRect();
          const sourceCenter = { x: sRect.left + sRect.width / 2, y: sRect.top + sRect.height / 2 };
          const stackMiddle = { x: stackRect.left, y: stackRect.top + stackRect.height / 2 };
          newArrows.push({
            from: edgePoint(sRect, stackMiddle),
            to: edgePoint(stackRect, sourceCenter),
            isSource: true,
          });
        }
      }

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
        el.classList.remove('stack-source-outline');
      }
    };
  }, [hoveredGroupId, stack, scrolled]);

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
        <marker
          id="arrow-head-accent"
          markerWidth="8"
          markerHeight="8"
          refX="6"
          refY="3.5"
          orient="auto"
        >
          <polygon points="0 0, 8 3.5, 0 7" style={{ fill: 'var(--t-accent)' }} />
        </marker>
      </defs>
      {arrows.map((a, idx) => (
        <line
          key={idx}
          className={a.isSource ? 'table-arrow-line arrow-source' : 'table-arrow-line'}
          x1={a.from.x}
          y1={a.from.y}
          x2={a.to.x}
          y2={a.to.y}
          style={{ stroke: a.isSource ? 'var(--t-accent)' : 'var(--t-danger)' }}
          strokeWidth="3"
          markerEnd={a.isSource ? 'url(#arrow-head-accent)' : 'url(#arrow-head-target)'}
        />
      ))}
    </svg>
  );
}
