# Compilar y desarrollar

## Estructura

```
crates/core     Modelo, SQLite, usuarios y permisos (compartido)
crates/server   API (/api/v1) + MCP por HTTP (/mcp) + interfaz → binario elyptia-server
crates/mcp      Protocolo MCP y herramientas; binario stdio   → elyptia-mcp
crates/cli      CLI para la terminal, scripts y agentes       → elyptia
apps/desktop    App de escritorio (Tauri 2)                    → elyptia-desktop
web/            Interfaz: Vue 3 + TypeScript + Vite (se incrusta en elyptia-server)
assets/         Logos (SVG y PNG)
```

## Requisitos (Fedora)

```sh
sudo dnf install gcc webkit2gtk4.1-devel openssl-devel libappindicator-gtk3-devel librsvg2-devel libxdo-devel
```

Además: Rust (rustup), Node.js 24+ y pnpm. Para el servidor y el MCP basta con `gcc`.

## Compilar

La interfaz se compila primero; el servidor la incrusta en el binario.

```sh
pnpm -C web install
pnpm -C web build

cargo run --release -p elyptia-desktop   # escritorio
cargo run --release -p elyptia-server    # servidor en http://127.0.0.1:3000

# Instalable (.rpm/.deb/AppImage) — requiere: cargo install tauri-cli --version "^2"
cd apps/desktop && cargo tauri build
```

## Servidor

Al arrancar sin cuentas, el registro muestra un **código de configuración**; ábrelo en el
navegador y crea tu cuenta con él. Para Docker, HTTPS, copias y administración:
[docs/deploy.md](deploy.md).

```sh
elyptia-server                                # inicia el servidor
elyptia-server user add|list|passwd …         # cuentas
elyptia-server token add|list|revoke …        # tokens para agentes
elyptia-server backup /ruta/copia.db          # copia de seguridad consistente
```

## Desarrollo y pruebas

```sh
cargo run -p elyptia-server -- --db /tmp/elyptia-dev.db   # API en :3000
pnpm -C web dev                                         # http://127.0.0.1:5173 con recarga en caliente

cargo test             # núcleo, API HTTP, MCP y escritorio
pnpm -C web test       # utilidades y componentes (Vitest)
pnpm -C web typecheck  # tipos (vue-tsc)
web/e2e/run.sh         # de extremo a extremo en Chrome (ver web/e2e/README.md)
```
