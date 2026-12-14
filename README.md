# Elyptia

Gestor de proyectos y tareas libre (AGPL-3.0) y autoalojado: espacios, listas, tareas, docs,
paneles y automatizaciones, en tu equipo o en tu propio servidor.

- **Organización**: espacios → carpetas → listas → tareas → subtareas.
- **Vistas**: lista, tablero Kanban, tabla editable, calendario y **Gantt**, con filtros, orden,
  agrupación y **vistas guardadas**.
- **Tareas**: estados por lista, responsables, prioridad, fechas de inicio y límite, **repetición**,
  etiquetas, **campos personalizados**, **dependencias**, **control de tiempo** y comentarios.
- **Docs** con editor enriquecido, **@menciones** a tareas y **edición en tiempo real** entre
  personas y agentes (cursores de quién está escribiendo).
- **Paneles** con gráficos, **sprints** con puntos y burndown, **automatizaciones**
  («cuando… si… entonces…») y **plantillas** de tareas y listas.
- **Recordatorios** en la bandeja, el escritorio, el navegador, ntfy o Telegram.
- **Importar y exportar**: copia completa en JSON (reimportable), tareas en CSV, docs en Markdown;
  importar desde **ClickUp** (su CSV, su API o un agente con su MCP), desde CSV (hojas de cálculo, Trello,
  Asana…) o una copia de Elyptia. Guía: [docs/migrar-desde-clickup.md](docs/migrar-desde-clickup.md).
- **Equipo**: invita por enlace a cada espacio como propietario o editor (o para que alguien
  importado de otra herramienta reclame su cuenta con sus tareas), y gestiona miembros y roles.
- **Actividad** de cada tarea y **bandeja de entrada** con lo que hacen tus agentes en tu nombre.
- **Paleta Ctrl/⌘ K**: busca, salta y crea tareas con una línea
  (`Revisar PR vence:viernes !alta #backend @yo lista:Sprint repite:semanal`).
- Tus **agentes de código** (Claude Code, OpenCode, Codex…) trabajan con tus tareas mediante
  **MCP**, y cada cambio queda firmado («vía mi agente»).

- **App de escritorio**: en este equipo (sin servidor ni cuentas) o conectada a tu servidor.
- **En el móvil**: la web se instala como app (PWA), recibe **notificaciones push** y funciona
  **sin conexión**: se guarda en el dispositivo todo lo necesario (tareas de todas las listas, docs,
  sprints…), y sin red se puede crear y cambiar de todo (espacios, listas, tareas, docs, sprints,
  tiempo…) y escribir en los docs. Al volver la conexión se envía en orden y sin duplicar; en las
  tareas, si dos dispositivos cambian lo mismo, gana el último cambio campo a campo, y los docs se
  unen sin perder lo escrito en ninguno.
- **Servidor**: un contenedor Docker y un archivo SQLite. Ver [docs/deploy.md](docs/deploy.md).
- Hacia dónde va: [docs/ROADMAP.md](docs/ROADMAP.md).

```
crates/core     Modelo, SQLite, usuarios y permisos (compartido)
crates/server   API (/api/v1) + MCP por HTTP (/mcp) + interfaz → binario elyptia-server
crates/mcp      Protocolo MCP y herramientas; binario stdio   → elyptia-mcp
crates/cli      CLI para la terminal, scripts y agentes       → elyptia
apps/desktop    App de escritorio (Tauri 2)                    → elyptia-desktop
web/            Interfaz: Vue 3 + TypeScript + Vite (se incrusta en elyptia-server)
assets/         Logos (SVG y PNG)
```

## Probarlo con Docker (Windows, Mac o Linux)

