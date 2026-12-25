import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

export default defineConfig({
  plugins: [react()],
  server: {
    // The browser talks only to Vite, so a phone on the same Wi-Fi works too.
    proxy: { '/api': 'http://localhost:8787' },
  },
  test: {
    environment: 'jsdom',
    // A fixed zone, different from Toronto, catches code that uses local time.
    env: { TZ: 'Asia/Tokyo' },
    restoreMocks: true,
    unstubGlobals: true,
  },
});
