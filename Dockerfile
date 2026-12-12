# Orbita: servidor (API + MCP por HTTP + interfaz) en un solo binario.
#   docker build -t orbita .
#   docker run -d -p 3000:3000 -v orbita-data:/data --name orbita orbita
#   docker logs orbita        # muestra el código para crear la primera cuenta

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
    cargo build --release --locked -p orbita-server \
    && cp target/release/orbita-server /usr/local/bin/orbita-server

# 3) Imagen final
FROM debian:bookworm-slim
# tzdata: "hoy" (vencidas, recurrencias, sprints) se calcula en la zona horaria de TZ.
RUN apt-get update && apt-get install -y --no-install-recommends tzdata && rm -rf /var/lib/apt/lists/*
RUN useradd --system --uid 10001 --home-dir /data --shell /usr/sbin/nologin orbita \
    && mkdir -p /data && chown orbita:orbita /data
COPY --from=build /usr/local/bin/orbita-server /usr/local/bin/orbita-server
ENV ORBITA_HOST=0.0.0.0 \
    ORBITA_PORT=3000 \
    ORBITA_DB=/data/orbita.db \
    RUST_LOG=info
VOLUME /data
EXPOSE 3000
USER orbita
ENTRYPOINT ["orbita-server"]
