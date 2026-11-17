# syntax=docker/dockerfile:1
# Cairn API: multi-stage build. SQLX_OFFLINE uses the committed .sqlx query data (no DB at build time).
FROM rust:1.97-slim-bookworm AS build
WORKDIR /src
ENV SQLX_OFFLINE=true CARGO_TERM_COLOR=never
# Dependency layer: build against stub sources so code edits do not rebuild every crate.
COPY Cargo.toml Cargo.lock ./
RUN mkdir -p src && echo 'fn main() {}' > src/main.rs && touch src/lib.rs \
 && cargo build --release --locked --bin cairn \
 && rm -rf src target/release/.fingerprint/cairn-api-*
COPY .sqlx ./.sqlx
COPY migrations ./migrations
COPY src ./src
RUN cargo build --release --locked --bin cairn

# Runtime: distroless (glibc, CA certs, no shell), non-root.
FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /src/target/release/cairn /usr/local/bin/cairn
ENV CAIRN_BIND=0.0.0.0:8080 RUST_LOG=info
EXPOSE 8080
USER nonroot:nonroot
HEALTHCHECK --interval=10s --timeout=3s --start-period=30s --retries=5 CMD ["/usr/local/bin/cairn", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/cairn"]
