# syntax=docker/dockerfile:1
# Plumbline API: multi-stage build. Compile-time SQL checks use the committed .sqlx data (no DB needed).

FROM rust:1.91-slim-bookworm AS build
WORKDIR /src
ENV SQLX_OFFLINE=true CARGO_TERM_COLOR=never
# 1) dependency layer: build deps against stub sources so they are cached between code changes
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && echo '' > src/lib.rs \
 && cargo build --release --locked \
 && rm -rf src target/release/.fingerprint/plumbline-api-* target/release/deps/plumbline_api-* target/release/deps/libplumbline_api-*
# 2) application layer
COPY .sqlx ./.sqlx
COPY migrations ./migrations
COPY src ./src
RUN cargo build --release --locked && cp target/release/plumbline-api /plumbline-api

# Distroless runtime: glibc + libgcc only, no shell, runs as uid 65532 (nonroot).
FROM gcr.io/distroless/cc-debian12:nonroot
WORKDIR /app
COPY --from=build /plumbline-api /app/plumbline-api
ENV PLUMBLINE_BIND=0.0.0.0:8080 RUST_LOG=info,tower_http=info,sqlx=warn
EXPOSE 8080
USER nonroot:nonroot
HEALTHCHECK --interval=15s --timeout=5s --start-period=30s --retries=3 CMD ["/app/plumbline-api", "healthcheck"]
ENTRYPOINT ["/app/plumbline-api"]
