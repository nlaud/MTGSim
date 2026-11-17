import { BrowserRouter, Route, Routes } from 'react-router-dom';
import { DecksScreen } from './components/DecksScreen';
import { Footer } from './components/Footer';
import { TableScreen } from './components/TableScreen';
import { TopBar } from './components/TopBar';
import { useCardData } from './hooks/useCardData';
import './app.css';

export function App() {
  const cardData = useCardData();

  return (
    <BrowserRouter>
      <div className="app-shell">
        <TopBar />
        <div className="main-content">
          <Routes>
            <Route path="/" element={<TableScreen />} />
            <Route path="/decks" element={<DecksScreen cardData={cardData} />} />
            <Route path="/decks/:slug" element={<DecksScreen cardData={cardData} />} />
          </Routes>
        </div>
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
