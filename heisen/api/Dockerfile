# syntax=docker/dockerfile:1.7
# Heisen API: multi-stage build -> distroless runtime (non-root, no shell).
# Build from the project root:  docker build -f api/Dockerfile -t heisen-api .
# The sqlx queries are checked against the committed .sqlx data (no database needed).

FROM rust:1.97-slim-bookworm AS build
WORKDIR /src
ENV SQLX_OFFLINE=true CARGO_TERM_COLOR=never
COPY Cargo.toml Cargo.lock clippy.toml ./
COPY .sqlx ./.sqlx
COPY engine ./engine
COPY api ./api
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p heisen-api \
 && cp target/release/heisen /heisen

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /heisen /usr/local/bin/heisen
ENV HEISEN_BIND=0.0.0.0:8080 RUST_LOG=info,sqlx=warn
EXPOSE 8080
USER nonroot:nonroot
HEALTHCHECK --interval=10s --timeout=4s --start-period=60s --retries=5 CMD ["/usr/local/bin/heisen", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/heisen"]
CMD ["serve"]
