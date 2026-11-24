# syntax=docker/dockerfile:1
# __APP_NAME__ API: multi-stage build -> distroless runtime (no shell, non-root).
# Build context: ./api. Queries are compile-checked from the committed .sqlx data (no DB needed).
ARG RUST_VERSION=1.88
FROM rust:${RUST_VERSION}-slim-bookworm AS build
WORKDIR /src
ENV SQLX_OFFLINE=true CARGO_TERM_COLOR=never
# 1) dependency layer (cached until Cargo.toml / Cargo.lock change)
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && touch src/lib.rs \
 && cargo build --release --locked \
 && rm -rf src
# 2) the crate itself (migrations and .sqlx are embedded at compile time)
COPY src ./src
COPY migrations ./migrations
COPY .sqlx ./.sqlx
RUN touch src/main.rs src/lib.rs && cargo build --release --locked --bin __APP_SLUG__-api
# Amazon RDS CA bundle so DATABASE_URL can use sslmode=verify-full on AWS.
ADD https://truststore.pki.rds.amazonaws.com/global/global-bundle.pem /rds-global-bundle.pem

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /src/target/release/__APP_SLUG__-api /usr/local/bin/__APP_SLUG__-api
COPY --from=build --chmod=0444 /rds-global-bundle.pem /etc/ssl/certs/rds-global-bundle.pem
ENV __APP_ENV___BIND=0.0.0.0:8080 RUST_LOG=info,tower_http=info,sqlx=warn
EXPOSE 8080
USER nonroot:nonroot
HEALTHCHECK --interval=10s --timeout=4s --start-period=20s --retries=5 CMD ["/usr/local/bin/__APP_SLUG__-api", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/__APP_SLUG__-api"]
