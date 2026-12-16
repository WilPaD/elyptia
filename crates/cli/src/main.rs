//! `elyptia`: tus tareas desde la terminal, para ti, tus scripts y tus agentes.
//!
//! Trabaja con un servidor (MCP por HTTP con un token: `elyptia login`) o con la base de datos de
//! este equipo (`--local`, la misma que usa la app de escritorio en modo «en este equipo»).
//! Todas las órdenes aceptan `--json` para obtener la salida tal cual.

mod backend;
mod config;
mod quick;
mod transfer;

use std::io::{IsTerminal, Read, Write};
use std::path::PathBuf;

use anyhow::{anyhow, bail, Context};
use backend::Backend;
use clap::{Parser, Subcommand};
use serde_json::{json, Map, Value};

#[derive(Parser)]
#[command(name = "elyptia", version, about = "Tus tareas de Elyptia desde la terminal", after_help = EXAMPLES)]
struct Cli {
    /// Salida en JSON (para scripts y agentes).
    #[arg(long, global = true)]
    json: bool,
    /// Usar la base de datos de este equipo en lugar del servidor.
    #[arg(long, global = true)]
    local: bool,
    /// Archivo de la base local (implica --local).
    #[arg(long, global = true, env = "ELYPTIA_DB", value_name = "ARCHIVO")]
    db: Option<PathBuf>,
    /// Servidor (en lugar del guardado con `elyptia login`).
    #[arg(long, global = true, env = "ELYPTIA_URL", value_name = "URL")]
    server: Option<String>,
    /// Token de API (en lugar del guardado).
    #[arg(long, global = true, env = "ELYPTIA_TOKEN", value_name = "TOKEN", hide_env_values = true)]
    token: Option<String>,
    /// Id del workspace a usar (si no, el guardado con `elyptia workspace use` o el primero).
    #[arg(long, global = true, env = "ELYPTIA_WORKSPACE", value_name = "ID")]
    workspace: Option<i64>,
    #[command(subcommand)]
    cmd: Cmd,
}

const EXAMPLES: &str = "Ejemplos:
  elyptia login https://elyptia.example.org      Conectar (pide el token)
  elyptia add \"Revisar PR vence:viernes !alta #backend @yo\"
  elyptia tasks --mine                          Lo tuyo pendiente
  elyptia tasks --list Sprint --status \"En progreso\"
  elyptia done 12 13                            Completar tareas
  elyptia comment 12 \"Hecho, ver PR #42\"
  elyptia doc show 3 > plan.md                  Un doc en Markdown
  echo \"- [ ] Nueva idea\" | elyptia doc append 3 -
  elyptia export --space Trabajo                Copia de un espacio (JSON)
  elyptia export --format csv -o tareas.csv     Todas las tareas en CSV
  elyptia import copia.json --dry-run           Ver qué se importaría
  elyptia import tareas.csv --list Pendientes   Tareas de una hoja de cálculo
  elyptia clickup                               Qué hay en ClickUp (pide el token)
  elyptia call get_stats '{\"space_id\": 1}'     Cualquier herramienta MCP";

#[derive(Subcommand)]
enum Cmd {
    /// Conecta con un servidor de Elyptia y guarda el token (o elige la base de este equipo).
    Login {
        /// Dirección del servidor, p. ej. https://elyptia.example.org
        #[arg(required_unless_present = "local_mode")]
        server: Option<String>,
        /// Usar siempre la base de datos de este equipo (la de la app en modo «en este equipo»)
        #[arg(long = "local", id = "local_mode", conflicts_with = "server")]
        local_mode: bool,
    },
    /// Olvida el servidor y el token guardados.
    Logout,
    /// Con quién y dónde estás conectado.
    #[command(visible_alias = "estado")]
    Status,
    /// Elige la lista donde `elyptia add` crea las tareas.
    #[command(visible_alias = "usar")]
    Use {
        /// Lista (nombre o id)
        list: String,
    },
    /// Espacios, carpetas y listas (con sus estados).
    #[command(visible_alias = "espacios")]
    Spaces,
    /// Workspaces (entornos de trabajo): lista o elige en cuál trabajar.
    #[command(visible_alias = "workspaces")]
    Workspace {
        #[command(subcommand)]
        cmd: Option<WorkspaceCmd>,
    },
    /// Lista o busca tareas (por defecto, sin las terminadas).
    #[command(visible_alias = "tareas", visible_alias = "ls")]
    Tasks {
        /// Lista (nombre o id)
        #[arg(long, short)]
        list: Option<String>,
        /// Espacio (id)
        #[arg(long)]
        space: Option<i64>,
        /// Solo las asignadas a ti
        #[arg(long, short)]
        mine: bool,
        /// Estado (nombre)
        #[arg(long, short)]
        status: Option<String>,
        /// Texto en título o descripción
        #[arg(long, short = 'q')]
        search: Option<String>,
        /// Que venzan hasta esta fecha (hoy, viernes, 20/12…)
        #[arg(long)]
        due: Option<String>,
        /// Incluir las terminadas
        #[arg(long, short)]
        all: bool,
        #[arg(long, default_value_t = 100)]
        limit: i64,
    },
    /// Detalle de una tarea.
    #[command(visible_alias = "ver")]
    Show { id: i64 },
    /// Crea una tarea con una línea: «título vence:viernes !alta #etiqueta @yo lista:Nombre repite:semanal».
    #[command(visible_alias = "nueva")]
    Add {
        /// Texto de la tarea
        #[arg(required = true, num_args = 1..)]
        text: Vec<String>,
        /// Lista (nombre o id); si no, la de `lista:`, la elegida con `elyptia use` o la primera
        #[arg(long, short)]
        list: Option<String>,
        /// Descripción (Markdown; «-» la lee de la entrada estándar)
        #[arg(long, short)]
        description: Option<String>,
        /// Crearla como subtarea de esta tarea
        #[arg(long)]
        parent: Option<i64>,
    },
    /// Completa una o varias tareas.
    #[command(visible_alias = "hecha")]
    Done {
        #[arg(required = true)]
        ids: Vec<i64>,
    },
    /// Cambia campos de una tarea.
    #[command(visible_alias = "editar")]
    Edit {
        id: i64,
        #[arg(long)]
        title: Option<String>,
        /// Estado (nombre)
        #[arg(long)]
        status: Option<String>,
        /// urgente, alta, normal, baja o ninguna
        #[arg(long)]
        priority: Option<String>,
        /// Fecha límite (hoy, viernes, 20/12…; «no» la quita)
        #[arg(long)]
        due: Option<String>,
        /// Fecha de inicio («no» la quita)
        #[arg(long)]
        start: Option<String>,
        /// Etiquetas separadas por comas (reemplazan las actuales)
        #[arg(long)]
        tags: Option<String>,
        /// Responsables separados por comas («me» = tú; reemplazan los actuales)
        #[arg(long)]
        assign: Option<String>,
        #[arg(long)]
        points: Option<f64>,
        /// Sprint (nombre, id o «current»; «no» lo quita)
        #[arg(long)]
        sprint: Option<String>,
        /// Descripción («-» la lee de la entrada estándar)
        #[arg(long)]
        description: Option<String>,
    },
    /// Añade un comentario («-» lo lee de la entrada estándar).
    #[command(visible_alias = "comentar")]
    Comment {
        id: i64,
        #[arg(required = true, num_args = 1..)]
        text: Vec<String>,
    },
    /// Elimina una tarea (y sus subtareas).
    #[command(visible_alias = "borrar")]
    Rm {
        id: i64,
        /// No pedir confirmación
        #[arg(long, short)]
        yes: bool,
    },
    /// Notificaciones de la bandeja.
    #[command(visible_alias = "bandeja")]
    Inbox {
        /// Incluir las leídas
        #[arg(long, short)]
        all: bool,
        /// Marcarlas como leídas
        #[arg(long)]
        mark_read: bool,
    },
    /// Docs: listar, ver, crear y ampliar (en Markdown).
    #[command(subcommand)]
    Doc(DocCmd),
    /// Temporizador: `elyptia timer start 12`, `elyptia timer stop`.
    #[command(subcommand)]
    Timer(TimerCmd),
    /// Registra tiempo: `elyptia log 12 1h30m`, `elyptia log 12 45`.
    Log {
        id: i64,
        /// Minutos («45»), «1h30m» o «1:30»
        duration: String,
        #[arg(long)]
        note: Option<String>,
    },
    /// Exporta un espacio o todo: json (copia completa, reimportable), csv (tareas) o markdown
    /// (docs en un ZIP). Sin -o, en la terminal se guarda con el nombre propuesto; en una tubería
    /// sale por la salida estándar.
    Export {
        /// Espacio (id o nombre); sin él, todo
        #[arg(long)]
        space: Option<String>,
        #[arg(long, short, default_value = "json", value_parser = transfer::FORMATS)]
        format: String,
        /// Archivo o carpeta de destino («-» para la salida estándar)
        #[arg(long, short)]
        output: Option<PathBuf>,
    },
    /// Importa una copia de Elyptia (.json) o tareas en CSV (.csv). Nunca sobrescribe: crea
    /// espacios nuevos (JSON) o tareas nuevas (CSV).
    Import {
        /// Archivo («-» para la entrada estándar, con --format)
        file: String,
        /// json o csv (por defecto, según la extensión)
        #[arg(long, value_parser = ["json", "csv"])]
        format: Option<String>,
        /// CSV: espacio donde crear las tareas (id o nombre)
        #[arg(long)]
        space: Option<String>,
        /// CSV: todas las tareas a esta lista; sin ella se usa la columna «Lista»
        #[arg(long)]
        list: Option<String>,
        /// Solo mostrar qué se importaría, sin guardar nada
        #[arg(long)]
        dry_run: bool,
    },
    /// Importa desde ClickUp con un token personal (pk_…, en ClickUp › Ajustes › Apps). Sin
    /// --spaces muestra qué hay para elegir.
    Clickup {
        /// Token de ClickUp (si no, se pide)
        #[arg(long = "clickup-token", id = "clickup_token", env = "CLICKUP_TOKEN", hide_env_values = true)]
        token: Option<String>,
        /// Espacios de ClickUp a importar (ids o nombres separados por comas, o «todos»)
        #[arg(long)]
        spaces: Option<String>,
        /// Sin los comentarios de las tareas
        #[arg(long)]
        no_comments: bool,
        /// Sin los docs
        #[arg(long)]
        no_docs: bool,
    },
    /// Herramientas MCP disponibles con este token.
    Tools,
    /// Llama a cualquier herramienta MCP con argumentos JSON.
    Call {
        tool: String,
        /// Argumentos en JSON («-» los lee de la entrada estándar)
        #[arg(default_value = "{}")]
        args: String,
    },
}

