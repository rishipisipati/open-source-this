# syntax=docker/dockerfile:1
# Fogline API. Build context: ./api. Queries are checked against the committed
# server/.sqlx metadata, so no database is needed at build time.
FROM rust:1.90-slim-bookworm AS build
WORKDIR /src
ENV SQLX_OFFLINE=true CARGO_TERM_COLOR=never
COPY . .
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p fogline-server \
 && cp target/release/fogline /fogline \
 && mkdir -p /data-empty

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /fogline /usr/local/bin/fogline
# Holds secret.key (server secret for GSI tokens); mount a volume here.
COPY --from=build --chown=65532:65532 /data-empty /data
ENV FOGLINE_BIND=0.0.0.0 FOGLINE_PORT=7340 FOGLINE_DATA_DIR=/data RUST_LOG=info,sqlx=warn
EXPOSE 7340
USER nonroot
HEALTHCHECK --interval=15s --timeout=5s --retries=5 CMD ["/usr/local/bin/fogline", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/fogline"]
