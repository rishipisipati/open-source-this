# syntax=docker/dockerfile:1.7
# Seedline API: multi-stage build with cargo-chef dependency caching; distroless, non-root runtime.
# Build context: ./api   (docker build -t seedline-api ./api)

FROM rust:1.97-slim-bookworm AS chef
RUN cargo install cargo-chef --locked --version ^0.1
WORKDIR /app

FROM chef AS planner
COPY . .
RUN cargo chef prepare --recipe-path recipe.json

FROM chef AS builder
COPY --from=planner /app/recipe.json recipe.json
# dependencies only: this layer is cached until Cargo.toml/Cargo.lock change
RUN cargo chef cook --release --recipe-path recipe.json
COPY . .
# compile-checked queries use the committed .sqlx data; no database at build time
ENV SQLX_OFFLINE=true
RUN cargo build --release --locked --bin seedline-api

FROM gcr.io/distroless/cc-debian12:nonroot AS runtime
# Amazon RDS CA bundle for DATABASE_URL=...?sslmode=verify-full&sslrootcert=/etc/ssl/rds/global-bundle.pem
ADD --chmod=644 https://truststore.pki.rds.amazonaws.com/global/global-bundle.pem /etc/ssl/rds/global-bundle.pem
COPY --from=builder /app/target/release/seedline-api /usr/local/bin/seedline-api
USER nonroot:nonroot
ENV BIND_ADDR=0.0.0.0:8080 RUST_LOG=info,sqlx=warn
EXPOSE 8080
HEALTHCHECK --interval=10s --timeout=4s --start-period=60s --retries=5 CMD ["/usr/local/bin/seedline-api", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/seedline-api"]