#[derive(Subcommand)]
enum DocCmd {
    /// Docs (de un espacio o de todos), o búsqueda en su texto.
    #[command(visible_alias = "ls")]
    List {
        #[arg(long)]
        space: Option<i64>,
        #[arg(long, short = 'q')]
        search: Option<String>,
    },
    /// Un doc en Markdown.
    Show { id: i64 },
    /// Crea un doc a partir de Markdown («-» lo lee de la entrada estándar).
    New {
        #[arg(long)]
        space: i64,
        title: String,
        /// Archivo Markdown o «-»
        #[arg(long, short)]
        file: Option<String>,
    },
    /// Añade Markdown al final de un doc («-» lo lee de la entrada estándar).
    Append {
        id: i64,
        #[arg(required = true, num_args = 1..)]
        text: Vec<String>,
    },
}

#[derive(Subcommand)]
enum TimerCmd {
    Start { id: i64 },
    Stop,
}

#[derive(Subcommand)]
enum WorkspaceCmd {
    /// Lista tus workspaces y marca el seleccionado.
    List,
    /// Selecciona el workspace en el que trabajarán los próximos comandos.
    Use {
        /// Id o nombre del workspace
        workspace: String,
    },
}

#[tokio::main]
async fn main() {
    // Con `| head` y similares, terminar en silencio en lugar de fallar al escribir.
    #[cfg(unix)]
    unsafe {
        libc::signal(libc::SIGPIPE, libc::SIG_DFL);
    }
    let cli = Cli::parse();
    if let Err(e) = run(cli).await {
        eprintln!("elyptia: {e:#}");
        std::process::exit(1);
    }
}

