FROM rust:1.100-alpine AS builder
RUN apk add --no-cache build-base
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
RUN cargo build --release --locked

FROM alpine:3.20
RUN apk add --no-cache git ca-certificates font-liberation font-dejavu poppler-utils \
    && addgroup -S md2script \
    && adduser -S -G md2script md2script \
    && mkdir -p /app /data/scripts /data/plugins \
    && chown -R md2script:md2script /app /data
WORKDIR /app
COPY --from=builder /app/target/release/md2script /usr/local/bin/md2script
USER md2script
VOLUME ["/data/scripts", "/data/plugins"]
EXPOSE 3000
HEALTHCHECK --interval=30s --timeout=3s --start-period=5s --retries=3 \
    CMD wget -qO- http://127.0.0.1:3000/api/health >/dev/null || exit 1
CMD ["md2script", "serve", "--host", "0.0.0.0", "--port", "3000", "--scripts-dir", "/data/scripts", "--plugins-dir", "/data/plugins"]
