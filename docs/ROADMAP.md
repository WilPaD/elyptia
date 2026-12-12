# Roadmap de Orbita

**Visión**: un gestor de proyectos y tareas al estilo de ClickUp, open source (AGPL-3.0) y
autoalojado. Funciona en tu equipo sin servidor y crece a tu propio servidor cuando lo necesites.
Los agentes de código (Claude Code, Codex…) son usuarios de primera clase mediante MCP.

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
- [x] Copias de seguridad (descarga desde la app y `orbita-server backup`; restaurar = reemplazar el archivo)

Pendiente para cuando haya más personas: invitaciones por enlace, gestión de miembros y roles
desde la interfaz (el modelo de datos y los permisos ya están).

## Fase 2: núcleo de ClickUp ✅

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

Mejoras pendientes de la fase 2: campos personalizados por lista o carpeta (hoy son por espacio),
recurrencia "crear copia" además de "reabrir", vista semanal del calendario, mover listas entre
carpetas arrastrando.

## Fase 3: avanzado ✅

- [x] Docs: editor de texto enriquecido (TipTap) con @menciones a tareas; los agentes los leen y
  escriben en Markdown
- [x] Vista Gantt: arrastrar para mover o estirar, flechas de dependencia
- [x] Paneles con widgets y gráficos (SVG propios, sin librerías)
- [x] Sprints, puntos y burndown
- [x] Automatizaciones (disparador → condiciones → acciones), sin cadenas entre ellas
- [x] Recordatorios: bandeja, notificaciones del sistema (escritorio), del navegador, ntfy y Telegram
- [x] Escritorio: captura rápida (atajo global o `orbita-desktop --capture`) e icono en la bandeja
- [x] Plantillas de tareas (con subtareas) y de listas (con estados y tareas)

Mejoras pendientes de la fase 3: edición colaborativa en tiempo real de los docs (Yjs, fase 4),
docs anidados y dentro de listas, más disparadores (fecha de vencimiento alcanzada, a una hora),
recordatorios relativos al vencimiento, widgets configurables (filtros, rangos de fechas) y
cerrar a la bandeja (hoy GNOME no muestra la bandeja sin una extensión).

## Fase 4: en todas partes

- [ ] PWA instalable en el móvil
- [ ] Offline y sincronización local-first (réplica SQLite en el navegador, relojes por campo, Yjs para texto)
- [ ] Mover los datos de "este equipo" a un servidor
- [ ] Importar desde ClickUp (API) y exportar (JSON/CSV/Markdown)
- [ ] Tokens con alcance limitado (solo lectura, solo un espacio)
- [ ] CLI `orbita` para scripts y agentes
