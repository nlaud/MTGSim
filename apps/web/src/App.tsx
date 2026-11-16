import { useEffect, useState } from 'react';
import { fetchEngineVersion } from './api';
import './app.css';

type VersionState =
  { status: 'loading' } | { status: 'loaded'; version: string } | { status: 'error' };

export function App() {
  const [versionState, setVersionState] = useState<VersionState>({ status: 'loading' });

  useEffect(() => {
    let ignore = false;

    fetchEngineVersion()
      .then((version) => {
        if (!ignore) {
          setVersionState({ status: 'loaded', version });
        }
      })
      .catch(() => {
        if (!ignore) {
          setVersionState({ status: 'error' });
        }
      });

    return () => {
      ignore = true;
    };
  }, []);

  return (
    <div className="app-shell">
      <header className="top-bar">MTGSim</header>
      <main className="main-content">No game in progress</main>
      <footer className="footer" role="status">
        {versionState.status === 'loading' && 'Engine ...'}
        {versionState.status === 'loaded' && (
          <>
            Engine <span className="version-accent">{versionState.version}</span>
          </>
        )}
        {versionState.status === 'error' && (
          <span className="error-danger">Cannot reach the server</span>
        )}
      </footer>
    </div>
  );
}
