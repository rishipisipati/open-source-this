# syntax=docker/dockerfile:1.7
# Tranche API: multi-stage build of the single `tranche` binary.
# Build context: ./api  (needs Cargo.*, crates/, migrations/ and the committed .sqlx/ offline query data).

FROM rust:1.97-slim-bookworm AS build
WORKDIR /src
# Compile-checked queries are verified against the committed .sqlx data; no database at build time.
ENV SQLX_OFFLINE=true CARGO_TERM_COLOR=never
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY migrations ./migrations
COPY .sqlx ./.sqlx
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p tranche \
 && install -D -m 0755 target/release/tranche /out/tranche

# Runtime: distroless (glibc + libgcc, no shell), non-root. TLS to Postgres uses rustls, so no OpenSSL.
FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /out/tranche /usr/local/bin/tranche
ENV TRANCHE_BIND=0.0.0.0:8080 RUST_LOG=info,tower_http=info,sqlx=warn
EXPOSE 8080
USER nonroot:nonroot
HEALTHCHECK --interval=10s --timeout=4s --start-period=20s --retries=5 CMD ["/usr/local/bin/tranche", "healthcheck"]
# `serve` runs embedded migrations, creates the first admin from env, optionally seeds, then serves.
ENTRYPOINT ["/usr/local/bin/tranche"]
CMD ["serve"]
