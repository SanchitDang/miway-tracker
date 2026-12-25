# Architecture

```text
MiWay static GTFS ----> Route 90 extract ---> static snapshot --+
                                                                +--> domain --> HTTP API --> React app
MiWay realtime feeds -> decoder ------------> live cache -------+
```

## Principles

1. **Never mislead.** Stale, missing and estimated data are labelled as such.
2. **The domain is plain Rust.** It knows nothing about Axum, HTTP or the system clock; the current time is passed in.
3. **Missing data is explicit.** Use `Option`, `Result` and enums, not empty strings or zero.
4. **Keep it small.** Add infrastructure only for a real need.

## Backend layout

```text
backend/
├── src/
│   ├── main.rs      start-up only
│   ├── lib.rs       builds the application
│   ├── config.rs    environment variables
│   ├── error.rs     application errors
│   ├── api/         routes, handlers, response types
│   ├── domain/      calendar, blocks, geometry, progress, ETA, journeys
│   ├── gtfs/        static parsing, realtime decoding
│   └── services/    MiWay client, static store, live cache
└── tests/fixtures/
```

`domain` depends on no other module. Handlers stay thin: read the request, call a service, return a response.

## Frontend layout

```text
frontend/src/
├── App.tsx       page layout and selection
├── components/   shared pieces, such as the header and notices
├── features/     buses, stops and journeys
├── hooks/        polling, the clock and saved places
├── map/          Leaflet map and markers
├── services/     API calls, and storage of saved places
├── types/        API response types
└── utils/        time, freshness and links
```

- Data refreshes 15 seconds after each answer, pauses in the background and catches up on return.
- The app ages positions itself, using the limits sent by the API. A phone that loses its connection therefore marks buses stale and then removes them.
- Every stop can also be reached through a list, so the map is never the only way.
- A small service worker, `public/sw.js`, lets the installed app open without a connection. It keeps only the app's own files, never bus data or map tiles.
- During development, Vite forwards `/api` to the backend. In production, `VITE_API_URL` holds the backend's address.

## Static data

- The full schedule is about 98 MB unzipped, while Route 90 needs about 4,600 stop times. A small extract, `backend/data/route90.json`, is built into the server, so start-up doesn't depend on MiWay.
- The server checks for a new schedule with `ETag` at start-up and every 6 hours, or after 15 minutes if a check fails. It validates new data, then replaces the whole snapshot. If anything fails, it keeps the old one.
- A new schedule that doesn't cover today yet is not used until it does, or until the current one runs out.
- An unknown Route 90 trip in the live feed triggers an early check, with a minimum interval between checks.

## Live data

- MiWay publishes about every 15 seconds. Responses are cached for about 10 seconds, and simultaneous requests share one download.
- Data is fetched on demand, with no permanent polling loop.
- Recent positions are kept in memory to detect movement. Losing them on a restart is acceptable.

Starting freshness limits, set by `LIVE_MAX_AGE_SECONDS` and `STALE_MAX_AGE_SECONDS`:

| Age of report | Treatment |
|---|---|
| Up to 90 seconds | Live |
| 90 seconds to 5 minutes | Stale, and labelled |
| Over 5 minutes | Hidden |

## ETA

Use the first source that can be trusted:

1. A fresh TripUpdates prediction.
2. The bus's place along the trip's own shape, assuming that the rest of the way takes as long as scheduled.
3. If the bus is still on its previous trip, its estimated arrival at Meadowvale. It leaves on time if it can, and otherwise runs late by the difference.
4. The scheduled time, with no estimate.

Where the bus is decides whether it has passed a stop, even if a prediction says otherwise. Every estimate is sent with its source and shown beside the scheduled time.

Recent speed is not used. In a recording of 223 trips across the fleet, for stops 10 to 25 minutes away, the scheduled pace was typically wrong by 86 seconds, MiWay's predictions by 100, and recent speed by 238, because speed misleads whenever a bus waits at a light.

## API

