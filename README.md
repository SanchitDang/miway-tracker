# Where Is My Bus

A mobile-first live bus tracker, starting with MiWay Route 90 (Terragar-Copenhagen Loop) in Mississauga, Ontario, with a Rust backend and a React frontend.

**[Open the app](https://whereismybus-app.vercel.app)**

> **Status:** released, with arrival estimates still to be checked against real buses on a normal weekday. See [the phases](docs/PHASES.md) for progress.

## Features

- Live map of Route 90 buses, with stale positions clearly marked
- Route lines and stops for both branches
- Upcoming departures based on the actual service calendar
- Journeys across Meadowvale Town Centre that show when you can stay on the same bus
- Arrival estimates, always shown beside the scheduled time
- Saved places, kept only on the device
- Can be added to a phone's Home Screen, where it opens without a connection

## Stack

| Part | Technology | Host |
|---|---|---|
| Backend | Rust, Axum, Tokio, Reqwest, Prost | Render |
| Frontend | React, TypeScript, Vite, Leaflet, OpenStreetMap | Vercel |
| Data | MiWay static GTFS and GTFS-Realtime | None |

There is no database.

## Repository layout

```text
backend/    Rust API
frontend/   React app
docs/       Architecture, domain rules, conventions and progress
```

The two applications build and deploy independently.

## Run locally

You need [Rust](https://rustup.rs) and Node.js 24 or newer. In one terminal:

```bash
cd backend
cargo run
```

In another:

```bash
cd frontend
npm install
npm run dev
```

Then open http://localhost:5173. See the [backend](backend/README.md) and [frontend](frontend/README.md) guides for more.

## Development and releases

Development happens on `dev`, and `main` holds released code. Merging `dev` into `main` deploys the backend to Render and the frontend to Vercel automatically. See the [deployment guide](docs/DEPLOYMENT.md).

## Documentation

- [Phases and progress](docs/PHASES.md)
- [Architecture](docs/ARCHITECTURE.md)
- [Route 90 domain rules](docs/DOMAIN.md)
- [Conventions](docs/CONVENTIONS.md)
- [Deployment](docs/DEPLOYMENT.md)

## Data and disclaimer

Transit data comes from [MiWay's developer downloads](https://www.mississauga.ca/miway-transit/developer-download/), under the City of Mississauga's [terms of use](https://www.mississauga.ca/file/COM/CityOfMississaugaTermsOfUse.pdf). These also apply to anyone who uses the schedule data in this repository. This is an unofficial hobby project, not affiliated with or endorsed by MiWay or the City of Mississauga. Check official sources before relying on a departure.