async fn run(cli: Cli) -> anyhow::Result<()> {
    let json_out = cli.json;
    match &cli.cmd {
        Cmd::Login { server: Some(server), .. } => return login(server, cli.token.as_deref()).await,
        Cmd::Login { server: None, .. } => {
            let backend = Backend::local(cli.db.clone(), None).await?;
            let mut cfg = config::load();
            if !cfg.local {
                cfg.default_list = None;
            }
            cfg = config::Config { local: true, default_list: cfg.default_list, ..Default::default() };
            config::save(&cfg)?;
            println!("La CLI usará la {}.", backend.describe());
            return Ok(());
        }
        Cmd::Logout => {
            config::save(&config::Config::default())?;
            println!("Sesión de la CLI cerrada (token olvidado).");
            return Ok(());
        }
        _ => {}
    }
    let backend = pick_backend(&cli).await?;
    let out = Output { json: json_out };

    match cli.cmd {
        Cmd::Login { .. } | Cmd::Logout => unreachable!(),
        Cmd::Status => {
            let (name, username) = backend.whoami().await?;
            if json_out {
                return out.json(&json!({ "user": username, "name": name, "backend": backend.describe() }));
            }
            println!("{name} (@{username}) · {}", backend.describe());
            if let Some(id) = config::load().default_list {
                println!("Lista por defecto para «elyptia add»: {id}");
            }
        }
        Cmd::Use { list } => {
            let spaces = backend.call("list_spaces", json!({})).await?;
            let (id, name) = resolve_list(&spaces, &list)?;
            let mut c = config::load();
            c.default_list = Some(id);
            config::save(&c)?;
            println!("Las tareas nuevas irán a «{name}» ({id}).");
        }
        Cmd::Spaces => {
            let v = backend.call("list_spaces", json!({})).await?;
            if json_out {
                return out.json(&v);
            }
            print_spaces(&v);
        }
        Cmd::Workspace { cmd } => {
            let v = backend.call("list_workspaces", json!({})).await?;
            let list = v["workspaces"].as_array().cloned().unwrap_or_default();
            let selected = cli.workspace.or_else(|| config::load().workspace);
            match cmd {
                None | Some(WorkspaceCmd::List) => {
                    if json_out {
                        return out.json(&json!({ "workspaces": list, "selected": selected }));
                    }
                    for w in &list {
                        let id = w["id"].as_i64().unwrap_or_default();
                        let mark = if selected == Some(id) || (selected.is_none() && list.first() == Some(w)) { "*" } else { " " };
                        println!(
                            "{mark} {id}  {} ({})",
                            w["name"].as_str().unwrap_or_default(),
                            w["role"].as_str().unwrap_or("member")
                        );
                    }
                }
                Some(WorkspaceCmd::Use { workspace }) => {
                    let id = match workspace.trim().parse::<i64>() {
                        Ok(id) => id,
                        Err(_) => list
                            .iter()
                            .find(|w| w["name"].as_str().is_some_and(|n| n.eq_ignore_ascii_case(workspace.trim())))
                            .and_then(|w| w["id"].as_i64())
                            .ok_or_else(|| anyhow!("no existe el workspace «{workspace}»"))?,
                    };
                    let Some(found) = list.iter().find(|w| w["id"].as_i64() == Some(id)) else {
                        bail!("no existes en el workspace {id} o no tienes acceso");
                    };
                    let mut cfg = config::load();
                    cfg.workspace = Some(id);
                    if cfg.default_list.is_some() {
                        cfg.default_list = None;
                    }
                    config::save(&cfg)?;
                    println!(
                        "Workspace seleccionado: {} ({id}).",
                        found["name"].as_str().unwrap_or_default()
                    );
                }
            }
        }
        Cmd::Tasks { list, space, mine, status, search, due, all, limit } => {
            let mut args = Map::new();
            if let Some(l) = list {
                let spaces = backend.call("list_spaces", json!({})).await?;
                args.insert("list_id".into(), json!(resolve_list(&spaces, &l)?.0));
            }
            put(&mut args, "space_id", space.map(|s| json!(s)));
            if mine {
                args.insert("assignee".into(), json!("me"));
            }
            put(&mut args, "status", status.map(|s| json!(s)));
            put(&mut args, "query", search.map(|s| json!(s)));
            if let Some(d) = due {
                args.insert("due_to".into(), json!(date_arg(&d)?));
            }
            args.insert("include_done".into(), json!(all));
            args.insert("limit".into(), json!(limit));
            let v = backend.call("list_tasks", Value::Object(args)).await?;
            if json_out {
                return out.json(&v);
            }
            print_tasks(v["tasks"].as_array().map(Vec::as_slice).unwrap_or_default());
        }
        Cmd::Show { id } => {
            let v = backend.call("get_task", json!({ "id": id })).await?;
            if json_out {
                return out.json(&v);
            }
            print_task(&v);
        }
        Cmd::Add { text, list, description, parent } => {
            let spaces = backend.call("list_spaces", json!({})).await?;
            let members: Vec<(String, String)> = spaces["spaces"]
                .as_array()
                .into_iter()
                .flatten()
                .flat_map(|s| s["members"].as_array().cloned().unwrap_or_default())
                .map(|m| (m["username"].as_str().unwrap_or_default().to_string(), m["name"].as_str().unwrap_or_default().to_string()))
                .collect();
            let p = quick::parse(&text.join(" "), elyptia_core::today(), &members);
            if p.title.is_empty() {
                bail!("falta el título de la tarea");
            }
            let mut args = Map::new();
            args.insert("title".into(), json!(p.title));
            if let Some(parent) = parent {
                args.insert("parent_id".into(), json!(parent));
            } else {
                let wanted = list.or(p.list.clone());
                let list_id = match wanted {
                    Some(l) => resolve_list(&spaces, &l)?.0,
                    None => match config::load().default_list.filter(|id| list_exists(&spaces, *id)) {
                        Some(id) => id,
                        None => first_list(&spaces).ok_or_else(|| anyhow!("no hay ninguna lista: crea una primero"))?,
                    },
                };
                args.insert("list_id".into(), json!(list_id));
            }
            put(&mut args, "description", description.map(|d| read_arg(&d)).transpose()?.map(|d| json!(d)));
            put(&mut args, "due_date", p.due_date.map(|d| json!(d)));
            put(&mut args, "start_date", p.start_date.map(|d| json!(d)));
            put(&mut args, "priority", p.priority.map(|d| json!(d)));
            put(&mut args, "recurrence", p.recurrence.map(|d| json!(d)));
            if !p.tags.is_empty() {
                args.insert("tags".into(), json!(p.tags));
            }
            if !p.assignees.is_empty() {
                args.insert("assignees".into(), json!(p.assignees));
            }
            let v = backend.call("create_task", Value::Object(args)).await?;
            if json_out {
                return out.json(&v);
            }
            println!("Creada #{} «{}» en {}{}", v["id"], s(&v["title"]), field(&v, &["list_name", "list"]), task_suffix(&v));
        }
        Cmd::Done { ids } => {
            let mut results = Vec::new();
            for id in ids {
                let v = backend.call("complete_task", json!({ "id": id })).await?;
                if !json_out {
                    let done = v["is_done"].as_bool().or(v["done"].as_bool()).unwrap_or(true);
                    match v["due_date"].as_str().filter(|_| !done) {
                        // Recurrente: se reabre con la próxima fecha.
                        Some(next) => println!("✓ #{id} «{}» (se repite: vence el {next})", s(&v["title"])),
                        None => println!("✓ #{id} «{}»", s(&v["title"])),
                    }
                }
                results.push(v);
            }
            if json_out {
                return out.json(&json!(results));
            }
        }
        Cmd::Edit { id, title, status, priority, due, start, tags, assign, points, sprint, description } => {
            let mut args = Map::new();
            args.insert("id".into(), json!(id));
            put(&mut args, "title", title.map(|v| json!(v)));
            put(&mut args, "status", status.map(|v| json!(v)));
            put(&mut args, "priority", priority.map(|v| json!(priority_arg(&v))));
            if let Some(d) = due {
                args.insert("due_date".into(), if is_none_word(&d) { Value::Null } else { json!(date_arg(&d)?) });
            }
            if let Some(d) = start {
                args.insert("start_date".into(), if is_none_word(&d) { Value::Null } else { json!(date_arg(&d)?) });
            }
            put(&mut args, "tags", tags.map(|t| json!(split_list(&t))));
            put(&mut args, "assignees", assign.map(|t| json!(split_list(&t))));
            put(&mut args, "points", points.map(|p| json!(p)));
            if let Some(sp) = sprint {
                let v = if is_none_word(&sp) { Value::Null } else { sp.parse::<i64>().map(|n| json!(n)).unwrap_or(json!(sp)) };
                args.insert("sprint".into(), v);
            }
            put(&mut args, "description", description.map(|d| read_arg(&d)).transpose()?.map(|d| json!(d)));
            if args.len() == 1 {
                bail!("indica qué cambiar (elyptia edit --help)");
            }
            let v = backend.call("update_task", Value::Object(args)).await?;
            if json_out {
                return out.json(&v);
            }
            println!("Actualizada #{id} «{}» · {}{}", s(&v["title"]), field(&v, &["status_name", "status"]), task_suffix(&v));
        }
        Cmd::Comment { id, text } => {
            let body = read_arg(&text.join(" "))?;
            let v = backend.call("add_comment", json!({ "task_id": id, "body": body })).await?;
            if json_out {
                return out.json(&v);
            }
            println!("Comentario añadido a #{id}.");
        }
        Cmd::Rm { id, yes } => {
            if !yes {
                let task = backend.call("get_task", json!({ "id": id })).await?;
                if !confirm(&format!("¿Eliminar #{id} «{}» y sus subtareas?", s(&task["title"])))? {
                    bail!("cancelado");
                }
            }
            let v = backend.call("delete_task", json!({ "id": id })).await?;
            if json_out {
                return out.json(&v);
            }
            println!("Eliminada #{id}.");
        }
        Cmd::Inbox { all, mark_read } => {
            let v = backend.call("get_inbox", json!({ "unread_only": !all, "mark_read": mark_read, "limit": 50 })).await?;
            if json_out {
                return out.json(&v);
            }
            let items = v["notifications"].as_array().cloned().unwrap_or_default();
            if items.is_empty() {
                println!("{}", if all { "Sin notificaciones." } else { "Todo al día: nada sin leer." });
            }
            for n in items {
                let who = n["user_name"].as_str().unwrap_or("Alguien");
                let via = n["via"].as_str().map(|v| format!(" vía {v}")).unwrap_or_default();
                println!("{}  {who}{via} · {} · «{}»", short_time(&n["created_at"]), s(&n["kind"]).replace('_', " "), s(&n["task_title"]));
            }
        }
        Cmd::Doc(cmd) => doc(&backend, &out, cmd).await?,
        Cmd::Timer(TimerCmd::Start { id }) => {
            let v = backend.call("start_timer", json!({ "task_id": id })).await?;
            if json_out {
                return out.json(&v);
            }
            println!("⏱ Temporizador en marcha en #{id} «{}».", s(&v["task_title"]));
        }
        Cmd::Timer(TimerCmd::Stop) => {
            let v = backend.call("stop_timer", json!({})).await?;
            if json_out {
                return out.json(&v);
            }
            match v.get("duration").and_then(Value::as_i64) {
                Some(secs) => println!("⏹ Detenido: {} en «{}».", fmt_duration(secs), s(&v["task_title"])),
                None => println!("No había ningún temporizador en marcha."),
            }
        }
        Cmd::Log { id, duration, note } => {
            let minutes = parse_minutes(&duration).ok_or_else(|| anyhow!("duración no válida: usa 45, 1h30m o 1:30"))?;
            let mut args = json!({ "task_id": id, "minutes": minutes });
            if let Some(n) = note {
                args["note"] = json!(n);
            }
            let v = backend.call("log_time", args).await?;
            if json_out {
                return out.json(&v);
            }
            println!("Registrado {} en #{id}.", fmt_duration(minutes * 60));
        }
        Cmd::Tools => {
            let v = backend_tools(&backend).await?;
            if json_out {
                return out.json(&v);
            }
            for t in v.as_array().into_iter().flatten() {
                println!("{:<18} {}", s(&t["name"]), pad(&s(&t["description"]), 100).trim_end());
            }
        }
        Cmd::Call { tool, args } => {
            let raw = read_arg(&args)?;
            let parsed: Value = serde_json::from_str(&raw).context("los argumentos deben ser JSON")?;
            let v = backend.call(&tool, parsed).await?;
            out.json(&v)?;
        }
        Cmd::Export { space, format, output } => {
            let space = match space {
                Some(sp) => Some(resolve_space(&backend.call("list_spaces", json!({})).await?, &sp)?),
                None => None,
            };
            let (bytes, name) = transfer::export(&backend, &format, space).await?;
            let target = match output {
                Some(p) if p.as_os_str() == "-" => None,
                Some(p) if p.is_dir() => Some(p.join(&name)),
                Some(p) => Some(p),
                None if std::io::stdout().is_terminal() => Some(PathBuf::from(&name)),
                None => None,
            };
            match target {
                None => std::io::stdout().write_all(&bytes)?,
                Some(path) => {
                    std::fs::write(&path, &bytes).with_context(|| format!("no se pudo escribir {}", path.display()))?;
                    if json_out {
                        return out.json(&json!({ "file": path, "bytes": bytes.len() }));
                    }
                    println!("Exportado en {} ({})", path.display(), human_size(bytes.len()));
                }
            }
        }
        Cmd::Import { file, format, space, list, dry_run } => {
            let format = match format {
                Some(f) => f,
                None if file == "-" => bail!("con «-» indica el formato: --format json o --format csv"),
                None => match std::path::Path::new(&file).extension().and_then(|e| e.to_str()).map(str::to_lowercase).as_deref() {
                    Some("json") => "json".into(),
                    Some("csv") | Some("tsv") | Some("txt") => "csv".into(),
                    _ => bail!("no sé qué formato es «{file}»: usa --format json o --format csv"),
                },
            };
            let raw = if file == "-" {
                let mut buf = Vec::new();
                std::io::stdin().read_to_end(&mut buf)?;
                buf
            } else {
                std::fs::read(&file).with_context(|| format!("no se pudo leer {file}"))?
            };
            let text = String::from_utf8(raw).map_err(|_| anyhow!("el archivo no está en UTF-8"))?;
            if format == "json" {
                if space.is_some() || list.is_some() {
                    bail!("--space y --list son para CSV: una copia JSON siempre crea espacios nuevos");
                }
                let data: Value = serde_json::from_str(text.trim_start_matches('\u{feff}')).context("el archivo no es JSON válido")?;
                let report = transfer::import_json(&backend, data, dry_run).await?;
                if json_out {
                    return out.json(&report);
                }
                print_import_report(&report);
            } else {
                let spaces = backend.call("list_spaces", json!({})).await?;
                let list_id = match &list {
                    Some(l) => Some(resolve_list(&spaces, l)?.0),
                    None => None,
                };
                let space_id = match (&space, list_id) {
                    (Some(sp), _) => resolve_space(&spaces, sp)?.0,
                    (None, Some(l)) => space_of_list(&spaces, l).ok_or_else(|| anyhow!("no se encuentra el espacio de la lista {l}"))?,
                    (None, None) => bail!("indica dónde crear las tareas: --space (y opcionalmente --list)"),
                };
                let report = transfer::import_csv(&backend, text, space_id, list_id, dry_run).await?;
                if json_out {
                    return out.json(&report);
                }
                print_csv_report(&report);
            }
        }
        Cmd::Clickup { token, spaces, no_comments, no_docs } => {
            let token = match token {
                Some(t) => t.trim().to_string(),
                None => {
                    if std::io::stdin().is_terminal() {
                        eprintln!("Crea un token personal en ClickUp (Ajustes › Apps › API Token) y pégalo aquí.");
                        eprint!("Token de ClickUp: ");
                        std::io::stderr().flush()?;
                    }
                    let mut line = String::new();
                    std::io::stdin().read_line(&mut line)?;
                    line.trim().to_string()
                }
            };
            if !token.starts_with("pk_") {
                bail!("eso no parece un token personal de ClickUp (empiezan por «pk_»)");
            }
            if !json_out {
                eprintln!("Consultando ClickUp…");
            }
            let preview = transfer::clickup_preview(&backend, &token).await?;
            let Some(wanted) = spaces else {
                if json_out {
                    return out.json(&preview);
                }
                print_clickup_preview(&preview);
                return Ok(());
            };
            let (team_id, space_ids) = pick_clickup_spaces(&preview, &wanted)?;
            let req = elyptia_clickup::ImportRequest { token, team_id, space_ids, include_comments: !no_comments, include_docs: !no_docs };
            let tty = std::io::stderr().is_terminal() && !json_out;
            let report = transfer::clickup_import(&backend, req, |step, calls| {
                if tty {
                    eprint!("\r\x1b[2K{step} ({calls} llamadas)");
                    let _ = std::io::stderr().flush();
                }
            })
            .await;
            if tty {
                eprint!("\r\x1b[2K");
            }
            let report = report?;
            if json_out {
                return out.json(&report);
            }
            print_import_report(&report);
        }
    }
    Ok(())
}

