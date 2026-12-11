# Orbita

Gestor de proyectos y tareas al estilo de ClickUp, open source y autoalojado: espacios → listas →
tareas → subtareas, con vista de lista, tablero Kanban, prioridades, fechas, etiquetas y
comentarios. Incluye un **servidor MCP** para que tus agentes de código lean y gestionen tareas.

Hacia dónde va: [docs/ROADMAP.md](docs/ROADMAP.md).

```
crates/core     Modelo + SQLite (compartido)
crates/server   API REST (/api/v1) + interfaz incrustada → binario orbita-server
crates/mcp      Servidor MCP por stdio                     → binario orbita-mcp
apps/desktop    App de escritorio (Tauri 2)                → binario orbita-desktop
web/            Interfaz: Vue 3 + TypeScript + Vite (se incrusta en orbita-server)
assets/         Logos (SVG y PNG)
```

Todos usan la misma base de datos: `~/.local/share/orbita/orbita.db`
(cámbiala con `ORBITA_DB=/ruta/archivo.db` o `--db`). SQLite en modo WAL permite que la app
y el MCP la usen a la vez; la interfaz se refresca sola cuando un agente cambia algo.

## Requisitos (Fedora)

```sh
sudo dnf install gcc webkit2gtk4.1-devel openssl-devel libappindicator-gtk3-devel librsvg2-devel libxdo-devel
```

Además: Rust (rustup), Node.js 24+ y pnpm. Para el servidor web y el MCP basta con `gcc`.

## Compilar y usar

La interfaz se compila primero; el servidor la incrusta en el binario.

```sh
pnpm -C web install
pnpm -C web build            # genera web/dist

cargo run --release -p orbita-server    # web local en http://127.0.0.1:3000
cargo run --release -p orbita-desktop   # escritorio

# Instalable (.rpm/.deb/AppImage) — requiere: cargo install tauri-cli --version "^2"
cd apps/desktop && cargo tauri build    # compila la interfaz automáticamente
```

Si compilas el servidor sin `web/dist`, incrusta una página que explica cómo compilar la
interfaz; la API sigue funcionando.

### Desarrollo de la interfaz

```sh
cargo run -p orbita-server -- --db /tmp/orbita-dev.db   # API en :3000
pnpm -C web dev                                         # http://127.0.0.1:5173 con recarga en caliente
```

Vite redirige `/api` al servidor (cámbialo con `ORBITA_API=http://host:puerto`).

### Tests

```sh
cargo test             # núcleo + API HTTP
pnpm -C web test       # utilidades y componentes (Vitest)
pnpm -C web typecheck  # tipos (vue-tsc)
```

## MCP para agentes

Compila `cargo build --release -p orbita-mcp` y registra `target/release/orbita-mcp`:

**OpenCode** (`~/.config/opencode/opencode.json`):

```json
{
  "mcp": {
    "orbita": {
      "type": "local",
      "command": ["/home/USUARIO/Proyectos/Rust/orbita/target/release/orbita-mcp"],
      "enabled": true
    }
  }
}
```

**Claude Code**:

```sh
claude mcp add orbita -- /home/USUARIO/Proyectos/Rust/orbita/target/release/orbita-mcp
```

Herramientas: `list_spaces`, `create_space`, `create_list`, `list_tasks`, `get_task`,
`create_task`, `update_task`, `complete_task`, `delete_task`, `add_comment`.
Los estados y prioridades se indican por nombre (`"status": "En progreso"`, `"priority": "high"`).

## API REST v1

Todas las rutas cuelgan de `/api/v1`. Los errores devuelven `{"error": "…"}` con 400 (datos
inválidos) o 404 (no existe).

| Método | Ruta | |
|---|---|---|
| GET | `/tree` | Espacios, listas y estados |
| POST | `/spaces` · PATCH/DELETE `/spaces/{id}` | |
| POST | `/lists` · GET/PATCH/DELETE `/lists/{id}` | |
| GET/POST | `/lists/{id}/statuses` · PATCH/DELETE `/statuses/{id}` | |
| GET | `/tasks?list_id=&space_id=&status_id=&parent_id=&top_level=&q=&include_done=` | |
| POST | `/tasks` · GET/PATCH/DELETE `/tasks/{id}` | |
| POST | `/tasks/{id}/complete` | |
| GET/POST | `/tasks/{id}/comments` | |
| GET | `/rev` | Contador de cambios (para refrescar) |

## Antes de publicarlo en un servidor

El servidor escucha en `127.0.0.1` y **todavía no tiene autenticación** (llega en la fase 1 del
roadmap). Hasta entonces, si lo expones, hazlo detrás de un proxy con autenticación.

## Licencia

[AGPL-3.0-or-later](LICENSE). Puedes usar, modificar y compartir Orbita. Si ofreces una versión
modificada a otras personas a través de una red, debes darles su código fuente.
Dependencias de terceros: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
