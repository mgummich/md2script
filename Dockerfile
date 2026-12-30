FROM rust:alpine AS builder
RUN apk add --no-cache build-base musl-dev font-liberation \
    && mkdir -p /out-fonts \
    && find /usr/share/fonts -name 'Liberation*.ttf' -exec cp {} /out-fonts/ \; \
    && test -f /out-fonts/LiberationMono-Regular.ttf
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
ENV CARGO_PROFILE_RELEASE_LTO=true \
    CARGO_PROFILE_RELEASE_OPT_LEVEL=z
RUN cargo build --release --locked --bin md2script

FROM alpine:3.20
RUN apk add --no-cache git ca-certificates \
    && rm -rf /sbin/apk /etc/apk /lib/apk /usr/share/apk /var/cache/apk \
    && addgroup -S md2script \
    && adduser -S -G md2script md2script \
    && mkdir -p /app /data/scripts /data/plugins /data/history /usr/share/fonts/liberation \
    && chown -R md2script:md2script /app /data \
    && chmod 700 /data/history
WORKDIR /app
COPY --from=builder /out-fonts/*.ttf /usr/share/fonts/liberation/
COPY --from=builder /app/target/release/md2script /usr/local/bin/md2script
USER md2script
VOLUME ["/data/scripts", "/data/plugins", "/data/history"]
EXPOSE 3000
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD wget -qO- http://127.0.0.1:3000/api/health >/dev/null || exit 1
CMD ["md2script", "serve", "--host", "0.0.0.0", "--port", "3000", "--scripts-dir", "/data/scripts", "--plugins-dir", "/data/plugins", "--history-dir", "/data/history"]
