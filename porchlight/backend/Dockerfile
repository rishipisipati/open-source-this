# syntax=docker/dockerfile:1
FROM rust:1-slim-bookworm AS build
WORKDIR /app
# Cache dependencies
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main(){}" > src/main.rs && touch src/lib.rs && cargo build --release && rm -rf src
COPY src ./src
RUN touch src/main.rs src/lib.rs && cargo build --release

FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates curl && rm -rf /var/lib/apt/lists/* \
    && useradd -r -u 10001 porchlight && mkdir -p /data && chown porchlight /data
COPY --from=build /app/target/release/porchlight-api /usr/local/bin/porchlight-api
USER porchlight
ENV DATABASE_URL=sqlite:///data/porchlight.db BIND_ADDR=0.0.0.0:8080 RUST_LOG=info
EXPOSE 8080
HEALTHCHECK --interval=15s --timeout=3s CMD curl -fsS http://localhost:8080/api/health || exit 1
CMD ["porchlight-api"]
