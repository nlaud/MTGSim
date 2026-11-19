import { useEffect, useState } from 'react';
import type { GroupId } from '../../generated/GroupId';
import { center, edgePoint } from './arrowGeometry';
import type { Point } from './arrowGeometry';
import type { CombatLink } from './combatLinks';

interface DrawnArrow {
  key: string;
  from: Point;
  to: Point;
  role: CombatLink['role'];
  pending: boolean;
}

function element(to: CombatLink['to'] | { kind: 'group'; id: GroupId }): Element | null {
  if (to.kind === 'group') {
    // A pile with a picked part points from that part.
    const id = to.id.toString();
    return (
      document.querySelector(`.bf-tile[data-group-id="${id}"][data-part] .face`) ??
      document.querySelector(`.bf-tile[data-group-id="${id}"] .face`)
    );
  }
  return document.querySelector(`.seat[data-seat="${to.seat.toString()}"] .who .life`);
}

/**
 * Arrows from each attacker to the player it attacks, and from each blocker to the attacker
 * it blocks. They follow the cards while the cards move.
 */
export function CombatArrows({ links }: { links: CombatLink[] }) {
  const [arrows, setArrows] = useState<DrawnArrow[]>([]);

  useEffect(() => {
    if (links.length === 0) {
      return undefined;
    }
    let frame = 0;
    const measure = () => {
      const next: DrawnArrow[] = [];
      links.forEach((link, i) => {
        const fromEl = element({ kind: 'group', id: link.from });
        const toEl = element(link.to);
        if (!fromEl || !toEl) return;
        const a = fromEl.getBoundingClientRect();
        const b = toEl.getBoundingClientRect();
        next.push({
          key: `${i.toString()}-${link.from.toString()}`,
          from: edgePoint(a, center(b), 2),
          to: edgePoint(b, center(a)),
          role: link.role,
          pending: link.pending,
        });
      });
      setArrows((prev) => (JSON.stringify(prev) === JSON.stringify(next) ? prev : next));
      frame = requestAnimationFrame(measure);
    };
    frame = requestAnimationFrame(measure);
    return () => {
      cancelAnimationFrame(frame);
    };
  }, [links]);

  if (links.length === 0 || arrows.length === 0) {
    return null;
  }

  return (
    <svg className="combat-arrows" aria-hidden="true">
      <defs>
        <marker
          id="combat-head-attack"
          markerWidth="8"
          markerHeight="8"
          refX="6"
          refY="3.5"
          orient="auto"
        >
          <polygon points="0 0, 8 3.5, 0 7" style={{ fill: 'var(--t-danger)' }} />
        </marker>
        <marker
          id="combat-head-block"
          markerWidth="8"
          markerHeight="8"
          refX="6"
          refY="3.5"
          orient="auto"
        >
          <polygon points="0 0, 8 3.5, 0 7" style={{ fill: 'var(--t-accent)' }} />
        </marker>
      </defs>
      {arrows.map((a) => (
        <line
          key={a.key}
          className={`combat-arrow ${a.role}`}
          x1={a.from.x}
          y1={a.from.y}
          x2={a.to.x}
          y2={a.to.y}
          strokeDasharray={a.pending ? '6 5' : undefined}
          markerEnd={`url(#combat-head-${a.role})`}
        />
      ))}
    </svg>
  );
}
