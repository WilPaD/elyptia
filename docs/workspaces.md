# Workspaces, espacios, roles y permisos

Decisión de diseño de la Fase 0 de la cimentación. Es la referencia para las migraciones y para la
interfaz; se implementa por fases según [ROADMAP.md](ROADMAP.md).

## Jerarquía

```
Workspace
└── Espacio
    ├── Carpetas
    ├── Listas → estados → tareas / subtareas
    ├── Docs
    ├── Campos personalizados
    ├── Sprints
    ├── Vistas guardadas
    ├── Paneles
    ├── Automatizaciones y plantillas
    └── Actividad y tiempo
```

- **Workspace:** entorno de trabajo de nivel superior. Se elige al abrir la app y se puede cambiar.
  Dos workspaces no comparten datos ni aparecen mezclados en ninguna pantalla, búsqueda ni API.
- **Espacio:** lo que hoy ya existe en Elyptia. Agrupa las tareas y su estructura. Todo espacio
  pertenece a un único workspace.
- **Tarea, lista, doc, etc.:** siguen colgando de su espacio, sin cambiar de modelo.

Un usuario puede pertenecer a varios workspaces y cambiar entre ellos. El último workspace usado se
recuerda por usuario y dispositivo.

## Modelo de datos

Se añade una migración nueva; las migraciones publicadas no se tocan (hay una prueba que lo impide).

### Tablas y cambios principales

- `workspaces`: `id`, `name`, `color`, `created_at`. Nombre obligatorio y no vacío.
- `spaces.workspace_id`: `NOT NULL REFERENCES workspaces(id) ON DELETE CASCADE`.
- `workspace_members(workspace_id, user_id, role)`: pertenencia al workspace. Roles:
  - `owner`: todo el workspace, incluidos ajustes y borrado; siempre queda al menos uno.
  - `admin`: gestiona miembros, grupos, permisos y espacios.
  - `member`: usa los espacios a los que tiene acceso.
- Acceso a espacios (`space_access` / evolución de `space_members`):
  - `viewer`: solo consulta.
  - `editor`: trabaja con tareas, docs, vistas, etc.
  - `manager`: además gestiona el espacio, sus miembros y sus ajustes.
  - `owner` y `admin` del workspace tienen acceso completo a todos los espacios del workspace.
  - Un `member` solo ve los espacios con acceso explícito. Los espacios sin acceso son invisibles
    para él, incluso por API, MCP o CLI.
- `workspace_groups(id, workspace_id, name, created_at)` y
  `group_members(group_id, user_id)`: grupos de personas dentro de un workspace.
- `permission_grants`: permisos funcionales por workspace, por ejemplo `git_branches` o
  `spaces.create`. Se pueden conceder a:
  - todo el workspace;
  - un miembro concreto;
  - un grupo.
  - Opcionalmente, un permiso puede limitarse a un espacio cuando tenga sentido.
- Invitaciones: pasan a ser del workspace (rol de workspace y, si se elige, acceso a espacios
  concretos). Siguen siendo enlaces de un solo uso con caducidad.
- Tokens de API: se limitan también por workspace además de por espacios; siguen pudiendo ser de
  solo lectura y caducar.
- Contador de revisión: pasa a ser por workspace para que el sondeo de un workspace no dependa de
  cambios en otro.

### Roles y permisos

- Los **roles** agrupan permisos de base por ámbito: workspace (`owner`, `admin`, `member`) y
  espacio (`viewer`, `editor`, `manager`).
- Los **permisos granulares** se asignan a personas o grupos para funcionalidades concretas.
- Las comprobaciones viven en el núcleo (`require_permission` y equivalentes) y las usan la API, el
  MCP y la CLI. La interfaz oculta o deshabilita lo que el usuario no puede hacer, pero la seguridad
  siempre la aplica el servidor.
- El administrador del servidor sigue siendo independiente del workspace: gestiona cuentas,
  servidor y copias.
- **Implementación actual (fase 5.3):** `workspace_members.all_spaces` indica si un miembro ve todos
  los espacios; los propietarios y administradores del workspace los ven todos siempre. La vista
  `effective_space_members` combina roles de workspace, `all_spaces` y los permisos explícitos de
  `space_members`. Las invitaciones viven en `workspace_invites` y `workspace_invite_spaces` (las
  antiguas por espacio se migraron conservando enlace y caducidad). Cada cuenta nueva tiene su
  propio workspace personal para aislar sus espacios de los del administrador.
- **Implementación actual (fase 5.4):** el catálogo de permisos (`workspace.manage`,
  `members.manage`, `spaces.create`) y las comprobaciones viven en `crates/core/src/permissions.rs`.
  `permission_grants` guarda concesiones por workspace o miembro (los grupos se añadieron en la
  fase 5.5); de momento `spaces.create` es el permiso concedible y da la base para permisos como
  `git.branches`. La API expone `/workspaces/{id}/permissions` y la interfaz oculta las acciones
  (crear espacio, renombrar/eliminar espacio, gestión del equipo) según los permisos efectivos.