// ---------- Importar y exportar ----------

fn human_size(n: usize) -> String {
    match n {
        n if n >= 1024 * 1024 => format!("{:.1} MB", n as f64 / 1024.0 / 1024.0),
        n if n >= 1024 => format!("{:.1} KB", n as f64 / 1024.0),
        n => format!("{n} bytes"),
    }
}

/// Espacio por id o por nombre (exacto o por el principio, sin distinguir mayúsculas).
fn resolve_space(spaces: &Value, wanted: &str) -> anyhow::Result<(i64, String)> {
    let all: Vec<(i64, String)> = spaces["spaces"].as_array().into_iter().flatten().filter_map(|sp| Some((sp["id"].as_i64()?, s(&sp["name"])))).collect();
    pick_by_name(&all, wanted, "espacio")
}

fn pick_by_name<T: Clone + std::fmt::Display + PartialEq + std::str::FromStr>(all: &[(T, String)], wanted: &str, what: &str) -> anyhow::Result<(T, String)> {
    if let Ok(id) = wanted.trim().parse::<T>() {
        if let Some(found) = all.iter().find(|(i, _)| *i == id) {
            return Ok(found.clone());
        }
    }
    let w = wanted.trim().to_lowercase();
    let exact: Vec<_> = all.iter().filter(|(_, n)| n.to_lowercase() == w).cloned().collect();
    let found = if exact.is_empty() { all.iter().filter(|(_, n)| n.to_lowercase().starts_with(&w)).cloned().collect() } else { exact };
    match found.as_slice() {
        [one] => Ok(one.clone()),
        [] => {
            let names: Vec<&str> = all.iter().map(|(_, n)| n.as_str()).collect();
            bail!("no existe el {what} «{wanted}». Disponibles: {}", names.join(", "))
        }
        many => {
            let opts: Vec<String> = many.iter().map(|(id, n)| format!("{n} ({id})")).collect();
            bail!("«{wanted}» coincide con varios: {}. Usa su id.", opts.join(", "))
        }
    }
}

