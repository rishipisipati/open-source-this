# --- build ---
FROM rust:1-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
# cache dependencies separately from app code
RUN mkdir src && echo "fn main() {}" > src/main.rs && echo "" > src/lib.rs && cargo build --release && rm -rf src
COPY migrations ./migrations
COPY src ./src
RUN touch src/main.rs src/lib.rs && cargo build --release

# --- run ---
FROM debian:bookworm-slim
RUN apt-get update && apt-get install -y --no-install-recommends ca-certificates && rm -rf /var/lib/apt/lists/* \
  && useradd --system --uid 10001 shiftloom && mkdir -p /data && chown shiftloom /data
COPY --from=build /src/target/release/shiftloom-server /usr/local/bin/shiftloom-server
USER shiftloom
ENV DATABASE_URL=sqlite:///data/shiftloom.db BIND_ADDR=0.0.0.0:8080
EXPOSE 8080
VOLUME ["/data"]
CMD ["shiftloom-server"]
