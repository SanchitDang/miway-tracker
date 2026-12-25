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
│   ├── domain/      calendar, blocks, geometry, ETA, journeys
│   ├── gtfs/        static parsing, realtime decoding
│   └── services/    MiWay client, static store, live cache
└── tests/fixtures/
```

`domain` depends on no other module. Handlers stay thin: read the request, call a service, return a response.

## Static data

- The full schedule is about 98 MB unzipped, while Route 90 needs about 4,600 stop times. A small extract ships with each deployment, so start-up doesn't depend on MiWay.
- The server checks for a new schedule with `ETag`. It validates new data, then replaces the whole snapshot. If anything fails, it keeps the old one.
- An unknown Route 90 trip in the live feed triggers an early check, with a minimum interval between checks.

## Live data

- MiWay publishes about every 15 seconds. Responses are cached for about 10 seconds, and simultaneous requests share one download.
- Data is fetched on demand, with no permanent polling loop.
- Recent positions are kept in memory to detect movement. Losing them on a restart is acceptable.

Starting freshness limits, all configurable:

| Age of report | Treatment |
|---|---|
| Up to 90 seconds | Live |
| 90 seconds to 5 minutes | Stale, and labelled |
| Over 5 minutes | Hidden |

## ETA

Use the first source that can be trusted:

1. A fresh TripUpdates prediction.
2. Remaining distance along the trip's own shape, using recent speed, scheduled pace and a slowing allowance.
3. The scheduled time, with no estimate.

If the bus is still on its previous trip, its next departure is the later of the scheduled departure and its estimated arrival at Meadowvale.

## API

| Endpoint | Purpose |
|---|---|
| `GET /api/health/live` | The process is running. Used by Render |
| `GET /api/health` | Schedule and feed health; 503 on a real fault. Used by the uptime monitor |
| `GET /api/v1/routes/90` | Branches, shapes and stops |
| `GET /api/v1/routes/90/vehicles` | Live buses with freshness |
| `GET /api/v1/stops/{id}/departures?date=&limit=` | Scheduled departures, with a live bus if matched |
| `GET /api/v1/journeys?from=4531&to=2208,2281` | Journeys between sets of stops |
| `GET /api/v1/trips/{id}` | Stop times and neighbouring trips in the block |

- Health is split so that a MiWay outage raises an alert without Render restarting a working server. Having no buses in service is not a fault.
- Times are ISO 8601 with a UTC offset.
- A day without service returns 200 with `serviceStatus: "no_service"` and `nextServiceDate`.
- Errors share one format:

```json
{ "error": { "code": "FEED_TIMEOUT", "message": "MiWay did not respond in time.", "retryable": true } }
```

## Privacy and security

- Saved places live only in the browser. The API receives stop IDs, never labels such as "Home", and query strings are not logged.
- No secrets are needed today. Any future secret belongs in the host's environment settings.
- CORS allows only configured origins, and no public endpoint can force a schedule download.
