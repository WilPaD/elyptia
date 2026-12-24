# Elyptia

Gestor de proyectos y tareas libre (AGPL-3.0) y autoalojado, que funciona sin conexión y con tus
agentes de código. En tu equipo o en tu propio servidor.

## Índice

- [Qué hace](#qué-hace)
- [Roadmap](#roadmap)
- [Probarlo con Docker](#probarlo-con-docker)
- [App de escritorio](#app-de-escritorio)
- [Agentes de código (MCP)](#agentes-de-código-mcp)
- [CLI](#cli)
- [Compilar](#compilar)
- [Documentación](#documentación)
- [Licencia](#licencia)

## Qué hace

- **Organiza** en espacios de trabajo (workspaces) → espacios → carpetas, listas, tareas y subtareas.
- **Vistas** de lista, tablero Kanban, tabla, calendario y Gantt, con filtros y vistas guardadas.
- **Tareas** con responsables, fechas, repetición, campos personalizados, dependencias y control de tiempo.
- **Docs** con edición en tiempo real y menciones a tareas.
- **Sprints, paneles, automatizaciones y plantillas.**
- **Recordatorios** en la app, el escritorio, el móvil (push), ntfy o Telegram.
- **Sin conexión**: se puede crear y cambiar de todo sin red, y se sincroniza al volver.
- **Equipo**: varios espacios de trabajo aislados, con miembros, roles, permisos y grupos; invitaciones por enlace al espacio de trabajo y acceso a espacios concretos o a todos.
- **Agentes de código** (Claude Code, OpenCode, Codex…) trabajan con tus tareas por MCP.
- **Importar**: por el momento solo puedes importar desde ClickUp.

Funciona como **app de escritorio**, como **web instalable** (PWA) en el ordenador y en el móvil,
y como **servidor** (un contenedor Docker con un archivo SQLite).

## Roadmap

```mermaid
timeline
    title Roadmap de Elyptia
    Fases 0–1 · Base y servidor ✅ : Vue 3 + TypeScript : API /api/v1 y tests : Cuentas, sesiones y tokens : Docker con HTTPS : Escritorio local o remoto
    Fases 2–3 · Gestión completa ✅ : Tabla, calendario y filtros : Campos, dependencias y tiempo : Docs colaborativos : Gantt, paneles y sprints : Automatizaciones y recordatorios
    Fases 4–5 · En todas partes ✅ : CLI y agentes MCP : Importar y exportar : PWA offline y push : Workspaces, roles y grupos
    Próximo · Instaladores 🚧 : Flatpak, AUR y paquetes : Firma en Windows y Mac : Aviso de versión nueva
```

Detalle de cada fase y tareas pendientes: [docs/ROADMAP.md](docs/ROADMAP.md).

## Probarlo con Docker

En Windows, Mac o Linux, sin compilar nada. Hace falta
[Docker Desktop](https://www.docker.com/products/docker-desktop/) (o Docker en Linux).

1. Descarga [`compose.yml`](compose.yml) en una carpeta y, si quieres, cambia `TZ` por tu zona
   horaria.
2. En esa carpeta, en una terminal:
   ```sh
   docker compose up -d
   docker compose logs elyptia
   ```
3. Abre http://localhost:3000 y crea tu cuenta con el **código de configuración** que muestra el
   registro.

Para actualizar: `docker compose pull` y `docker compose up -d`. Para un servidor con dominio y
HTTPS (necesario para instalarla en el móvil y recibir avisos push): [docs/deploy.md](docs/deploy.md).

## App de escritorio

La primera vez pregunta dónde guardar tus tareas: **en este equipo** (sin servidor ni cuentas) o
**en tu servidor**. Incluye captura rápida (`Ctrl+Shift+Espacio`), icono en la bandeja y
recordatorios del sistema. Más en [docs/escritorio.md](docs/escritorio.md).

**Descargas**: en [Versiones](https://github.com/WilPaD/elyptia/releases), con instalador o en versión
portable (sin instalar):

- **Linux**: `.deb`, `.rpm` y AppImage (x86_64 y ARM64).
- **Windows** y **Mac** (Apple Silicon e Intel): **experimentales**, todavía sin probar a fondo y sin
  firma (el sistema avisa al abrirlas; las notas de cada versión explican cómo seguir). Si prefieres
  esperar, usa la web con [Docker](#probarlo-con-docker).

## Agentes de código (MCP)

En la app, **Ajustes › Agentes › Crear token**: te da el comando listo para tu agente. Por ejemplo:

```sh
claude mcp add --transport http elyptia https://tu-servidor/mcp \
  --header "Authorization: Bearer ely_…"
```

Cada cambio queda firmado con el nombre del agente. Los tokens pueden ser de solo lectura,
limitados a algunos espacios y con caducidad. Más en [docs/agentes.md](docs/agentes.md).

## CLI

```sh
elyptia login https://tu-servidor       # o: elyptia login --local
elyptia add "Revisar PR vence:viernes !alta #backend @yo"
elyptia tasks --mine
elyptia done 12
```

Más en [docs/cli.md](docs/cli.md).

## Compilar

Requiere Rust, Node.js 24+ y pnpm (en Linux, además, las bibliotecas de WebKitGTK).

```sh
pnpm -C web install && pnpm -C web build
cargo run --release -p elyptia-desktop   # app de escritorio
cargo run --release -p elyptia-server    # servidor en http://127.0.0.1:3000
```

Requisitos completos, estructura del código y pruebas: [docs/desarrollo.md](docs/desarrollo.md).

## Documentación

| Documento | Contenido |
|---|---|
| [deploy.md](docs/deploy.md) | Servidor: Docker, HTTPS, copias de seguridad, administración |
| [escritorio.md](docs/escritorio.md) | App de escritorio: modos, bandeja, captura rápida, segundo plano |
| [agentes.md](docs/agentes.md) | MCP por HTTP y local, tokens y herramientas |
| [cli.md](docs/cli.md) | Todas las órdenes de la CLI |
| [importar-exportar.md](docs/importar-exportar.md) | Formatos y qué se importa |
| [seguridad.md](docs/seguridad.md) | Contraseñas, sesiones, tokens y permisos |
| [workspaces.md](docs/workspaces.md) | Modelo de workspaces, espacios, roles, permisos y grupos |
| [api.md](docs/api.md) | API REST v1 |
| [desarrollo.md](docs/desarrollo.md) | Compilar, estructura y pruebas |
| [ROADMAP.md](docs/ROADMAP.md) | Lo hecho y lo que viene |

## Licencia

Licencia [AGPL-3.0-or-later](LICENSE): puedes usar, modificar y compartir Elyptia; si ofreces una
versión modificada a otras personas a través de una red, debes darles su código fuente.
Dependencias de terceros: [THIRD_PARTY_NOTICES.md](THIRD_PARTY_NOTICES.md).