fn space_of_list(spaces: &Value, list_id: i64) -> Option<i64> {
    spaces["spaces"]
        .as_array()?
        .iter()
        .find(|sp| sp["lists"].as_array().into_iter().flatten().any(|l| l["id"].as_i64() == Some(list_id)))
        .and_then(|sp| sp["id"].as_i64())
}

fn print_import_report(r: &Value) {
    let dry = r["dry_run"].as_bool().unwrap_or(false);
    println!("{}", if dry { "Vista previa (no se ha guardado nada):" } else { "Importado:" });
    for sp in r["spaces"].as_array().into_iter().flatten() {
        if dry {
            println!("  espacio «{}»", s(&sp["name"]));
        } else {
            println!("  espacio «{}» ({})", s(&sp["name"]), sp["id"]);
        }
    }
    let counts: Vec<String> = r["counts"]
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(_, n)| n.as_i64().unwrap_or(0) > 0)
        .map(|(k, n)| format!("{} {}", n, kind_name(k)))
        .collect();
    if !counts.is_empty() {
        println!("  {}", counts.join(", "));
    }
    let people: Vec<String> = r["people"].as_array().into_iter().flatten().map(s).collect();
    if !people.is_empty() {
        println!("  personas sin acceso: {}", people.join(", "));
    }
    print_warnings(r);
}

/// Nombre legible de una tabla del export.
fn kind_name(table: &str) -> &str {
    match table {
        "tasks" => "tareas",
        "lists" => "listas",
        "folders" => "carpetas",
        "statuses" => "estados",
        "docs" => "docs",
        "comments" => "comentarios",
        "tags" => "etiquetas",
        "custom_fields" => "campos",
        "custom_field_values" => "valores de campos",
        "task_field_values" => "valores de campos",
        "task_assignees" => "asignaciones",
        "task_tags" => "etiquetas en tareas",
        "task_dependencies" => "dependencias",
        "time_entries" => "registros de tiempo",
        "sprints" => "sprints",
        "dashboards" => "paneles",
        "automations" => "automatizaciones",
        "templates" => "plantillas",
        "views" => "vistas",
        "activity" => "eventos de actividad",
        "reminders" => "recordatorios",
        other => other,
    }
}

fn print_warnings(r: &Value) {
    for w in r["warnings"].as_array().into_iter().flatten() {
        println!("  ⚠ {}", s(w));
    }
}

fn print_csv_report(r: &Value) {
    let dry = r["dry_run"].as_bool().unwrap_or(false);
    let rows = r["rows"].as_u64().unwrap_or(0);
    if dry {
        println!("Vista previa (no se ha guardado nada): {rows} filas");
        let cols: Vec<String> = r["columns"]
            .as_array()
            .into_iter()
            .flatten()
            .map(|c| {
                let role = match c["role"].as_str().unwrap_or("ignored") {
                    "title" => "título".to_string(),
                    "description" => "descripción".into(),
                    "status" => "estado".into(),
                    "done" => "completada".into(),
                    "priority" => "prioridad".into(),
                    "due" => "vencimiento".into(),
                    "start" => "inicio".into(),
                    "tags" => "etiquetas".into(),
                    "assignees" => "responsables".into(),
                    "list" => "lista".into(),
                    "folder" => "carpeta".into(),
                    "points" => "puntos".into(),
                    "sprint" => "sprint".into(),
                    "id" => "id".into(),
                    "parent" => "tarea padre".into(),
                    "created" => "creada".into(),
                    "completed" => "completada el".into(),
                    "time_spent" => "tiempo registrado".into(),
                    "comments" => "comentarios".into(),
                    "field" => format!("campo «{}»", s(&c["field"])),
                    _ => return format!("{} (se ignora)", s(&c["name"])),
                };
                format!("{} → {role}", s(&c["name"]))
            })
            .collect();
        if !cols.is_empty() {
            println!("  columnas: {}", cols.join(", "));
        }
        for t in r["sample"].as_array().into_iter().flatten().take(5) {
            println!("  · {}", s(&t["title"]));
        }
    } else {
        println!("Importadas {} tareas de {rows} filas", r["created"].as_u64().unwrap_or(0));
    }
    for (key, label) in [("lists_created", "listas nuevas"), ("statuses_created", "estados nuevos"), ("people_created", "personas sin acceso")] {
        let names: Vec<String> = r[key].as_array().into_iter().flatten().map(s).collect();
        if !names.is_empty() {
            println!("  {label}: {}", names.join(", "));
        }
    }
    let (time, comments) = (r["time_entries"].as_u64().unwrap_or(0), r["comments"].as_u64().unwrap_or(0));
    if time + comments > 0 {
        println!("  {time} registros de tiempo, {comments} comentarios");
    }
    print_warnings(r);
    for e in r["errors"].as_array().into_iter().flatten() {
        println!("  ✗ {}", s(e));
    }
}

