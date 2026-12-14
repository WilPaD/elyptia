# Elyptia: servidor (API + MCP por HTTP + interfaz) en un solo binario.
#   docker build -t elyptia .
#   docker run -d -p 3000:3000 -v elyptia-data:/data --name elyptia elyptia
#   docker logs elyptia        # muestra el código para crear la primera cuenta

# 1) Interfaz (Vue + Vite)
FROM node:24-bookworm-slim AS web
RUN npm install -g pnpm@12 --no-fund --no-audit
WORKDIR /src/web
COPY web/package.json web/pnpm-lock.yaml ./
RUN pnpm install --frozen-lockfile
COPY assets /src/assets
COPY web ./
RUN pnpm build

# 2) Servidor (Rust). La interfaz compilada se incrusta en el binario.
FROM rust:1-bookworm AS build
WORKDIR /src
COPY Cargo.toml Cargo.lock ./
COPY crates crates
# La app de escritorio es miembro del workspace: hace falta su manifiesto, pero no se compila.
COPY apps apps
COPY assets assets
COPY --from=web /src/web/dist web/dist
RUN --mount=type=cache,target=/usr/local/cargo/registry \
    --mount=type=cache,target=/src/target \
    cargo build --release --locked -p elyptia-server \
    && cp target/release/elyptia-server /usr/local/bin/elyptia-server

# 3) Imagen final
FROM debian:bookworm-slim
# tzdata: "hoy" (vencidas, recurrencias, sprints) se calcula en la zona horaria de TZ.
RUN apt-get update && apt-get install -y --no-install-recommends tzdata && rm -rf /var/lib/apt/lists/*
RUN useradd --system --uid 10001 --home-dir /data --shell /usr/sbin/nologin elyptia \
    && mkdir -p /data && chown elyptia:elyptia /data
COPY --from=build /usr/local/bin/elyptia-server /usr/local/bin/elyptia-server
ENV ELYPTIA_HOST=0.0.0.0 \
    ELYPTIA_PORT=3000 \
    ELYPTIA_DB=/data/elyptia.db \
    RUST_LOG=info
VOLUME /data
EXPOSE 3000
USER elyptia
ENTRYPOINT ["elyptia-server"]
