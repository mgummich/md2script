FROM rust:1.85-alpine AS builder
RUN apk add --no-cache build-base
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY web ./web
RUN cargo build --release

FROM alpine:3.20
RUN apk add --no-cache git ca-certificates font-liberation font-dejavu poppler-utils
WORKDIR /app
COPY --from=builder /app/target/release/md2script /usr/local/bin/md2script
COPY web ./web
VOLUME ["/data/scripts", "/data/plugins"]
EXPOSE 3000
CMD ["md2script", "serve", "--host", "0.0.0.0", "--port", "3000", "--scripts-dir", "/data/scripts", "--plugins-dir", "/data/plugins"]
