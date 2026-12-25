# Phases and progress

This is the project's record of what is decided, done and next. Tick an item only when it is on `dev` and its checks pass. When a decision changes, update the table here and the relevant document in the same commit.

**Current phase:** 7, Release

## Decisions

| Topic | Decision | Reason |
|---|---|---|
| Name | `whereismybus`, renamed from `miway-tracker` | Support for other routes is planned |
| Repository | One public monorepo, separate `backend/` and `frontend/` | Independent builds and deployments |
| Branches | Develop on `dev`; merge to `main` only to release | `main` always matches production |
| Deployment | A merge to `main` deploys automatically through the Render and Vercel GitHub integrations | No deploy tokens to store or leak |
| Checks | GitHub Actions on `dev` and on pull requests to `main` | Broken code does not reach production |
| Backend packaging | Multi-stage Docker image | The same build runs locally and on Render |
| Rust version | 1.100.1 in `rust-toolchain.toml` and the Dockerfile | The newest version with an official Docker image when chosen. Update both together |
| Schedule data | A Route 90 extract is built into the server, which checks MiWay for a newer schedule every 6 hours | Start-up works even if MiWay is down |
| Backend host | Render free tier | Runs a normal long-lived Axum server, so caches and recent bus positions stay in memory |
| Frontend host | Vercel | Suits a static Vite app |
| Backend fallback | Vercel Rust runtime | Still in beta, so not the first choice. Keep host-specific code out of the core |
| Keep-awake | External uptime monitor (UptimeRobot) calling `/api/health` every 5 or 10 minutes | Render sleeps after 15 idle minutes. A monitor needs no extra code and can send alerts |
| Main ETA source | MiWay TripUpdates | Official per-stop predictions |
| Frontend data loading | A small polling hook, with no data library | Two kinds of request need only pausing, retrying and refreshing |
| Has a bus left? | Compare the prediction with the bus's own last report, with a one-minute margin | Recordings showed that comparing with the clock drops buses that are still at the stop |
| ETA fallback | The bus's place on its route at the scheduled pace, then its previous trip, then schedule only | In a recording of 223 trips this beat every formula that used recent speed |
| Bus position on the route | Keep every possible place until later reports leave one | The route doubles back beside itself, so the nearest point can be wrong |
| Saved places | `localStorage`, behind one storage module | Stays on the device. A database can replace it later |
| Offline use | The app's own files only, never bus data | Old positions must not pass for live ones |
| Bus changes | Shown and labelled "Change buses" | "Stay onboard" is only for confirmed same-bus trips |
| Database | None for now | No current need |

## Phase 1: Investigation and architecture

- [x] Review the existing Node.js app
- [x] Check the domain rules against MiWay's real feeds
- [x] Choose the architecture and hosting
- [x] Write the project documents
- [x] Create the repository
- [x] Create the `dev` branch and document the release flow

## Phase 2: Backend foundation

- [x] Install the Rust toolchain
- [x] Create the Axum project with configuration, logging and error types
- [x] Add `/api/health/live`
- [x] Add the backend Dockerfile
- [x] Add GitHub Actions checks: format, lint, test, build and secret scan
- [x] Protect `main`: pull requests only, with passing checks

## Phase 3: Static schedule

- [x] Parse GTFS and extract Route 90, streaming `stop_times.txt`
- [x] Generate the small Route 90 data file shipped with the backend
- [x] Service calendar, including exceptions and the next service date
- [x] Service times across midnight and daylight saving changes
- [x] Route, stop, departure and trip endpoints
- [x] Refresh the schedule with `ETag` and validate it before swapping

## Phase 4: Live vehicles

- [x] Decode VehiclePositions and TripUpdates with Prost
- [x] Shared live cache, with one upstream request at a time
- [x] Check for a new schedule early when a live trip is unknown
- [x] Match vehicles to trips, tolerating unknown trips and missing fields
- [x] Freshness, and moving, stopped or unknown status
- [x] Vehicles endpoint and full `/api/health`
- [x] Compare results with the Node.js app

## Phase 5: Frontend

- [x] Vite, React and TypeScript project, carrying over the working UI
- [x] Map with route lines, stops, buses and legend
- [x] Bus and stop details, departures and navigation links
- [x] Loading, empty, stale, no-service and error states
- [x] Add frontend checks to GitHub Actions

## Phase 6: Journeys and ETAs

- [x] Same-bus pairing by `block_id`, and neighbouring trips in the trip endpoint
- [x] Journeys between saved places, including "Change buses"
- [x] Match stops and buses to route shapes in order
- [x] ETA from TripUpdates, with distance and schedule fallbacks
- [x] Early, late and already-passed handling, using the bus's progress along its route
- [x] Journey cards, first-launch setup and favourites
- [x] Highlight saved stops on the map

## Phase 7: Release

- [x] PWA support and Add to Home Screen
- [x] Hosting settings in the repository, and a [deployment guide](DEPLOYMENT.md)
- [x] Connect Render and Vercel to `main`, each limited to its own folder
- [x] First release, checked on the real addresses: live data, saved stops and opening offline
- [x] Confirm that a merge into `main` deploys the frontend automatically
- [ ] Confirm the same for the backend, with its next change
- [x] Check the installed app on a real iPhone
- [ ] Test a rollback
- [x] Set up the uptime monitor
- [x] Confirm that its alerts arrive
- [ ] Check ETA accuracy against real buses on a weekday

## Open items

- [x] Confirm MiWay's data licence terms. Free to use, change and share for any lawful purpose, if everyone who receives the data gets a link to the terms. No City logos or implied endorsement
- [x] Confirm the uptime monitor's free limits. UptimeRobot checks every 5 minutes at most, with 50 monitors
- [ ] Repeat the ETA comparison on a normal weekday. The recording was from a quiet evening
- [ ] Confirm TripUpdates accuracy, and check the "has the bus left?" rule with several Route 90 buses on a normal weekday
- [ ] Confirm that MiWay's feeds keep updating overnight, now that health checks ignore them outside service hours
- [ ] Choose a licence for this repository
