FROM rust:1.100.1-slim-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY vendor ./vendor
COPY src ./src
RUN cargo build --release --locked

FROM debian:bookworm-20261123-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates openssl \
    && rm -rf /var/lib/apt/lists/* \
    && mkdir -p /data \
    && chown 65532:65532 /data
COPY --from=build /src/target/release/stalwart-imap-proxy /usr/local/bin/stalwart-imap-proxy
COPY docker/entrypoint.sh /usr/local/bin/entrypoint.sh
ENV BIND_ADDR=0.0.0.0 \
    BIND_PORT_TLS=1993 \
    CACHE_DIR=/data/cache \
    CERT_PATH=/data/tls/imap.crt \
    KEY_PATH=/data/tls/imap.key \
    LOG_LEVEL=info \
    NAME_SHARED="Shared Folders" \
    NAME_ALL="All Mail" \
    MAX_REQUEST_SIZE=52428800
USER 65532:65532
VOLUME ["/data"]
EXPOSE 1993
HEALTHCHECK --interval=30s --timeout=6s --start-period=10s \
    CMD timeout 5 openssl s_client -connect "127.0.0.1:${BIND_PORT_TLS}" -brief </dev/null 2>&1 | grep -q "Protocol version" || exit 1
ENTRYPOINT ["/usr/local/bin/entrypoint.sh"]
