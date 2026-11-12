# ---- build ----
FROM rust:1-slim-bookworm AS build
WORKDIR /app
# Cache dependencies separately from sources.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo "fn main() {}" > src/main.rs && cargo build --release --locked && rm -rf src
COPY src ./src
RUN touch src/main.rs && cargo build --release --locked

# ---- runtime ----
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && useradd --system --uid 10001 --home /data sluice \
    && mkdir -p /data && chown sluice /data
COPY --from=build /app/target/release/sluice-server /usr/local/bin/sluice-server
USER sluice
WORKDIR /data
ENV PORT=8080 \
    DATABASE_URL=sqlite:///data/sluice.db?mode=rwc \
    RUST_LOG=sluice_server=info,tower_http=info
EXPOSE 8080
HEALTHCHECK --interval=15s --timeout=3s --start-period=5s CMD ["sluice-server", "healthcheck"]
CMD ["sluice-server"]
