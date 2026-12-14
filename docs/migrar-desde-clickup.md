# Traer tus tareas de ClickUp a Elyptia

Elyptia no se sincroniza con ClickUp: la importación es de una sola vez, y lo importado es
independiente desde ese momento. Hay tres caminos; elige según lo que tengas a mano.

| Camino | Qué necesitas | Qué trae |
|---|---|---|
| **1. Un CSV exportado de ClickUp** | Solo el archivo | Listas y carpetas, estados, subtareas, prioridad, fechas, etiquetas, responsables, tiempo registrado y comentarios |
| **2. Un agente con los dos MCP** | Claude Code, OpenCode… con el MCP de ClickUp y el de Elyptia | Lo que el agente pueda leer de ClickUp, con su criterio (filtrar, limpiar, reorganizar) |
| **3. El importador por API** | Un token personal de ClickUp (`pk_…`) | Todo lo anterior, más campos personalizados, dependencias y docs |

En los tres casos, las personas de ClickUp que no tienen cuenta en tu Elyptia se añaden como
**personas sin acceso**: aparecen como responsables, en el tiempo registrado y como autoras de
comentarios, pero no pueden entrar. Si un día alguien necesita acceso, ponle contraseña:

```sh
elyptia-server user passwd ana.perez
```

Nada de lo importado envía notificaciones ni dispara automatizaciones, y todo queda firmado
«vía Importación…» en la actividad.

## 1. Con un CSV exportado de ClickUp

1. En ClickUp, exporta las tareas a CSV: desde una vista de lista o tabla (menú de la vista ›
   *Export* › CSV) o todo el workspace (*Settings › Import/Export*; solo propietarios y
   administradores). Los menús de ClickUp pueden cambiar de nombre.
2. En Elyptia, **Ajustes › Importar y exportar › Elegir archivo**, elige el espacio de destino y
   revisa la vista previa: qué columna se importa como qué, las listas y estados nuevos y las
   personas sin acceso que se crearán. O desde la terminal:

   ```sh
   elyptia import tareas.csv --space Trabajo --dry-run   # vista previa
   elyptia import tareas.csv --space Trabajo
   ```

Se reconocen las columnas de ClickUp (*Task ID*, *Task Name*, *Task Content*, *Status*,
*Priority*, *Due Date*, *Start Date*, *Tags*, *Assignees*, *List Name*, *Folder Name*,
*Parent ID*, *Date Created*, *Date Closed*, *Time Spent*, *Comments*…) y las de otras
herramientas o una hoja de cálculo, en español o en inglés. Las columnas que coinciden con un
campo personalizado del espacio se rellenan: si quieres conservar un campo de ClickUp, créalo
antes en el espacio con el mismo nombre. *Space Name* se ignora: si exportas varios espacios,
impórtalos uno a uno o en el mismo espacio de Elyptia.

## 2. Con un agente y los dos MCP

Conecta tu agente al MCP de Elyptia (Ajustes › Agentes, ver el [README](../README.md#agentes-mcp))
y a un servidor MCP de ClickUp. La herramienta `import_tasks` de Elyptia recibe hasta 2000 tareas
por llamada, con su lista, estado, responsables, tiempo y comentarios, y tiene una vista previa
(`dry_run`). Un prompt para empezar:

```text
Quiero traer a Elyptia las tareas de mi espacio «Marketing» de ClickUp. Usa el MCP de ClickUp
para leerlas y el de Elyptia para importarlas:

1. Lee las listas (con su carpeta) y todas las tareas, incluidas las cerradas y las subtareas,
   con su estado, prioridad, fechas, etiquetas, responsables, tiempo registrado y comentarios.
2. En Elyptia, crea un espacio «Marketing» con create_space (o dime si prefieres uno existente).
3. Llama a import_tasks con dry_run: true. Cada tarea con key = su id de ClickUp, parent = el
   id de su tarea padre, list y folder por nombre, status por nombre, completed_at si está
   cerrada, assignees por nombre, time en minutos (con person y date) y comments con su autor y
   fecha. Enséñame el resumen: listas y estados nuevos, personas sin acceso y avisos.
4. Si te doy el visto bueno, repite la llamada sin dry_run. Si son más de 2000 tareas, divide
   por listas y manda cada subtarea en la misma llamada que su padre (o con parent_id, usando
   los ids que devuelve el informe).
5. No importes dos veces lo mismo: si una llamada falla a medias, dime qué se importó antes
   de reintentar.
```

Este camino sirve también para Trello, Jira, Asana, Notion o cualquier otra herramienta para la
que tu agente tenga un MCP o una API.

## 3. Con el importador por API

En **Ajustes › Importar y exportar › Desde ClickUp**, pega un token personal de ClickUp
(*Settings › Apps › API Token*, empieza por `pk_`), elige los espacios y si quieres comentarios
y docs. O desde la terminal:

```sh
elyptia clickup                                # muestra tus espacios de ClickUp
elyptia clickup --spaces "Marketing, Ventas"   # los importa (o --spaces todos)
```

Elyptia usa el token solo durante la importación (no lo guarda) y va a un ritmo de unas 100
peticiones por minuto, el límite de ClickUp: un espacio grande puede tardar varios minutos.
Al terminar, un informe dice qué no se pudo traer (p. ej. campos de fórmula).
