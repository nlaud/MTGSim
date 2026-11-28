import { useEffect, useState } from 'react';
import { NavLink } from 'react-router-dom';
import { getMuted, setMuted, subscribeMute } from '../sound';
import { SpeakerIcon, SpeakerMutedIcon } from './Icons';

interface TopBarProps {
  /** Receives the slot at the right end of the bar, for the screen's own controls. */
  slotRef?: ((el: HTMLDivElement | null) => void) | undefined;
}

export function TopBar({ slotRef }: TopBarProps) {
  const [muted, setMutedState] = useState(getMuted);

  useEffect(() => {
    return subscribeMute(setMutedState);
  }, []);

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
        <NavLink
          to="/replays"
          className={({ isActive }) => (isActive ? 'nav-link active' : 'nav-link')}
        >
          Replays
        </NavLink>
      </nav>
      <div className="top-bar-slot" ref={slotRef} />
      <button
        type="button"
        className="icon-btn top-bar-mute"
        onClick={() => {
          setMuted(!muted);
        }}
        aria-label={muted ? 'Unmute sounds' : 'Mute sounds'}
        title={muted ? 'Unmute sounds' : 'Mute sounds'}
      >
        {muted ? <SpeakerMutedIcon /> : <SpeakerIcon />}
      </button>
    </header>
  );
}
