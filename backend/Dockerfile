# Build stage: has the full Rust toolchain and is not shipped.
# Keep the version in step with rust-toolchain.toml.
FROM rust:1.100.1-slim-bookworm AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY data ./data
RUN cargo build --release --locked --bin miway-backend

# Runtime stage: no shell or package manager, and not run as root.
FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /app/target/release/miway-backend /miway-backend
EXPOSE 8787
ENTRYPOINT ["/miway-backend"]
