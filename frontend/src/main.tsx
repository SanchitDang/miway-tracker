import '@fontsource-variable/overpass/wght.css';
import 'leaflet/dist/leaflet.css';
import './styles.css';

import { StrictMode } from 'react';
import { createRoot } from 'react-dom/client';

import { App } from './App';

// Not during development, where it would serve old files.
if (import.meta.env.PROD && 'serviceWorker' in navigator) {
  // The app works without it, for example in private mode.
  navigator.serviceWorker.register('/sw.js').catch(() => undefined);
}

const root = document.getElementById('root');
if (!root) throw new Error('The page has no #root element');
createRoot(root).render(
  <StrictMode>
    <App />
  </StrictMode>,
);
