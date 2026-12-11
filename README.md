# Orbita

Gestor de tareas personal en Rust: espacios → listas → tareas → subtareas, con tablero Kanban,
vista de lista, prioridades, fechas, etiquetas y comentarios. Incluye un **servidor MCP** para que
tus agentes de código lean y gestionen tareas.

```
crates/core     Modelo + SQLite (compartido)
crates/server   API REST + interfaz web incrustada  → binario orbita-server
crates/mcp      Servidor MCP por stdio               → binario orbita-mcp
apps/desktop    App de escritorio (Tauri 2)          → binario orbita-desktop
```

Todos usan la misma base de datos: `~/.local/share/orbita/orbita.db`
(cámbiala con `ORBITA_DB=/ruta/archivo.db` o `--db`). SQLite en modo WAL permite que la app
y el MCP la usen a la vez; la interfaz se refresca sola cuando un agente cambia algo.

## Requisitos (Fedora)

```sh
sudo dnf install gcc webkit2gtk4.1-devel openssl-devel libappindicator-gtk3-devel librsvg2-devel libxdo-devel
```

(Para el servidor web y el MCP basta con `gcc`.)

## Uso

```sh
# Web local (http://127.0.0.1:3000)
cargo run --release -p orbita-server

# Escritorio
cargo run --release -p orbita-desktop

# Instalable (.rpm/.deb/AppImage) — requiere: cargo install tauri-cli --version "^2"
cd apps/desktop && cargo tauri build

# Tests
cargo test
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

## API REST

| Método | Ruta | |
|---|---|---|
| GET | `/api/tree` | Espacios, listas y estados |
| POST | `/api/spaces` · PATCH/DELETE `/api/spaces/{id}` | |
| POST | `/api/lists` · GET/PATCH/DELETE `/api/lists/{id}` | |
| GET/POST | `/api/lists/{id}/statuses` · PATCH/DELETE `/api/statuses/{id}` | |
| GET | `/api/tasks?list_id=&space_id=&status_id=&parent_id=&top_level=&q=&include_done=` | |
| POST | `/api/tasks` · GET/PATCH/DELETE `/api/tasks/{id}` | |
| POST | `/api/tasks/{id}/complete` | |
| GET/POST | `/api/tasks/{id}/comments` | |
| GET | `/api/rev` | Contador de cambios (para refrescar) |

## Antes de publicarlo en un servidor

El servidor escucha en `127.0.0.1` y **no tiene autenticación**. Para exponerlo en internet,
ponlo detrás de un proxy con autenticación (Caddy/Traefik + basic auth u OAuth) o añade
login al servidor primero.
