# API REST v1

Todas las rutas cuelgan de `/api/v1` y requieren sesión (cookie) o `Authorization: Bearer <token>`,
salvo `health` y `auth/*`. Los errores devuelven `{"error": "…"}` con 400, 401, 403, 404 o 429.

Las rutas de datos trabajan en el workspace indicado en la cabecera `X-Elyptia-Workspace: <id>`
(si falta, el primero del usuario). Un usuario solo puede usar workspaces de los que es miembro;
los datos de otros workspaces no se ven ni se modifican. La exportación directa admite además
`workspace_id=` en la URL.

| Método | Ruta | |
|---|---|---|
| GET/POST | `/workspaces` · PATCH/DELETE `/workspaces/{id}` | Lista, crea (con su espacio inicial), renombra o elimina workspaces (solo propietario y si queda otro) |
| GET/POST | `/workspaces/{id}/members` · PATCH/DELETE `/workspaces/{id}/members/{userId}` | Miembros del workspace, rol (`owner`/`admin`/`member`), acceso a todos o a espacios concretos (`all_spaces`, `space_ids`) |
| GET/POST | `/workspaces/{id}/invites` · DELETE `/invites/{id}` | Invitaciones por enlace al workspace (rol, todos o espacios concretos) |
| GET/POST | `/workspaces/{id}/groups` · PATCH/DELETE `/workspaces/{id}/groups/{groupId}` | Grupos de usuarios del workspace (`name`, `member_ids`) |
| GET | `/workspaces/{id}/permissions` | Catálogo de permisos y concesiones del workspace |
| PUT | `/workspaces/{id}/permissions/{permission}` | Concede un permiso concedible a todo el equipo, a miembros o a grupos (`all_members`, `member_ids`, `group_ids`) |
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
