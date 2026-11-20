import { NavLink } from 'react-router-dom';

interface TopBarProps {
  /** Receives the slot at the right end of the bar, for the screen's own controls. */
  slotRef?: ((el: HTMLDivElement | null) => void) | undefined;
}

export function TopBar({ slotRef }: TopBarProps) {
  return (
    <header className="top-bar">
      <NavLink to="/" className="brand">
        MTGSim
      </NavLink>
      <nav aria-label="Main navigation">
        <NavLink
          to="/"
          className={({ isActive }) => (isActive ? 'nav-link active' : 'nav-link')}
          end
        >
          Table
        </NavLink>
        <NavLink
          to="/decks"
          className={({ isActive }) => (isActive ? 'nav-link active' : 'nav-link')}
        >
          Decks
        </NavLink>
      </nav>
      <div className="top-bar-slot" ref={slotRef} />
    </header>
  );
}
