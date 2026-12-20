import { useEffect, useState } from 'react';
import { BrowserRouter, Route, Routes } from 'react-router-dom';
import { CardUpdateOverlay } from './components/CardDataBanner';
import { DecksScreen } from './components/DecksScreen';
import { Footer } from './components/Footer';
import { ReplayScreen } from './components/ReplayScreen';
import { TableScreen } from './components/TableScreen';
import { TopBar } from './components/TopBar';
import { TopBarSlotContext } from './components/topBarSlot';
import { useCardData } from './hooks/useCardData';
import { initSoundListeners } from './sound';
import './app.css';

export function App() {
  const cardData = useCardData();
  const [topBarSlot, setTopBarSlot] = useState<HTMLElement | null>(null);

  useEffect(() => {
    return initSoundListeners();
  }, []);

  return (
    <BrowserRouter>
      <div className="app-shell">
        <TopBar slotRef={setTopBarSlot} />
        <TopBarSlotContext.Provider value={topBarSlot}>
          <div className="main-content">
            <Routes>
              <Route path="/" element={<TableScreen />} />
              <Route path="/replays" element={<ReplayScreen />} />
              <Route path="/decks" element={<DecksScreen cardData={cardData} />} />
              <Route path="/decks/:slug" element={<DecksScreen cardData={cardData} />} />
            </Routes>
          </div>
        </TopBarSlotContext.Provider>
        <CardUpdateOverlay cardStatus={cardData.cardStatus} />
        <Footer
          engineVersion={cardData.engineVersion}
          cardStatus={cardData.cardStatus}
          serverError={cardData.serverError}
          isChecking={cardData.isChecking}
          notice={cardData.notice}
          onTriggerUpdate={() => {
            void cardData.startUpdate();
          }}
        />
      </div>
    </BrowserRouter>
  );
}
