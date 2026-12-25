# Frontend

The React, TypeScript and Vite app. See the [architecture](../docs/ARCHITECTURE.md) for the design and [phases](../docs/PHASES.md) for progress.

## Run locally

Start the [backend](../backend/README.md) first, then:

```bash
cd frontend
npm install
npm run dev
```

Open http://localhost:5173. To try it on a phone, join the same Wi-Fi and open the "Network" address that Vite prints. The dev server is visible to everyone on that network while it runs.

## Settings

| Variable       | Default | Purpose                                                                                                                          |
| -------------- | ------- | -------------------------------------------------------------------------------------------------------------------------------- |
| `VITE_API_URL` | Empty   | The backend's address in production, with no trailing slash. A Vercel build stops without it. Everyone can see it in the browser |

## Checks

```bash
npm run format:check
npm run lint
npm test
npm run build
```