fn print_clickup_preview(p: &Value) {
    println!("ClickUp de {} ({})", s(&p["user"]["username"]), s(&p["user"]["email"]));
    for t in p["teams"].as_array().into_iter().flatten() {
        println!("{} (workspace {})", s(&t["name"]), s(&t["id"]));
        for sp in t["spaces"].as_array().into_iter().flatten() {
            println!("  {}  (espacio {}): {} listas, {} tareas", s(&sp["name"]), s(&sp["id"]), sp["lists"], sp["tasks"]);
        }
    }
    println!("\nPara importar: elyptia clickup --spaces \"Nombre, Otro\" (o --spaces todos)");
}

/// Espacios elegidos de ClickUp → (workspace, ids). Todos deben ser del mismo workspace.
fn pick_clickup_spaces(p: &Value, wanted: &str) -> anyhow::Result<(String, Vec<String>)> {
    let teams = p["teams"].as_array().cloned().unwrap_or_default();
    let all: Vec<(String, (String, String))> = teams
        .iter()
        .flat_map(|t| t["spaces"].as_array().cloned().unwrap_or_default().into_iter().map(move |sp| (s(&t["id"]), (s(&sp["id"]), s(&sp["name"])))))
        .collect();
    if all.is_empty() {
        bail!("no hay espacios en ClickUp");
    }
    let chosen: Vec<(String, String)> = if matches!(wanted.trim().to_lowercase().as_str(), "todos" | "all" | "*") {
        let first_team = all[0].0.clone();
        if all.iter().any(|(t, _)| *t != first_team) {
            bail!("tienes varios workspaces: elige los espacios por nombre o id (de uno solo)");
        }
        all.iter().map(|(t, (id, _))| (t.clone(), id.clone())).collect()
    } else {
        let names: Vec<(String, String)> = all.iter().map(|(_, sp)| sp.clone()).collect();
        let mut out = Vec::new();
        for w in wanted.split(',').map(str::trim).filter(|w| !w.is_empty()) {
            let (id, _) = pick_by_name(&names, w, "espacio de ClickUp")?;
            let team = all.iter().find(|(_, (i, _))| *i == id).map(|(t, _)| t.clone()).unwrap_or_default();
            if !out.iter().any(|(_, i)| *i == id) {
                out.push((team, id));
            }
        }
        out
    };
    let team = chosen.first().map(|(t, _)| t.clone()).ok_or_else(|| anyhow!("elige al menos un espacio"))?;
    if chosen.iter().any(|(t, _)| *t != team) {
        bail!("los espacios elegidos son de workspaces distintos: impórtalos por separado");
    }
    Ok((team, chosen.into_iter().map(|(_, id)| id).collect()))
}

// ---------- Conexión ----------

async fn pick_backend(cli: &Cli) -> anyhow::Result<Backend> {
    let cfg = config::load();
    let workspace = cli.workspace.or(cfg.workspace);
    // La base local solo si se pide: así nunca se escribe en ella por accidente.
    if cli.local || cli.db.is_some() || (cfg.local && cli.server.is_none()) {
        return Backend::local(cli.db.clone(), workspace).await;
    }
    let server = cli.server.clone().or(cfg.server.clone());
    match server {
        Some(url) => {
            // El token guardado solo vale para su servidor.
            let token = cli
                .token
                .clone()
                .or_else(|| cfg.token.clone().filter(|_| cfg.server.as_deref().map(norm) == Some(norm(&url))))
                .ok_or_else(|| anyhow!("falta el token para {url}: usa «elyptia login {url}» o ELYPTIA_TOKEN"))?;
            Ok(Backend::remote(&url, &token, workspace).await)
        }
        None => bail!(
            "no hay servidor configurado: usa «elyptia login <servidor>», o «elyptia login --local» para la base de este equipo"
        ),
    }
}

fn norm(url: &str) -> String {
    url.trim().trim_end_matches('/').to_lowercase()
}

async fn login(server: &str, token: Option<&str>) -> anyhow::Result<()> {
    let mut url = server.trim().trim_end_matches('/').to_string();
    if !url.starts_with("http://") && !url.starts_with("https://") {
        url = format!("https://{url}");
    }
    let token = match token {
        Some(t) => t.trim().to_string(),
        None => {
            if std::io::stdin().is_terminal() {
                eprintln!("Crea un token en Elyptia (Ajustes › Agentes) y pégalo aquí.");
                eprint!("Token: ");
                std::io::stderr().flush()?;
            }
            let mut line = String::new();
            std::io::stdin().read_line(&mut line)?;
            line.trim().to_string()
        }
    };
    if !elyptia_core::auth::looks_like_token(&token) {
        bail!("eso no parece un token de Elyptia (empiezan por «ely_»)");
    }
    let backend = Backend::remote(&url, &token, None).await;
    let (name, username) = backend.whoami().await?;
    backend.call("list_spaces", json!({})).await?;
    let mut cfg = config::load();
    if cfg.server.as_deref().map(norm) != Some(norm(&url)) {
        cfg.default_list = None;
        cfg.workspace = None;
    }
    cfg.server = Some(url.clone());
    cfg.token = Some(token);
    cfg.local = false;
    config::save(&cfg)?;
    println!("Conectado a {url} como {name} (@{username}). Token guardado en {}.", config::path().display());
    Ok(())
}

async fn backend_tools(backend: &Backend) -> anyhow::Result<Value> {
    // Pedir la lista de herramientas por MCP refleja los límites del token.
    match backend {
        Backend::Local { who, .. } => Ok(json!(elyptia_mcp::tools::definitions_for(who))),
        Backend::Remote { .. } => {
            // No hay herramienta que liste herramientas: se usa tools/list.
            backend_tools_remote(backend).await
        }
    }
}

