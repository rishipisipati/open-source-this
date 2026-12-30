# Tells: one image with the Axum static host and the built web app.
# Stage 1 builds the host and the wasm package (normal wasm32 target, pinned wasm-bindgen),
# stage 2 builds the Svelte app with that package, stage 3 is a small non-root runtime.
# Nothing in the image accepts or stores user data; the host serves GET/HEAD only.

ARG RUST_VERSION=1.100.1
ARG NODE_VERSION=22

FROM rust:${RUST_VERSION}-slim-bookworm AS rust
WORKDIR /src
RUN rustup target add wasm32-unknown-unknown \
 && cargo install wasm-bindgen-cli --version 0.2.131 --locked
COPY Cargo.toml Cargo.lock ./
COPY crates ./crates
COPY scripts ./scripts
RUN cargo build --release --locked -p tells-host \
 && mkdir -p web/src/wasm \
 && ./scripts/build-wasm.sh

FROM node:${NODE_VERSION}-bookworm-slim AS web
WORKDIR /src/web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY web ./
COPY crates/host/security-headers.json /src/crates/host/security-headers.json
COPY --from=rust /src/web/src/wasm/pkg ./src/wasm/pkg
# The build must not call cargo (the wasm package is already in place).
RUN npm run build

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=rust /src/target/release/tells-host /tells-host
COPY --from=web /src/web/dist /srv/tells
ENV TELLS_DIR=/srv/tells TELLS_ADDR=0.0.0.0:8080
EXPOSE 8080
USER nonroot
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 CMD ["/tells-host", "--health"]
ENTRYPOINT ["/tells-host"]
