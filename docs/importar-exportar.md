# Importar y exportar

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

Para traer tus datos de ClickUp paso a paso: [migrar-desde-clickup.md](migrar-desde-clickup.md).
