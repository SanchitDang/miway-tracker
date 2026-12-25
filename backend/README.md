# Backend

The Rust and Axum API. See the [architecture](../docs/ARCHITECTURE.md) for the design and [phases](../docs/PHASES.md) for progress.

## Run locally

Install Rust with [rustup](https://rustup.rs). It picks up the version in `rust-toolchain.toml` automatically.

```bash
cd backend
cargo run
```

Then try these addresses:

- http://localhost:8787/api/v1/routes/90
- http://localhost:8787/api/v1/stops/2244/departures
- http://localhost:8787/api/v1/stops/2244/departures?date=2026-12-28&limit=5

## Schedule data

`data/route90.json` is built into the server and is generated, so don't edit it by hand. The running server also checks MiWay for a newer schedule. To update the built-in copy before a release:

```bash
cargo run --release --bin extract_schedule
```

## Settings

| Variable | Default | Purpose |
|---|---|---|
| `PORT` | `8787` | Port to listen on |
| `ALLOWED_ORIGINS` | `http://localhost:5173` | Websites allowed to call the API, separated by commas, with no trailing slash |
| `RUST_LOG` | `info` | Log detail |

These are read from the environment. The server does not load `.env` files. An invalid `PORT` or `ALLOWED_ORIGINS` stops it from starting.

## Checks

```bash
cargo fmt --check
cargo clippy --all-targets -- -D warnings
cargo test
```

## Docker

```bash
docker build -t miway-backend .
docker run --rm -p 8787:8787 miway-backend
```
