# syntax=docker/dockerfile:1.7
# Lintel API: multi-stage build -> distroless runtime (non-root).
# Build context: ./api   (docker build -t lintel-api ./api)

FROM rust:1.97-slim-bookworm AS build
WORKDIR /src
# sqlx query macros are checked against the committed .sqlx data; no database needed at build time.
ENV SQLX_OFFLINE=true CARGO_TERM_COLOR=never
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY src ./src
COPY migrations ./migrations
COPY .sqlx ./.sqlx
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked --bin lintel-api \
 && install -D -m 0755 target/release/lintel-api /out/lintel-api

# Amazon RDS CA bundle, for DATABASE_URL=...?sslmode=verify-full&sslrootcert=/etc/ssl/rds-global-bundle.pem
ADD --chmod=0644 https://truststore.pki.rds.amazonaws.com/global/global-bundle.pem /out/rds-global-bundle.pem

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /out/lintel-api /usr/local/bin/lintel-api
COPY --from=build /out/rds-global-bundle.pem /etc/ssl/rds-global-bundle.pem
ENV LINTEL_BIND=0.0.0.0:8080 RUST_LOG=info,tower_http=info,sqlx=warn
EXPOSE 8080
USER nonroot:nonroot
HEALTHCHECK --interval=15s --timeout=5s --start-period=20s --retries=3 CMD ["/usr/local/bin/lintel-api", "--healthcheck"]
ENTRYPOINT ["/usr/local/bin/lintel-api"]
