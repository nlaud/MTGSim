import { NavLink } from 'react-router-dom';

export function TopBar() {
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
    </header>
  );
}