async fn backend_tools_remote(backend: &Backend) -> anyhow::Result<Value> {
    let Backend::Remote { url, token, workspace } = backend else { unreachable!() };
    let (url, token, workspace) = (format!("{url}/mcp"), token.clone(), *workspace);
    tokio::task::spawn_blocking(move || -> anyhow::Result<Value> {
        let mut req = ureq::Agent::config_builder()
            .http_status_as_error(false)
            .build()
            .new_agent()
            .post(&url)
            .header("Authorization", &format!("Bearer {token}"));
        if let Some(w) = workspace {
            req = req.header("X-Elyptia-Workspace", &w.to_string());
        }
        let mut res = req.send_json(json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" }))?;
        let v: Value = serde_json::from_str(&res.body_mut().read_to_string()?)?;
        v["result"]["tools"].as_array().map(|t| json!(t)).ok_or_else(|| anyhow!("{}", v["error"]))
    })
    .await?
}

// ---------- Docs ----------

async fn doc(backend: &Backend, out: &Output, cmd: DocCmd) -> anyhow::Result<()> {
    match cmd {
        DocCmd::List { space, search } => {
            let mut args = Map::new();
            put(&mut args, "space_id", space.map(|s| json!(s)));
            put(&mut args, "query", search.map(|s| json!(s)));
            let v = backend.call("list_docs", Value::Object(args)).await?;
            if out.json {
                return out.json(&v);
            }
            let docs = v.as_array().cloned().unwrap_or_default();
            if docs.is_empty() {
                println!("Sin docs.");
            }
            for d in docs {
                println!("{:>5}  {:<40}  {}", format!("#{}", d["id"]), s(&d["title"]), short_time(&d["updated_at"]));
            }
        }
        DocCmd::Show { id } => {
            let v = backend.call("get_doc", json!({ "id": id })).await?;
            if out.json {
                return out.json(&v);
            }
            println!("{}", s(&v["markdown"]));
        }
        DocCmd::New { space, title, file } => {
            let markdown = match file.as_deref() {
                None => String::new(),
                Some("-") => read_stdin()?,
                Some(f) => std::fs::read_to_string(f).with_context(|| format!("no se pudo leer {f}"))?,
            };
            let v = backend.call("create_doc", json!({ "space_id": space, "title": title, "markdown": markdown })).await?;
            if out.json {
                return out.json(&v);
            }
            println!("Creado el doc #{} «{}».", v["id"], s(&v["title"]));
        }
        DocCmd::Append { id, text } => {
            let md = read_arg(&text.join(" "))?;
            let v = backend.call("update_doc", json!({ "id": id, "markdown": md, "mode": "append" })).await?;
            if out.json {
                return out.json(&v);
            }
            println!("Añadido al doc #{id} «{}».", s(&v["title"]));
        }
    }
    Ok(())
}

// ---------- Salida ----------

struct Output {
    json: bool,
}

impl Output {
    fn json(&self, v: &Value) -> anyhow::Result<()> {
        println!("{}", serde_json::to_string_pretty(v)?);
        Ok(())
    }
}

fn s(v: &Value) -> String {
    match v {
        Value::String(x) => x.clone(),
        Value::Null => String::new(),
        other => other.to_string(),
    }
}

/// El primer campo presente (las herramientas usan nombres distintos según devuelvan la tarea
/// completa o la versión compacta).
fn field(v: &Value, keys: &[&str]) -> String {
    keys.iter().map(|k| s(&v[*k])).find(|x| !x.is_empty()).unwrap_or_default()
}

fn priority_label(p: &str) -> &'static str {
    match p {
        "urgent" => "urgente",
        "high" => "alta",
        "normal" => "normal",
        "low" => "baja",
        _ => "",
    }
}

/// " · vence 2026-12-18 · alta · #tag"
fn task_suffix(v: &Value) -> String {
    let mut parts = Vec::new();
    if let Some(d) = v["due_date"].as_str() {
        parts.push(format!("vence {d}"));
    }
    let p = priority_label(v["priority"].as_str().unwrap_or(""));
    if !p.is_empty() {
        parts.push(p.to_string());
    }
    for t in v["tags"].as_array().into_iter().flatten() {
        parts.push(format!("#{}", s(t)));
    }
    if parts.is_empty() {
        String::new()
    } else {
        format!(" · {}", parts.join(" · "))
    }
}

fn pad(text: &str, width: usize) -> String {
    let n = text.chars().count();
    if n > width {
        let cut: String = text.chars().take(width.saturating_sub(1)).collect();
        format!("{cut}…")
    } else {
        format!("{text}{}", " ".repeat(width - n))
    }
}

fn print_tasks(tasks: &[Value]) {
    if tasks.is_empty() {
        println!("No hay tareas.");
        return;
    }
    let today = elyptia_core::today().format("%Y-%m-%d").to_string();
    for t in tasks {
        let done = t["done"].as_bool().unwrap_or(false);
        let due = t["due_date"].as_str().unwrap_or("");
        let mark = if done {
            "✓"
        } else if !due.is_empty() && due < today.as_str() {
            "!"
        } else {
            " "
        };
        let mut extra = Vec::new();
        for a in t["assignees"].as_array().into_iter().flatten() {
            extra.push(format!("@{}", s(a)));
        }
        for tag in t["tags"].as_array().into_iter().flatten() {
            extra.push(format!("#{}", s(tag)));
        }
        if t["blocked"].as_bool().unwrap_or(false) {
            extra.push("bloqueada".into());
        }
        println!(
            "{mark}{:>5}  {}  {}  {}  {}{}",
            format!("#{}", t["id"]),
            pad(&s(&t["status"]), 12),
            pad(priority_label(t["priority"].as_str().unwrap_or("")), 7),
            pad(due, 10),
            s(&t["title"]),
            if extra.is_empty() { format!("  ({})", s(&t["list"])) } else { format!("  {}  ({})", extra.join(" "), s(&t["list"])) }
        );
    }
}

fn print_task(v: &Value) {
    println!("#{} {}", v["id"], s(&v["title"]));
    let mut meta = vec![s(&v["status_name"])];
    let p = priority_label(v["priority"].as_str().unwrap_or(""));
    if !p.is_empty() {
        meta.push(format!("prioridad {p}"));
    }
    if let Some(d) = v["start_date"].as_str() {
        meta.push(format!("inicio {d}"));
    }
    if let Some(d) = v["due_date"].as_str() {
        meta.push(format!("vence {d}"));
    }
    if let Some(pts) = v["points"].as_f64() {
        meta.push(format!("{pts} puntos"));
    }
    println!("{} · en {}", meta.join(" · "), s(&v["list_name"]));
    let assignees: Vec<String> = v["assignees"].as_array().into_iter().flatten().map(|a| format!("@{}", s(a))).collect();
    if !assignees.is_empty() {
        println!("Responsables: {}", assignees.join(", "));
    }
    let tags: Vec<String> = v["tags"].as_array().into_iter().flatten().map(|t| format!("#{}", s(t))).collect();
    if !tags.is_empty() {
        println!("Etiquetas: {}", tags.join(" "));
    }
    if let Some(f) = v["fields"].as_object().filter(|f| !f.is_empty()) {
        for (k, val) in f {
            println!("{k}: {}", s(val));
        }
    }
    let desc = s(&v["description"]);
    if !desc.trim().is_empty() {
        println!("\n{}", desc.trim());
    }
    let subs = v["subtasks"].as_array().cloned().unwrap_or_default();
    if !subs.is_empty() {
        println!("\nSubtareas:");
        for st in subs {
            let check = if st["done"].as_bool().unwrap_or(false) { "x" } else { " " };
            println!("  [{check}] #{} {}", st["id"], s(&st["title"]));
        }
    }
    for (key, label) in [("blocked_by", "Esperando a"), ("blocking", "Bloquea a")] {
        let deps = v[key].as_array().cloned().unwrap_or_default();
        if !deps.is_empty() {
            let items: Vec<String> = deps.iter().map(|d| format!("#{} {}", d["id"], s(&d["title"]))).collect();
            println!("{label}: {}", items.join(", "));
        }
    }
    let comments = v["comments"].as_array().cloned().unwrap_or_default();
    if !comments.is_empty() {
        println!("\nComentarios:");
        for c in comments {
            let via = c["via"].as_str().map(|v| format!(" vía {v}")).unwrap_or_default();
            println!("  {} {}{via}: {}", short_time(&c["created_at"]), s(&c["author"]), s(&c["body"]));
        }
    }
}

