# Roadmap de Elyptia

**Visión**: un gestor de proyectos y tareas libre (AGPL-3.0) y autoalojado, con todo lo que un
equipo pequeño necesita: espacios, listas, vistas, docs, paneles y automatizaciones. Funciona en tu equipo sin servidor y crece a tu propio servidor cuando lo necesites.
Los agentes de código (Claude Code, OpenCode, Codex…) son usuarios de primera clase mediante MCP.

Referencia de arquitectura: [Vasta](https://github.com/ariedotme/vasta), que hace lo mismo para
notas (al estilo de Notion o Capacities). Solo tomamos ideas: Vasta es AGPL y no copiamos su código.

## Principios

- **Un binario y un archivo SQLite**: fácil de instalar, respaldar y mover.
- **El servidor es la fuente de verdad**. La app de escritorio lo ejecuta en tu equipo o se conecta
  a uno remoto.
- **Uso personal primero, preparado para multiusuario**: los datos llevan usuario, pertenencia a
  espacio y autor de cada cambio desde el principio, aunque las pantallas de equipo lleguen después.
- **Agentes como usuarios**: todo lo que hace la interfaz se puede hacer por MCP, y cada cambio
  registra si lo hizo una persona o un agente.
- **Dependencias compatibles con AGPL**: revisar la licencia de cada librería antes de añadirla.

## Fase 0: base ✅

- [x] Licencia AGPL-3.0
- [x] Interfaz migrada a Vue 3 + TypeScript + Vite, incrustada en el binario de Rust
- [x] API versionada (`/api/v1`)
- [x] Tests de la API HTTP y del frontend

## Fase 1: tu propio servidor ✅

- [x] Modelo multiusuario: `users`, `space_members` (roles), autor y "vía agente" en cada cambio
- [x] Cuenta inicial con código de configuración; sesiones con cookie `HttpOnly`
- [x] Tokens de API por agente (revocables por separado; dan acceso completo a la API del usuario)
- [x] MCP por HTTP en `/mcp` (Streamable HTTP + `Authorization: Bearer`); el MCP por stdio se mantiene
- [x] Instrucciones para agentes por espacio
- [x] Imagen Docker (un contenedor, volumen `/data`) y guía de despliegue con HTTPS
- [x] Escritorio con dos modos: "en este equipo" o "conectar a mi servidor"
- [x] Copias de seguridad (descarga desde la app y `elyptia-server backup`; restaurar = reemplazar el archivo)

Lo pendiente de esta fase está en [Mejoras menores](#mejoras-menores).

## Fase 2: gestión de proyectos completa ✅

- [x] Carpetas (espacio → carpeta → lista)
- [x] Campos personalizados (texto, número, fecha, selección, casilla, URL, persona, relación), por espacio
- [x] Responsables
- [x] Vista de tabla editable
- [x] Vista de calendario (arrastrar para cambiar fechas; tareas sin fecha en un panel)
- [x] Filtros, orden, agrupación y vistas guardadas
- [x] Fecha de inicio, tareas recurrentes (se reabren al completarlas) y dependencias (bloquea / bloqueada por)
- [x] Control de tiempo (temporizador y registros)
- [x] Paleta Ctrl/⌘K: buscar, saltar y crear con una línea (`Revisar PR vence:viernes !alta #tag @yo lista:Sprint`)
- [x] Registro de actividad, notificaciones y bandeja de entrada
- [x] Interfaz adaptada a móvil

Lo pendiente de esta fase está en [Mejoras menores](#mejoras-menores).

## Fase 3: avanzado ✅

- [x] Docs: editor de texto enriquecido (TipTap) con @menciones a tareas; los agentes los leen y
  escriben en Markdown
- [x] Vista Gantt: arrastrar para mover o estirar, flechas de dependencia
- [x] Paneles con widgets y gráficos (SVG propios, sin librerías)
- [x] Sprints, puntos y burndown
- [x] Automatizaciones (disparador → condiciones → acciones), sin cadenas entre ellas
- [x] Recordatorios: bandeja, notificaciones del sistema (escritorio), del navegador, ntfy y Telegram
- [x] Escritorio: captura rápida (atajo global o `elyptia-desktop --capture`) e icono en la bandeja
- [x] Plantillas de tareas (con subtareas) y de listas (con estados y tareas)

Lo pendiente de esta fase está en [Mejoras menores](#mejoras-menores).

## Fase 4: en todas partes

Tres etapas, de menor a mayor riesgo: primero lo que da control y herramientas sin tocar el modelo
de datos, después lo que mueve datos dentro y fuera de Elyptia, y al final la sincronización sin
conexión, que es lo más delicado y se apoya en todo lo anterior.

### Etapa 4.1: acceso y herramientas ✅

- [x] Tokens con alcance limitado: solo lectura, solo ciertos espacios y caducidad opcional
  (aplicado igual en la API, el MCP por HTTP y la CLI); un token limitado no gestiona la cuenta
- [x] Registro de uso de cada token (último uso, IP y cliente) en Ajustes › Agentes
- [x] CLI `elyptia` para scripts y agentes: `elyptia tasks`, `elyptia add "… vence:viernes !alta"`,
  `elyptia done 12`, `elyptia doc show 3`, salida en texto o `--json`; usa un token y la dirección
  del servidor, o la base local si se elige

### Etapa 4.2: tus datos, dentro y fuera ✅

- [x] Exportar un espacio o todo: JSON completo (reimportable), CSV de tareas y docs en Markdown (ZIP)
- [x] Importar un export JSON de Elyptia (restaurar o duplicar espacios; nunca sobrescribe)
- [x] Importar desde ClickUp por su API: espacios, carpetas, listas, estados, tareas, subtareas,
  campos personalizados, dependencias, comentarios y docs, con vista previa, progreso y un informe de
  lo que no se pudo traer
- [x] Importar CSV (hojas de cálculo, ClickUp, Trello, Asana…) con vista previa de las columnas
- [x] Mover los datos de «este equipo» a un servidor desde la app de escritorio, conservando
  actividad y fechas, y cambiar después al modo servidor

- [x] Exportar e importar desde la CLI: `elyptia export`, `elyptia import` y `elyptia clickup`
  (con el servidor o la base local)

- [x] Responsables, tiempo registrado y autores de comentarios de otras personas (de ClickUp, de un
  CSV o de otra copia), como **personas sin acceso** que se pueden reclamar poniéndoles contraseña
- [x] Herramienta MCP `import_tasks` para que un agente migre tareas por lotes desde otra herramienta,
  y [guía para migrar desde ClickUp](migrar-desde-clickup.md) (CSV, agente o API)

### Etapa 4.3: móvil y sin conexión ✅

- [x] PWA instalable en el móvil (manifiesto, iconos, pantalla de inicio, atajos) y aviso de
  versión nueva
- [x] Notificaciones push web para los recordatorios (además de ntfy/Telegram), con clave VAPID
  propia y cifrado RFC 8291, sin servicios de terceros
- [x] Trabajo sin conexión, de todo: lo necesario se guarda en IndexedDB en segundo plano; sin red
  se crea, cambia y borra cualquier cosa (espacios, carpetas, listas, estados, campos, tareas,
  comentarios, docs, sprints, vistas, paneles, automatizaciones, tiempo y temporizador), con ids
  provisionales que lo siguiente puede usar; sincronización en orden con resolución por campo en
  las tareas (gana el último cambio) e idempotencia para todas las creaciones
- [x] Docs con edición colaborativa en tiempo real (Yjs): varias personas y los agentes a la vez,
  con cursores; también sin conexión (docs nuevos o existentes, aunque se recargue la página): se
  guardan en el dispositivo y se unen al volver sin duplicar texto
- [x] Indicador de estado de sincronización y de cambios pendientes

Decisiones y pendientes de la 4.3:
- En lugar de una réplica SQLite en el navegador (más de 1 MB de WebAssembly) se guarda en
  IndexedDB lo que ya se ha visto, con la cola de cambios encima. La app de escritorio en «este
  equipo» no lo necesita (la base está en el propio equipo).
- Solo necesitan conexión la cuenta (sesiones, contraseña, tokens), importar y exportar, y activar
  las notificaciones push.
- Cada doc se guarda en el dispositivo por «época» de su estado Yjs: si el servidor lo rehace
  desde cero, la copia anterior se descarta en lugar de mezclar dos historias (duplicaría texto).
- Lo que se guarda para trabajar sin conexión se precarga como mucho cada 10 minutos; un doc o
  una lista creados en otro dispositivo después no están hasta la siguiente precarga.

## Fase 5: workspaces, roles y permisos

Base para la colaboración y para funcionalidades como crear ramas desde una tarea. El modelo está
documentado en [workspaces.md](workspaces.md).

### Fase 5.0: modelo ✅

- [x] Jerarquía Workspace → Espacio → tareas y decisiones de roles, permisos, grupos, invitaciones
  y aislamiento entre workspaces ([workspaces.md](workspaces.md))

### Fase 5.1: workspaces en la base de datos ✅

- [x] Tabla `workspaces`, `spaces.workspace_id`, pertenencia al workspace y migración de los datos
  actuales a un workspace inicial (`0015_workspaces.sql`)
- [x] Pruebas de migración con copias de bases reales y conservación de la visibilidad actual

### Fase 5.2: selector y aislamiento ✅

- [x] Selector de workspace al abrir la app, crear/cambiar/renombrar y recordar el último usado
- [x] API, MCP, CLI, búsqueda, bandeja y caché offline aislados por workspace

### Fase 5.3: miembros e invitaciones ✅

- [x] Miembros e invitaciones a nivel de workspace (roles, «todos los espacios» o espacios concretos)
- [x] Acceso por espacio conservando la visibilidad actual; espacios privados de hecho para miembros sin acceso

### Fase 5.4: roles y permisos ✅

- [x] Roles de workspace (`owner`/`admin`/`member`) y de espacio (`owner`/`editor`); catálogo de
  permisos y comprobaciones centralizadas en el servidor (`require_permission`, `has_permission`)
- [x] Permisos concedibles por workspace o miembro (`permission_grants`, p. ej. `spaces.create`)
- [x] Corrección de permisos de edición de espacio (`update_space` solo propietario/gestor) y
  acciones de la interfaz ocultas según permisos

### Fase 5.5: grupos de usuarios ✅

- [x] Grupos por workspace (nombre y miembros) y asignación de permisos a grupos

### Fase 5.6: paneles administrativos ✅

- [x] Ajustes del workspace (General, Miembros, Grupos, Roles y permisos, Espacios, Zona peligrosa)
- [x] Ajustes del espacio (General, Acceso, Permisos y Desarrollo como próxima fase)

### Fase 5.7: cierre ✅

- [x] Pruebas completas (incluidas las 13 suites de extremo a extremo en Chrome), documentación y
  publicación como `0.2.0`

## Mejoras menores

Pendientes de las fases anteriores. Se pueden intercalar entre las etapas de la fase 4.

**Equipo** (para cuando haya más personas; el modelo de datos y los permisos ya están)
- [x] Invitaciones por enlace (un solo uso, con caducidad), también para que una persona importada
  reclame su cuenta con sus tareas
- [x] Gestión de miembros y roles desde la interfaz (pestaña Miembros del espacio)

**Tareas y vistas**
- [x] Campos personalizados por lista o carpeta (además de por espacio)
- [x] Recurrencia «crear copia» (con sus subtareas) además de «reabrir»
- [x] Vista semanal del calendario
- [x] Mover listas entre carpetas (y espacios) arrastrando

**Docs**
- [x] Docs anidados (páginas dentro de páginas) y docs dentro de listas

**Automatizaciones y recordatorios**
- [x] Más disparadores: se acerca o llega la fecha límite, y programadas (cada día, ciertos días de la
  semana, un día del mes o una vez, a una hora), con la acción «crear tarea»
- [x] Recordatorios relativos al vencimiento («1 día antes, a las 9:00»): siguen a la fecha si cambia
  y vuelven cuando la tarea se repite

**Paneles**
- [x] Widgets configurables: título, tamaño, lista, responsable, etiqueta, prioridad y rango
  (semanas de completadas, días de tiempo registrado)

**Escritorio**
- [x] Cerrar a la bandeja: la app sigue en segundo plano (recordatorios) y vuelve desde la bandeja o
  abriéndola otra vez (también en GNOME sin bandeja); se puede desactivar en el menú Elyptia
- [x] Icono de la bandeja oscuro en paneles claros: automático según el escritorio y el tema, o a mano

## Instaladores para Linux

Hoy `cargo tauri build` ya genera `.deb`, `.rpm` y AppImage de la app de escritorio, pero no se han
probado en otras distribuciones ni se publican. Objetivo: instalar Elyptia en cualquier Linux sin
compilar.

- [x] Imagen Docker publicada en `ghcr.io/wilpad/elyptia` (amd64 y arm64) y `compose.yml` para
  probar la web en Windows, Mac o Linux con `docker compose up`
- [ ] Probar los paquetes `.deb` (Debian, Ubuntu), `.rpm` (Fedora, openSUSE) y AppImage en
  máquinas limpias: dependencias (WebKitGTK, libappindicator), icono, entrada del menú y desinstalación
- [ ] Flatpak (Flathub): funciona en casi todas las distribuciones y se actualiza solo
- [ ] Paquete para Arch Linux (AUR: `elyptia-bin`)
- [ ] Paquetes del servidor: `elyptia-server`, `elyptia` (CLI) y `elyptia-mcp` como `.deb`/`.rpm` con
  un servicio de systemd y usuario propio, además de la imagen Docker
- [x] Compilación automática de los instaladores al publicar una versión (etiqueta `v…`): Linux
  x86_64 y aarch64, Windows y Mac (Apple Silicon e Intel), con instalador y versión portable, y sumas
  SHA-256 (`.github/workflows/release.yml`)
- [ ] Probar a fondo las versiones de Windows y Mac (hoy compilan, pero son experimentales)
- [ ] Firma de código en Windows y Mac (sin ella, SmartScreen y Gatekeeper avisan al abrir la app)
- [ ] Aviso de versión nueva en la app de escritorio (y actualización automática en AppImage)
- [ ] Guía de instalación por distribución en el README
- [ ] Incluir en los instaladores los textos completos de las licencias de las dependencias
  (MIT/Apache lo exigen al distribuir binarios), generados con `cargo about` y para la web
- [x] Identificador propio de la app: `io.github.wilpad.Elyptia` (migra los ajustes y datos de
  `app.orbita.desktop`, de cuando el proyecto se llamaba «Orbita»)
