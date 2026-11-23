# syntax=docker/dockerfile:1
# Coffer API: multi-stage build -> distroless runtime (non-root). SQLX_OFFLINE uses the committed .sqlx data,
# so no database is needed at build time. Build the S3 backend with: --build-arg FEATURES=s3
FROM rust:1.97-slim-bookworm AS build
WORKDIR /src
ENV SQLX_OFFLINE=true CARGO_TERM_COLOR=never
ARG FEATURES=""
COPY Cargo.toml Cargo.lock ./
COPY .sqlx ./.sqlx
COPY migrations ./migrations
COPY src ./src
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked ${FEATURES:+--features ${FEATURES}} \
 && install -D target/release/coffer-api /out/usr/local/bin/coffer-api \
 && mkdir -p /out/var/lib/coffer/bucket
# CA bundle for verify-full TLS to Amazon RDS (see DEPLOY_AWS.md); harmless elsewhere.
ADD https://truststore.pki.rds.amazonaws.com/global/global-bundle.pem /out/etc/coffer/rds-global-bundle.pem

FROM gcr.io/distroless/cc-debian12:nonroot
COPY --from=build /out/usr/local/bin/coffer-api /usr/local/bin/coffer-api
COPY --from=build --chown=65532:65532 /out/var/lib/coffer /var/lib/coffer
COPY --from=build --chmod=0444 /out/etc/coffer /etc/coffer
USER 65532:65532
ENV COFFER_BIND=0.0.0.0:8080 RUST_LOG=info
EXPOSE 8080
HEALTHCHECK --interval=10s --timeout=4s --start-period=60s --retries=5 CMD ["/usr/local/bin/coffer-api", "--healthcheck"]
ENTRYPOINT ["/usr/local/bin/coffer-api"]