fn print_spaces(v: &Value) {
    for space in v["spaces"].as_array().into_iter().flatten() {
        println!("{} (espacio {})", s(&space["name"]), space["id"]);
        let folders = space["folders"].as_array().cloned().unwrap_or_default();
        let lists = space["lists"].as_array().cloned().unwrap_or_default();
        let line = |l: &Value, indent: &str| {
            let statuses: Vec<String> = l["statuses"].as_array().into_iter().flatten().map(|st| s(&st["name"])).collect();
            println!("{indent}{} (lista {})  [{}]", s(&l["name"]), l["id"], statuses.join(" → "));
        };
        for f in &folders {
            println!("  {}/", s(&f["name"]));
            for l in lists.iter().filter(|l| l["folder_id"] == f["id"]) {
                line(l, "    ");
            }
        }
        for l in lists.iter().filter(|l| l["folder_id"].is_null()) {
            line(l, "  ");
        }
    }
}

/// "2026-12-11T09:05:00.000Z" → "11/12 03:05" en hora local.
fn short_time(v: &Value) -> String {
    let raw = s(v);
    chrono::DateTime::parse_from_rfc3339(&raw)
        .map(|t| t.with_timezone(&chrono::Local).format("%d/%m %H:%M").to_string())
        .unwrap_or(raw)
}

fn fmt_duration(secs: i64) -> String {
    let m = (secs + 30) / 60;
    match (m / 60, m % 60) {
        (0, m) => format!("{m} min"),
        (h, 0) => format!("{h} h"),
        (h, m) => format!("{h} h {m} min"),
    }
}

// ---------- Ayudas ----------

fn put(args: &mut Map<String, Value>, key: &str, v: Option<Value>) {
    if let Some(v) = v {
        args.insert(key.into(), v);
    }
}

fn is_none_word(s: &str) -> bool {
    matches!(s.trim().to_lowercase().as_str(), "no" | "ninguna" | "ninguno" | "none" | "null" | "-")
}

fn split_list(s: &str) -> Vec<String> {
    s.split(',').map(str::trim).filter(|x| !x.is_empty()).map(str::to_string).collect()
}

fn date_arg(s: &str) -> anyhow::Result<String> {
    quick::parse_date(s, elyptia_core::today()).ok_or_else(|| anyhow!("fecha no válida «{s}» (hoy, mañana, viernes, +3d, 20/12, 2026-12-20)"))
}

/// Acepta las palabras en español además de las del MCP.
fn priority_arg(p: &str) -> String {
    match p.trim().to_lowercase().as_str() {
        "urgente" => "urgent".into(),
        "alta" => "high".into(),
        "media" => "normal".into(),
        "baja" => "low".into(),
        "ninguna" | "sin" => "none".into(),
        other => other.to_string(),
    }
}

/// "45" → 45; "1h30m" / "1h 30m" / "2h" / "90m" → minutos; "1:30" → 90.
fn parse_minutes(s: &str) -> Option<i64> {
    let s = s.trim().to_lowercase().replace(' ', "");
    if let Ok(n) = s.parse::<i64>() {
        return (n > 0).then_some(n);
    }
    if let Some((h, m)) = s.split_once(':') {
        let total = h.parse::<i64>().ok()? * 60 + m.parse::<i64>().ok()?;
        return (total > 0).then_some(total);
    }
    let (mut total, mut num) = (0i64, String::new());
    for c in s.chars() {
        match c {
            '0'..='9' => num.push(c),
            'h' => total += std::mem::take(&mut num).parse::<i64>().ok()? * 60,
            'm' => total += std::mem::take(&mut num).parse::<i64>().ok()?,
            _ => return None,
        }
    }
    (num.is_empty() && total > 0).then_some(total)
}

/// «-» lee la entrada estándar; si no, el texto tal cual.
fn read_arg(s: &str) -> anyhow::Result<String> {
    if s.trim() == "-" {
        read_stdin()
    } else {
        Ok(s.to_string())
    }
}

fn read_stdin() -> anyhow::Result<String> {
    let mut buf = String::new();
    std::io::stdin().read_to_string(&mut buf)?;
    Ok(buf)
}

fn confirm(question: &str) -> anyhow::Result<bool> {
    if !std::io::stdin().is_terminal() {
        bail!("{question} Usa --yes para confirmar sin preguntar.");
    }
    eprint!("{question} [s/N] ");
    std::io::stderr().flush()?;
    let mut line = String::new();
    std::io::stdin().read_line(&mut line)?;
    Ok(matches!(line.trim().to_lowercase().as_str(), "s" | "si" | "sí" | "y" | "yes"))
}

fn all_lists(spaces: &Value) -> Vec<(i64, String)> {
    spaces["spaces"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|sp| sp["lists"].as_array().cloned().unwrap_or_default())
        .filter_map(|l| Some((l["id"].as_i64()?, s(&l["name"]))))
        .collect()
}

fn list_exists(spaces: &Value, id: i64) -> bool {
    all_lists(spaces).iter().any(|(l, _)| *l == id)
}

fn first_list(spaces: &Value) -> Option<i64> {
    all_lists(spaces).first().map(|(id, _)| *id)
}

/// Lista por id o por nombre (exacto o por el principio, sin distinguir mayúsculas).
fn resolve_list(spaces: &Value, wanted: &str) -> anyhow::Result<(i64, String)> {
    let lists = all_lists(spaces);
    if let Ok(id) = wanted.trim().parse::<i64>() {
        return lists.into_iter().find(|(l, _)| *l == id).ok_or_else(|| anyhow!("no existe la lista {id}"));
    }
    let w = wanted.trim().to_lowercase();
    let exact: Vec<_> = lists.iter().filter(|(_, n)| n.to_lowercase() == w).cloned().collect();
    let found = if exact.is_empty() { lists.iter().filter(|(_, n)| n.to_lowercase().starts_with(&w)).cloned().collect() } else { exact };
    match found.as_slice() {
        [one] => Ok(one.clone()),
        [] => {
            let names: Vec<&str> = lists.iter().map(|(_, n)| n.as_str()).collect();
            bail!("no existe la lista «{wanted}». Disponibles: {}", names.join(", "))
        }
        many => {
            let opts: Vec<String> = many.iter().map(|(id, n)| format!("{n} ({id})")).collect();
            bail!("«{wanted}» coincide con varias listas: {}. Usa su id.", opts.join(", "))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duraciones() {
        assert_eq!(parse_minutes("45"), Some(45));
        assert_eq!(parse_minutes("1h30m"), Some(90));
        assert_eq!(parse_minutes("1h 30m"), Some(90));
        assert_eq!(parse_minutes("2h"), Some(120));
        assert_eq!(parse_minutes("1:15"), Some(75));
        assert_eq!(parse_minutes("0"), None);
        assert_eq!(parse_minutes("un rato"), None);
        assert_eq!(parse_minutes("1h30"), None);
    }

    #[test]
    fn listas_por_nombre() {
        let spaces = json!({ "spaces": [
            { "lists": [{ "id": 1, "name": "Tareas" }, { "id": 2, "name": "Sprint 3" }, { "id": 3, "name": "Sprint 4" }] }
        ] });
        assert_eq!(resolve_list(&spaces, "tareas").unwrap().0, 1);
        assert_eq!(resolve_list(&spaces, "2").unwrap().0, 2);
        assert_eq!(resolve_list(&spaces, "sprint 4").unwrap().0, 3);
        assert!(resolve_list(&spaces, "sprint").unwrap_err().to_string().contains("varias"));
        assert!(resolve_list(&spaces, "nada").unwrap_err().to_string().contains("Disponibles: Tareas"));
    }
}