La forma más rápida, sin compilar nada: la web completa (la misma que usa la app de escritorio)
en tu equipo. Hace falta [Docker Desktop](https://www.docker.com/products/docker-desktop/) en
Windows o Mac, o Docker en Linux. La imagen sirve para Intel/AMD y para ARM (Mac con Apple Silicon).

1. Descarga [`compose.yml`](compose.yml) en una carpeta (o clona el repositorio) y, si quieres,
   cambia `TZ` por tu zona horaria.
2. En esa carpeta, en una terminal (PowerShell en Windows):
   ```sh
   docker compose up -d
   docker compose logs elyptia
   ```
   El registro muestra un **código de configuración**.
3. Abre http://localhost:3000 y crea tu cuenta con ese código.

Los datos se guardan en un volumen de Docker y se conservan al reiniciar. Para actualizar:
`docker compose pull` y `docker compose up -d`. Desde el móvil, en la misma red, abre
`http://IP-de-tu-equipo:3000` (las notificaciones push y la instalación como app piden HTTPS:
ver [docs/deploy.md](docs/deploy.md)).

## Requisitos (Fedora)

```sh
sudo dnf install gcc webkit2gtk4.1-devel openssl-devel libappindicator-gtk3-devel librsvg2-devel libxdo-devel
```

Además: Rust (rustup), Node.js 24+ y pnpm. Para el servidor y el MCP basta con `gcc`.

## Compilar y usar

La interfaz se compila primero; el servidor la incrusta en el binario.

```sh
pnpm -C web install
pnpm -C web build

cargo run --release -p elyptia-desktop   # escritorio
cargo run --release -p elyptia-server    # servidor en http://127.0.0.1:3000

# Instalable (.rpm/.deb/AppImage) — requiere: cargo install tauri-cli --version "^2"
cd apps/desktop && cargo tauri build
```

### App de escritorio

La primera vez pregunta **dónde viven tus tareas**:

- **En este equipo**: la app ejecuta Elyptia por dentro, entra sola (sin contraseña) y guarda los
  datos en `~/.local/share/elyptia/elyptia.db`.
- **Mi servidor**: escribe su dirección (`https://elyptia.tudominio.com` o `192.168.1.10:3000`) y
  entra con tu cuenta.

Se cambia en el menú **Elyptia › Cambiar de servidor…**. Para pasar a un servidor lo que tienes en este
equipo: **Elyptia › Mover mis datos a un servidor…** (copia todo a tu cuenta del servidor con un token; aquí
no se borra nada). Los ajustes de la app están en
`~/.config/io.github.wilpad.Elyptia/settings.json`.

Hasta diciembre de 2026 el proyecto se llamaba «Orbita». Al actualizar, la base
(`~/.local/share/orbita`), los ajustes de la CLI y de la app, y lo guardado en el navegador
(preferencias, cambios sin conexión, copias de los docs) pasan solos al nombre nuevo. Los tokens
`orb_…` y las copias exportadas antes siguen valiendo.

- **Captura rápida**: `Ctrl+Shift+Espacio` abre una ventanita para crear una tarea con una línea.
  En GNOME con Wayland los atajos globales no funcionan desde las apps: crea uno en *Ajustes ›
  Teclado › Atajos personalizados* con el comando `elyptia-desktop --capture` (si la app ya está
  abierta, solo muestra la ventana).
- **Bandeja del sistema**: abrir, captura rápida y salir (en GNOME necesita la extensión
  *AppIndicator*). El icono es claro u oscuro según el panel (o el que elijas en **Elyptia › Icono de
  la bandeja**).
- **Segundo plano**: al cerrar la ventana, la app sigue abierta para que lleguen los recordatorios;
  vuelve desde la bandeja o abriendo Elyptia otra vez. Para salir: **Elyptia › Salir**, o desactiva
  **Elyptia › Seguir en segundo plano al cerrar**.
- **Recordatorios**: en el modo «en este equipo» llegan como notificaciones del sistema mientras la
  app está abierta (también en segundo plano).

### Servidor

Al arrancar sin cuentas, el registro muestra un **código de configuración**; ábrelo en el
navegador y crea tu cuenta con él. Para Docker, HTTPS, copias y administración:
[docs/deploy.md](docs/deploy.md).

```sh
elyptia-server                                # inicia el servidor
elyptia-server user add|list|passwd …         # cuentas
elyptia-server token add|list|revoke …        # tokens para agentes
elyptia-server backup /ruta/copia.db          # copia de seguridad consistente
```

## Agentes (MCP)

**Por HTTP** (cualquier equipo, recomendado con servidor): en la app, **Ajustes › Agentes › Crear
token**. Te da el comando listo; por ejemplo, para Claude Code:

```sh
claude mcp add --transport http elyptia https://tu-servidor/mcp \
  --header "Authorization: Bearer ely_…"
```

**Por stdio** (mismo equipo que la base de datos, sin token): compila
`cargo build --release -p elyptia-mcp` y regístralo. Actúa como el dueño de la base de datos y
firma con el nombre de `ELYPTIA_AGENT`:

```json
{
  "mcp": {
    "elyptia": {
      "type": "local",
      "command": ["/ruta/a/elyptia/target/release/elyptia-mcp"],
      "environment": { "ELYPTIA_AGENT": "OpenCode" },
      "enabled": true
    }
  }
}
```

**Tokens con límites**: al crear un token (Ajustes › Agentes, o `elyptia-server token add … --read-only
--space 2 --expires-in-days 30`) puedes hacerlo de **solo lectura**, limitarlo a **algunos espacios** y
ponerle **caducidad**. Un token limitado tampoco puede gestionar la cuenta (crear tokens, ver sesiones,
descargar la copia). La tabla de tokens muestra cuándo, desde qué IP y con qué cliente se usó cada uno.

Herramientas: `list_spaces`, `create_space`, `create_folder`, `create_list`, `list_tasks`,
`get_task`, `create_task`, `update_task`, `complete_task`, `delete_task`, `add_comment`,
`add_dependency`, `remove_dependency`, `start_timer`, `stop_timer`, `log_time`, `get_inbox`,
`list_docs`, `get_doc`, `create_doc`, `update_doc` (Markdown), `list_sprints`, `create_sprint`,
`sprint_report`, `set_reminder`, `list_templates`, `apply_template`, `list_automations`,
`create_automation`, `get_stats`, `import_tasks` (importar lotes de tareas de otra herramienta).

Todo se indica por nombre, como lo diría una persona: estados (`"status": "En progreso"`),
prioridades (`"priority": "high"`), responsables (`"assignees": ["me"]`), repetición
(`"recurrence": "weekly"`), sprints (`"sprint": "current"`) y campos personalizados
(`"fields": {"Cliente": "Acme", "Horas": 3}`). En los docs, una tarea se menciona con
`[@Título](elyptia://task/12)`.
Las **instrucciones para agentes** de cada espacio (Ajustes › Agentes) llegan al agente al conectarse.

## Importar y exportar

En **Ajustes › Importar y exportar**:

- **Exportar** un espacio o todos: copia completa en JSON (tareas, docs, comentarios, tiempo, historial,
  vistas, automatizaciones…), tareas en CSV (para hojas de cálculo) o docs en Markdown (ZIP).
- **Importar un archivo**: una copia de Elyptia se importa como espacios nuevos (nunca sobrescribe); un CSV
  se importa como tareas, reconociendo las columnas por su nombre en español o inglés (también los CSV de
  ClickUp, Trello o Asana, con su tiempo registrado y comentarios), con vista previa de cómo se va a
  interpretar cada columna.
- **Desde ClickUp**: con tu token personal (`pk_…`) eliges workspace y espacios; trae carpetas, listas con
  sus estados, tareas y subtareas, responsables, tiempo registrado, campos personalizados, dependencias y,
  si quieres, comentarios y docs. Va a unas 100 consultas por minuto (el límite de ClickUp) y al final
  muestra lo que no se pudo traer.
- **Con un agente**: la herramienta MCP `import_tasks` importa lotes de tareas que el agente lee de
  otra herramienta (p. ej. con el MCP de ClickUp), con vista previa.

Las personas de otra herramienta que no tienen cuenta aquí se añaden como **personas sin acceso**:
aparecen como responsables, en el tiempo y en los comentarios, pero no pueden entrar hasta que se les
pone contraseña (`elyptia-server user passwd <usuario>`). Lo importado va firmado «vía Importación» o
«vía ClickUp» y no dispara automatizaciones ni notificaciones.

## CLI `elyptia`

Tus tareas desde la terminal, para ti, tus scripts y tus agentes. Usa las mismas herramientas que el
MCP, así que entiende nombres de estado, `me`, sprints, etc.

```sh
cargo install --path crates/cli          # o usa target/release/elyptia

elyptia login https://elyptia.example.org  # pide un token (Ajustes › Agentes)
elyptia login --local                     # o la base de este equipo (modo «en este equipo»)

elyptia add "Revisar PR vence:viernes !alta #backend @yo lista:Sprint"
elyptia tasks --mine                      # también --list, --status, -q texto, --due viernes, --all
elyptia show 12 · elyptia done 12 13 · elyptia edit 12 --status "En progreso" --due no
elyptia comment 12 "Listo, ver PR #42"    # «-» lee de la entrada estándar
elyptia use Sprint                        # lista por defecto para «add»
elyptia doc show 3 > plan.md · echo "- [ ] Idea" | elyptia doc append 3 -
elyptia timer start 12 · elyptia timer stop · elyptia log 12 1h30m
elyptia call get_stats '{"space_id": 1}'  # cualquier herramienta MCP

elyptia export --space Trabajo            # copia JSON reimportable (también --format csv|markdown, -o)
elyptia export --format csv | less        # en una tubería sale por la salida estándar
elyptia import copia.json --dry-run       # ver qué se importaría; sin --dry-run, crea espacios nuevos
elyptia import tareas.csv --list Pendientes
elyptia clickup                           # qué hay en ClickUp (pide un token pk_…); luego --spaces "A, B"
```

Todas las órdenes aceptan `--json`. También se configura con `ELYPTIA_URL` y `ELYPTIA_TOKEN` (o
`--server`/`--token`), y `--local`/`ELYPTIA_DB` para la base local. El token se guarda en
`~/.config/elyptia/cli.json` (permisos 600). La base local solo se usa si la eliges.

## Seguridad

- Contraseñas con Argon2id; sesiones y tokens guardados solo como SHA-256.
- Cookie de sesión `HttpOnly`, `SameSite=Lax` (y `Secure` detrás de HTTPS); los cambios con
  cookie exigen la cabecera `X-Requested-With: elyptia` (protección CSRF).
- Cinco inicios de sesión fallidos bloquean el usuario 30 s, el doble cada vez (máx. 15 min).
- Cada usuario solo ve los espacios de los que es miembro; lo ajeno responde 404.
- El MCP por HTTP solo acepta tokens, y cada token se revoca por separado.
- Los tokens pueden ser de solo lectura, limitados a espacios y con caducidad; uno limitado no puede
  gestionar la cuenta ni crear otros tokens.
- El WebSocket de los docs solo acepta conexiones de la propia Elyptia (cabecera `Origin`).
- Las invitaciones (Espacio › Miembros) son enlaces de un solo uso que caducan; solo se guarda su
  hash. No hay registro abierto: solo se entra con una invitación o con una cuenta creada en el
  servidor.
- Lo guardado sin conexión (IndexedDB) se borra del dispositivo al cerrar sesión.

## API REST v1

Todas las rutas cuelgan de `/api/v1` y requieren sesión (cookie) o `Authorization: Bearer <token>`,
salvo `health` y `auth/*`. Los errores devuelven `{"error": "…"}` con 400, 401, 403, 404 o 429.

| Método | Ruta | |
|---|---|---|
| GET | `/health` · `/auth/status` | Estado del servidor y de la sesión |
| POST | `/auth/setup` · `/auth/login` · `/auth/logout` | Primera cuenta, entrar, salir |
| GET/PATCH | `/auth/me` · POST `/auth/password` | Cuenta |
| GET | `/auth/sessions` · DELETE `/auth/sessions/{id}` · DELETE `/auth/sessions/others` | Sesiones |
| GET/POST | `/tokens` · DELETE `/tokens/{id}` | Tokens de API (`read_only`, `space_ids`, `expires_in_days`) |
| GET | `/backup` | Copia de la base de datos (administrador) |
| GET | `/tree` | Espacios, listas y estados del usuario |
| POST | `/spaces` · GET/PATCH/DELETE `/spaces/{id}` | `agent_instructions` en PATCH |
| POST | `/lists` · GET/PATCH/DELETE `/lists/{id}` | |
| GET/POST | `/lists/{id}/statuses` · PATCH/DELETE `/statuses/{id}` | |
| GET | `/tasks?list_id=&folder_id=&space_id=&status_id=&assignee_id=&sprint_id=&due_from=&due_to=&parent_id=&top_level=&q=&include_done=` | |
| POST | `/tasks` · GET/PATCH/DELETE `/tasks/{id}` · POST `/tasks/{id}/complete` | |
| GET/POST | `/tasks/{id}/comments` | |
| POST | `/folders` · PATCH/DELETE `/folders/{id}` | Carpetas |
| GET | `/spaces/{id}/members` | Miembros (responsables posibles) |
| GET/POST | `/spaces/{id}/fields` · PATCH/DELETE `/fields/{id}` | Campos personalizados |
| GET/POST | `/lists/{id}/views` · PATCH/DELETE `/views/{id}` | Vistas guardadas |
| POST | `/tasks/{id}/dependencies` · DELETE `/tasks/{id}/dependencies/{otra}` | Dependencias |
| GET | `/tasks/{id}/activity` | Actividad |
| POST | `/tasks/{id}/timer` · POST `/timer/stop` · GET `/timer` | Temporizador |
| POST | `/tasks/{id}/time` · DELETE `/time/{id}` | Registros de tiempo |
| GET | `/inbox?unread=` · GET `/inbox/count` · POST `/inbox/read` | Bandeja |
| GET | `/lists/{id}/dependencies` | Dependencias de una lista (Gantt) |
| GET/POST | `/docs?space_id=&q=` · GET/PATCH/DELETE `/docs/{id}` | Docs (`content` del editor, o `markdown` / `append_markdown`) |
| GET/POST | `/spaces/{id}/sprints` · PATCH/DELETE `/sprints/{id}` · GET `/sprints/{id}/report` | Sprints y burndown |
| GET/POST | `/spaces/{id}/automations` · PATCH/DELETE `/automations/{id}` | Automatizaciones |
| POST | `/tasks/{id}/reminders` · DELETE `/reminders/{id}` | Recordatorios |
| GET/PATCH | `/settings` · POST `/settings/test-notification` | Canales de notificación del usuario |
| GET | `/spaces/{id}/templates` · POST `/tasks/{id}/template` · POST `/lists/{id}/template` | Plantillas |
| POST | `/templates/{id}/apply` · DELETE `/templates/{id}` | Usar o borrar una plantilla |
| GET/POST | `/spaces/{id}/dashboards` · PATCH/DELETE `/dashboards/{id}` | Paneles |
| GET | `/spaces/{id}/stats?list_id=` | Estadísticas para los paneles |
| GET | `/export?format=json\|csv\|markdown&space_id=` | Exportar |
| POST | `/import?dry_run=` · POST `/import/csv?space_id=&list_id=&dry_run=` | Importar una copia de Elyptia o un CSV |
| POST | `/import/clickup/preview` · POST `/import/clickup` · GET `/import/jobs/{id}` | Importar desde ClickUp (en segundo plano) |
| GET | `/rev` | Contador de cambios (para refrescar) |

## Desarrollo

```sh
cargo run -p elyptia-server -- --db /tmp/elyptia-dev.db   # API en :3000
pnpm -C web dev                                         # http://127.0.0.1:5173 con recarga en caliente

cargo test             # núcleo, API HTTP, MCP y escritorio
pnpm -C web test       # utilidades y componentes (Vitest)
pnpm -C web typecheck  # tipos (vue-tsc)
web/e2e/run.sh         # de extremo a extremo en Chrome (ver web/e2e/README.md)
```

## Marcas

Elyptia es un proyecto independiente. No está afiliado, patrocinado ni respaldado por ClickUp ni por
ninguna otra empresa o producto que se mencione aquí. ClickUp, Trello, Asana, Jira, Notion, GitHub,
Claude Code, OpenCode y Codex son marcas de sus respectivos titulares; se nombran solo para indicar
compatibilidad (importar datos o conectar agentes). Elyptia no usa sus logotipos, diseños ni código.

## Licencia

[AGPL-3.0-or-later](LICENSE). Puedes usar, modificar y compartir Elyptia. Si ofreces una versión
modificada a otras personas a través de una red, debes darles su código fuente.
Dependencias de terceros: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
