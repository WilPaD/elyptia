# Agentes (MCP)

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

Herramientas: `list_spaces`, `list_workspaces`, `create_space`, `create_folder`, `create_list`,
`list_tasks`,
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

**Workspaces**: el MCP trabaja en un workspace a la vez. Por HTTP se elige con la cabecera
`X-Elyptia-Workspace: <id>` (si falta, el primero del usuario); por stdio con `--workspace` o
`ELYPTIA_WORKSPACE`. `list_workspaces` devuelve los disponibles con su rol.
