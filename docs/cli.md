# CLI `elyptia`

Tus tareas desde la terminal, para ti, tus scripts y tus agentes. Usa las mismas herramientas que el
MCP, así que entiende nombres de estado, `me`, sprints, etc.

```sh
cargo install --path crates/cli          # o usa target/release/elyptia

elyptia login https://elyptia.example.org  # pide un token (Ajustes › Agentes)
elyptia login --local                     # o la base de este equipo (modo «en este equipo»)

elyptia workspace list                    # workspaces disponibles y el seleccionado
elyptia workspace use 2                   # elegir workspace (id o nombre)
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
`--server`/`--token`), `--workspace`/`ELYPTIA_WORKSPACE` para elegir workspace, y
`--local`/`ELYPTIA_DB` para la base local. El token se guarda en
`~/.config/elyptia/cli.json` (permisos 600). La base local solo se usa si la eliges.
