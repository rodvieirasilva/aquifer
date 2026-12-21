# Multi-stage build: WebUI, Rust binary, minimal non-root runtime.

FROM node:26-alpine AS web
WORKDIR /app/web
COPY web/package.json web/package-lock.json ./
RUN npm ci --no-audit --no-fund
COPY web/ ./
RUN npm run build

FROM rust:1.99 AS build
WORKDIR /app
COPY Cargo.toml Cargo.lock ./
COPY src ./src
COPY docs ./docs
RUN cargo build --release --locked

FROM debian:bookworm-slim
RUN apt-get update \
    && apt-get install -y --no-install-recommends ca-certificates \
    && rm -rf /var/lib/apt/lists/* \
    && groupadd -g 10001 appgroup \
    && useradd -u 10001 -g appgroup -M -s /usr/sbin/nologin appuser
COPY --from=build /app/target/release/aquifer /usr/local/bin/aquifer
COPY --from=web /app/web/dist /opt/aquifer/web

ENV AQUIFER_WEB_DIR=/opt/aquifer/web \
    AQUIFER_DB=/data/aquifer.db \
    AQUIFER_BIND=0.0.0.0:8766 \
    AQUIFER_MASTER_KEY_FILE=/data/aquifer.key

USER appuser
VOLUME ["/data"]
EXPOSE 8766
HEALTHCHECK --interval=30s --timeout=5s --retries=3 CMD ["aquifer", "healthcheck"]
ENTRYPOINT ["aquifer", "serve"]
