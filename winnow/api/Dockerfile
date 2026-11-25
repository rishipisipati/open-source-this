# syntax=docker/dockerfile:1
# Winnow API: multi-stage build -> distroless runtime (no shell, non-root).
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
RUN touch src/main.rs src/lib.rs && cargo build --release --locked --bin winnow-api \
 && mkdir -p /data/index /data/exports
# Amazon RDS CA bundle so DATABASE_URL can use sslmode=verify-full on AWS.
ADD https://truststore.pki.rds.amazonaws.com/global/global-bundle.pem /rds-global-bundle.pem

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /src/target/release/winnow-api /usr/local/bin/winnow-api
# /data holds the derived search index and production zips (a volume; owned by nonroot).
COPY --from=build --chown=65532:65532 /data /data
COPY --from=build --chmod=0444 /rds-global-bundle.pem /etc/ssl/certs/rds-global-bundle.pem
ENV WINNOW_BIND=0.0.0.0:8080 WINNOW_INDEX_DIR=/data/index WINNOW_EXPORT_DIR=/data/exports RUST_LOG=info,tower_http=info,sqlx=warn
EXPOSE 8080
USER nonroot:nonroot
HEALTHCHECK --interval=10s --timeout=4s --start-period=300s --retries=5 CMD ["/usr/local/bin/winnow-api", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/winnow-api"]
