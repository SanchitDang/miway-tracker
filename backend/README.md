# Backend

The Rust and Axum API. See the [architecture](../docs/ARCHITECTURE.md) for the design and [phases](../docs/PHASES.md) for progress.

## Run locally

Install Rust with [rustup](https://rustup.rs). It picks up the version in `rust-toolchain.toml` automatically.

```bash
cd backend
cargo run
```

Then open http://localhost:8787/api/health/live.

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
