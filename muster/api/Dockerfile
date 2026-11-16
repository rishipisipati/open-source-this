# syntax=docker/dockerfile:1.7
# Muster API: multi-stage build -> distroless runtime (non-root, no shell).
# Build context: ./api   (docker build -t muster-api ./api)

FROM rust:1.91-slim-bookworm AS build
WORKDIR /src
ENV CARGO_TERM_COLOR=never \
    SQLX_OFFLINE=true

# 1) Dependencies only, cached until Cargo.toml / Cargo.lock change.
COPY Cargo.toml Cargo.lock ./
RUN mkdir src && echo 'fn main() {}' > src/main.rs && touch src/lib.rs \
 && cargo build --release --locked \
 && rm -rf src target/release/deps/muster_api* target/release/muster-api* target/release/.fingerprint/muster-api-*

# 2) The crate itself. Queries are checked against the committed .sqlx data (no DB needed).
COPY .sqlx ./.sqlx
COPY migrations ./migrations
COPY src ./src
RUN touch src/main.rs src/lib.rs && cargo build --release --locked --bin muster-api

FROM gcr.io/distroless/cc-debian12:nonroot
# Amazon RDS CA bundle, for DATABASE_URL=...?sslmode=verify-full&sslrootcert=/etc/ssl/certs/rds-global-bundle.pem
ADD --chmod=644 https://truststore.pki.rds.amazonaws.com/global/global-bundle.pem /etc/ssl/certs/rds-global-bundle.pem
COPY --from=build /src/target/release/muster-api /usr/local/bin/muster-api
ENV MUSTER_BIND=0.0.0.0:8080 \
    RUST_LOG=info,sqlx=warn,tower_http=info
EXPOSE 8080
USER nonroot:nonroot
HEALTHCHECK --interval=10s --timeout=4s --start-period=60s --retries=3 \
  CMD ["/usr/local/bin/muster-api", "healthcheck"]
ENTRYPOINT ["/usr/local/bin/muster-api"]
CMD ["serve"]
