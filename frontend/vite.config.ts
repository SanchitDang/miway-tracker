import react from '@vitejs/plugin-react';
import { defineConfig } from 'vitest/config';

// Without this address the released app would open but never load a bus, so stop
// the release instead. Vercel sets VERCEL during its builds.
if (process.env.VERCEL && !/^https:\/\/[^/]+$/.test(process.env.VITE_API_URL ?? '')) {
  throw new Error('Set VITE_API_URL to the backend address, such as https://api.example.com');
}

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