| Endpoint | Purpose |
|---|---|
| `GET /api/health/live` | The process is running. Used by Render |
| `GET /api/health` | Schedule and feed health; 503 on a real fault. Live feeds count only while buses are scheduled to run. Used by the uptime monitor |
| `GET /api/v1/routes/90` | Branches, shapes and stops |
| `GET /api/v1/routes/90/vehicles` | Live buses with freshness |
| `GET /api/v1/stops/{id}/departures?date=&limit=` | Departures for the rest of today, or the whole of `date`, with predictions and the matching bus |
| `GET /api/v1/journeys?from=4531&to=2208,2281` | Journeys between sets of stops |
| `GET /api/v1/trips/{id}` | Stop times for today or the next date it runs, and the same bus's trips before and after |

- Health is split so that a MiWay outage raises an alert without Render restarting a working server. Having no buses in service is not a fault.
- Times are ISO 8601 with a UTC offset.
- Departures always return 200 for a known stop. `serviceStatus` explains an empty list, and `nextServiceDate` gives the next later date with a departure from that stop, if known:

| `serviceStatus` | Meaning |
|---|---|
| `scheduled` | There are departures |
| `ended` | Today's last bus has left |
| `no_service` | Nothing is scheduled from this stop on that date |
| `unknown` | The date is outside the published schedule |

- Each departure has a `status`:

| `status` | Meaning |
|---|---|
| `scheduled` | Only the schedule is known |
| `predicted` | `predictedDeparture` holds an estimate, and `estimateSource` says where it is from: `miway`, `position` or `previous_trip` |
| `due` | Expected at any moment, or just leaving |
| `departed` | Already left. Listed only when a `date` was given |
| `canceled` | The trip is cancelled or will skip this stop |

- A journey has one ride, or two that meet at Meadowvale. `transfer` is `none`, `stay_onboard` or `change_buses`. `stay_onboard` appears only when the [block rules](DOMAIN.md#same-bus-transfers) confirm it.
- A change of buses allows at least two minutes, using live times. A journey is left out if a later one arrives just as early, unless that would mean changing buses instead of staying onboard.
- A late bus stays listed after its scheduled time while a prediction supports it, for up to an hour.
- The vehicles endpoint returns 503 `LIVE_UNAVAILABLE` when there is no recent live data. An empty list means that the feed works but no bus is reporting.
- Errors share one format:

```json
{ "error": { "code": "FEED_TIMEOUT", "message": "MiWay did not respond in time.", "retryable": true } }
```

## Branches and deployment

```text
work --> dev --> pull request --> main --> Render (backend)
                                      \-> Vercel (frontend)
```

| Branch | Purpose | Deploys to production |
|---|---|---|
| `dev` | All development | No |
| `main` | Released code only | Yes, automatically |

- **Checks:** GitHub Actions runs formatting, linting, tests, builds and a secret scan on pushes to `dev` and on pull requests to `main`. `main` accepts only pull requests whose checks pass.
- **Backend:** Render watches `main` and builds `backend/Dockerfile`, a multi-stage build that ships only the compiled server and the Route 90 data. `/api/health/live` must respond before the new version takes traffic.
- **Frontend:** Vercel watches `main` with `frontend/` as its root directory and builds the Vite app. It needs no Docker image.
- **Scope:** each host deploys only when its own part of the repository changes.
- **Secrets:** the hosts' own GitHub integrations do the deploying, so no deploy tokens are stored in this repository or its workflows.
- **Compatibility:** the two hosts finish at different times, so an API change must keep working with the previous frontend.
- **Rollback:** redeploy the previous version from the host's dashboard, then revert the change through `dev`.

The [deployment guide](DEPLOYMENT.md) has the steps. [PHASES.md](PHASES.md) shows which are done.

## Privacy and security

- Saved places live only in the browser. The API receives stop IDs, never labels such as "Home", and query strings are not logged.
- No secrets are needed today. Any future secret belongs in the host's environment settings.
- The app talks to the backend directly, not through Vercel, so one host fewer sees the stop IDs.
- `frontend/vercel.json` sets a content security policy: scripts only from the app itself, and connections only to Render and the map.
- CORS allows only configured origins, and no public endpoint can force a schedule download.
