import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import type { GroupId } from '../../generated/GroupId';
import { center, edgePoint } from './arrowGeometry';
import type { Point } from './arrowGeometry';
import type { CombatLink } from './combatLinks';

interface DrawnArrow {
  key: string;
  role: CombatLink['role'];
  pending: boolean;
}

interface Ends {
  from: Point;
  to: Point;
}

function tileFace(id: GroupId, part?: string): Element | null {
  const tile = `.bf-tile[data-group-id="${id.toString()}"]`;
  if (part !== undefined) {
    return document.querySelector(`${tile}[data-part-key="${part}"] .face`);
  }
  return (
    document.querySelector(`${tile}:not([data-part]) .face`) ??
    document.querySelector(`${tile} .face`)
  );
}

function element(to: CombatLink['to']): Element | null {
  if (to.kind === 'group') return tileFace(to.id, to.part);
  const seat = document.querySelector(`.seat[data-seat="${to.seat.toString()}"]`);
  return (
    seat?.querySelector('.seat-header') ??
    seat?.querySelector('.who .life') ??
    seat?.querySelector('.who') ??
    null
  );
}

function aimEnd(from: DOMRect, pointer: Point, role: CombatLink['role']): Point | null {
  const under = document.elementFromPoint(pointer.x, pointer.y);
  const header = under?.closest('.seat-header.target-legal, .who.target-legal');
  const onto =
    role === 'block'
      ? under?.closest('.bf-tile.attacking')?.querySelector('.face')
      : (header?.querySelector('.life') ?? header);
  if (onto) {
    const b = onto.getBoundingClientRect();
    return edgePoint(b, center(from));
  }
  const inside =
    pointer.x >= from.left &&
    pointer.x <= from.right &&
    pointer.y >= from.top &&
    pointer.y <= from.bottom;
  return inside ? null : pointer;
}

function useImperativeLineEnds() {
  const ends = useRef(new Map<string, Ends>());
  const lines = useRef(new Map<string, SVGLineElement>());

  const place = useCallback(() => {
    for (const [key, line] of lines.current) {
      const at = ends.current.get(key);
      if (!at) continue;
      line.setAttribute('x1', at.from.x.toString());
      line.setAttribute('y1', at.from.y.toString());
      line.setAttribute('x2', at.to.x.toString());
      line.setAttribute('y2', at.to.y.toString());
    }
  }, []);

  useLayoutEffect(place);

  const setEnds = useCallback(
    (next: Map<string, Ends>) => {
      ends.current = next;
      place();
    },
    [place],
  );

  const lineRef = useCallback(
    (key: string) => (line: SVGLineElement | null) => {
      if (line) lines.current.set(key, line);
      else lines.current.delete(key);
    },
    [],
  );

  return { setEnds, lineRef };
}

interface CombatArrowsProps {
  links: CombatLink[];
  aimFrom?: GroupId | null | undefined;
  aimRole?: CombatLink['role'] | undefined;
}

export function CombatArrows({ links, aimFrom = null, aimRole = 'block' }: CombatArrowsProps) {
  const [arrows, setArrows] = useState<DrawnArrow[]>([]);
  const { setEnds, lineRef } = useImperativeLineEnds();

  useEffect(() => {
    if (links.length === 0 && aimFrom === null) {
      return undefined;
    }
    let pointer: Point | null = null;
    const onMove = (e: PointerEvent) => {
      pointer = { x: e.clientX, y: e.clientY };
    };
    if (aimFrom !== null) window.addEventListener('pointermove', onMove);
    let frame = 0;
    const measure = () => {
      const next: DrawnArrow[] = [];
      const at = new Map<string, Ends>();
      links.forEach((link, i) => {
        const fromEl = tileFace(link.from, link.fromPart);
        const toEl = element(link.to);
        if (!fromEl || !toEl) return;
        const a = fromEl.getBoundingClientRect();
        const b = toEl.getBoundingClientRect();
        const key = `${i.toString()}-${link.from.toString()}`;
        next.push({ key, role: link.role, pending: link.pending });
        at.set(key, { from: edgePoint(a, center(b), 2), to: edgePoint(b, center(a)) });
      });
      const aimEl = aimFrom === null ? null : tileFace(aimFrom);
      if (aimEl && pointer) {
        const a = aimEl.getBoundingClientRect();
        const end = aimEnd(a, pointer, aimRole);
        if (end) {
          next.push({ key: 'aim', role: aimRole, pending: true });
          at.set('aim', { from: edgePoint(a, end, 2), to: end });
        }
      }
      setEnds(at);
      setArrows((prev) => (JSON.stringify(prev) === JSON.stringify(next) ? prev : next));
      frame = requestAnimationFrame(measure);
    };
    frame = requestAnimationFrame(measure);
    return () => {
      cancelAnimationFrame(frame);
      window.removeEventListener('pointermove', onMove);
    };
  }, [links, aimFrom, aimRole, setEnds]);

  if ((links.length === 0 && aimFrom === null) || arrows.length === 0) {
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
          ref={lineRef(a.key)}
          className={`combat-arrow ${a.role}`}
          strokeDasharray={a.pending ? '6 5' : undefined}
          markerEnd={`url(#combat-head-${a.role})`}
        />
      ))}
    </svg>
  );
}