- **Implementación actual (fase 5.5):** los grupos viven en `workspace_groups` y `group_members`
  (por workspace, nombre único sin distinguir mayúsculas). Cualquier miembro del workspace puede
  ver los grupos; solo quien tiene `members.manage` los crea, edita o borra. Conceder un permiso a
  un grupo lo heredan sus miembros automáticamente y al eliminarlo se limpian sus concesiones.
- **Implementación actual (fase 5.6):** **Ajustes › Espacio de trabajo** se divide en General,
  Miembros, Grupos, Roles y permisos, Espacios y Zona peligrosa (eliminar solo el propietario y
  nunca el último workspace). Cada espacio tiene **Ajustes** con General, Acceso (miembros e
  invitaciones), Permisos y Desarrollo (próxima integración Git). Editar los ajustes del espacio
  requiere ser su propietario/gestor.

### Grupos

- Un grupo pertenece a un workspace y tiene nombre único en él.
- Su primer uso es asignar permisos; menciones o asignaciones masivas pueden llegar después.
- Un grupo no otorga acceso a espacios por sí mismo: eso lo determinan los permisos y el acceso.

### Invitaciones y acceso a espacios

- Se invita al workspace con un rol (`member` por defecto) y se elige:
  - acceso a todos los espacios existentes (y a los futuros si se marca), o
  - acceso solo a espacios concretos con su nivel (`viewer` o `editor`).
- Un miembro puede ser añadido después a más espacios desde la administración del workspace.
- Al eliminar a alguien del workspace pierde el acceso a todos sus espacios.

## Aislamiento entre workspaces

- **Interfaz:** selector de workspace arriba/barra lateral; al cambiar se reinician store, árbol,
  tareas, búsqueda, bandeja, notificaciones y estado de sincronización. En **Ajustes › Espacio de
  trabajo** (o desde el menú del selector) se gestionan miembros, acceso por espacio e invitaciones.
- **API:** las rutas de datos llevan la cabecera `X-Elyptia-Workspace` y el servidor comprueba la
  pertenencia; nunca se devuelve información de otro workspace.
- **Offline:** la caché de IndexedDB y la cola de cambios se guardan separadas por workspace; lo
  pendiente de un workspace no se sincroniza en otro.
- **Revisiones y tiempo real:** el contador de revisión, los WebSocket de docs y los avisos se
  aíslan por workspace.
- **Agentes y CLI:** eligen workspace (por token, opción o variable de entorno) y respetan sus
  permisos y espacios. Sin contexto de workspace no se hacen operaciones ambiguas.
- **Copias y exportación:** la copia de seguridad del servidor sigue incluyendo todos los
  workspaces; exportar/importar podrá indicar workspace.

## Migración de datos actuales

Todos los datos existentes pasan a un workspace inicial llamado **«Mi espacio de trabajo»**:

- Los espacios actuales conservan su id, sus listas, tareas, docs, historial, tiempo y ajustes.
- Los usuarios que pertenecían a algún espacio pasan a ser miembros del workspace.
- El administrador del servidor (o el primer usuario) queda como `owner` del workspace.
- La pertenencia y los roles actuales de cada espacio se conservan como acceso al espacio:
  `owner` → `manager`, `editor` → `editor`, para no ampliar ni reducir la visibilidad que ya había.
- Las invitaciones pendientes pasan al workspace con acceso al espacio para el que se crearon.
- Los tokens de API existentes quedan limitados al workspace inicial manteniendo sus espacios
  actuales.

La migración es reversible solo restaurando la copia de seguridad; por eso se prueba sobre copias de
bases reales antes de publicar.

## Fases de implementación

1. **Fase 0 (este documento):** modelo acordado.
2. **Fase 1:** tablas `workspaces`, migración de datos actuales y pruebas.
3. **Fase 2:** selector de workspace, contexto en API/MCP/CLI/offline y aislamiento.
4. **Fase 3:** miembros e invitaciones de workspace y acceso por espacio.
5. **Fase 4:** roles, catálogo de permisos y comprobaciones centralizadas.
6. **Fase 5:** grupos de usuarios por workspace.
7. **Fase 6:** paneles de administración del workspace y del espacio.
8. **Fase 7:** pruebas completas, documentación y publicación como `0.2.0`.
9. **Fase posterior:** integración con repositorios Git usando el permiso `git_branches`.

## Recomendaciones adoptadas

- Workspace como nivel superior y espacios dentro.
- Un único workspace inicial para migrar los datos existentes sin romperlos.
- Pertenencia a varios workspaces y selector de cambio.
- Invitación a nivel de workspace con acceso por espacio; espacios privados.
- Roles de workspace + roles de espacio + permisos granulares por persona o grupo.
- Grupos por workspace orientados primero a permisos.
- Comprobaciones centralizadas en el servidor y acciones de la interfaz según permisos.
- Aislamiento de tokens, agentes, búsqueda, bandeja, revisiones y caché offline por workspace.
- Publicación como `0.2.0`.
