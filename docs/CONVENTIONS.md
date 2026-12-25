# Conventions

## Rust

- Code passes `cargo fmt --check`, `cargo clippy -- -D warnings` and `cargo test`.
- No `unwrap()` or `expect()` in production paths; return a typed error.
- Use distinct types for IDs, such as `TripId` and `StopId`.
- Comments explain why. Add a short note where a Rust concept first matters, as this is also a learning project.

## TypeScript

- Strict mode, with no `any`.
- API calls go through `services/`, and saved data through one storage module.
- Design for a phone first: readable text and touch targets of at least 44 px.

## Tests

- Tests never call MiWay. Use small fixtures and a mock server.
- Pass the current time in; never read the clock in domain code.
- Every bug fix comes with a test that fails without it.

## Git

- Commit all work to `dev`, or to a short-lived branch merged into `dev`. Never commit directly to `main`.
- To release, open a pull request from `dev` to `main` and merge it once checks pass. Merging deploys to production.
- Use a merge commit for releases, not a squash, so `dev` and `main` keep a shared history.
- Use clear commit messages, such as `feat: add service calendar`.
- Update [PHASES.md](PHASES.md) in the same change that completes an item.

## This repository is public

Never commit:

- Passwords, tokens, keys or real `.env` files
- Anyone's home stop, saved places or regular travel times, including in tests, examples and screenshots
- Local file paths, or logs containing personal data

`.env.example` holds names and safe defaults only. Review `git diff --staged` before each commit. If a secret is ever pushed, revoke it first, because removing it from history isn't enough.
