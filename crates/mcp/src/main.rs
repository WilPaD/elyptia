//! `elyptia-mcp`: servidor MCP sobre stdio, para agentes en el mismo equipo que la base de datos.
//!
//! Protocolo: JSON-RPC 2.0, un mensaje por línea en stdin/stdout.
//! Nunca se escribe nada más en stdout; los avisos van a stderr.
//!
//! Actúa como el primer usuario de la base de datos (el dueño de una instalación personal),
//! y firma lo que hace con el nombre de agente de `--agent` / `ELYPTIA_AGENT`.
//! Para agentes en otro equipo, usa `POST /mcp` del servidor con un token.

use std::path::PathBuf;

use clap::Parser;
use elyptia_core::{Actor, Db};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

/// Servidor MCP de Elyptia (stdio).
#[derive(Parser)]
#[command(name = "elyptia-mcp", version)]
struct Args {
    /// Archivo SQLite (por defecto ~/.local/share/elyptia/elyptia.db).
    #[arg(long, env = "ELYPTIA_DB")]
    db: Option<PathBuf>,
    /// Nombre con el que se firman los cambios (p. ej. "mi agente").
    #[arg(long, env = "ELYPTIA_AGENT", default_value = "MCP local")]
    agent: String,
    /// Id del workspace a usar (si no, el primero del usuario).
    #[arg(long, env = "ELYPTIA_WORKSPACE")]
    workspace: Option<i64>,
}

fn system_user() -> String {
    std::env::var("USER")
        .or_else(|_| std::env::var("USERNAME"))
        .unwrap_or_else(|_| "yo".into())
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let path = args.db.unwrap_or_else(Db::default_path);
    let db = Db::open(&path).await?;
    let user = db.ensure_local_user(&system_user()).await?;
    let workspace = db.resolve_workspace(user.id, args.workspace).await?;
    let who = Actor::via(user.id, args.agent.trim()).in_workspace(Some(workspace));
    eprintln!(
        "elyptia-mcp: {} como «{}» vía «{}»",
        path.display(),
        user.username,
        args.agent
    );

    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut stdout = tokio::io::stdout();

    while let Some(line) = lines.next_line().await? {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let reply = match serde_json::from_str(line) {
            Ok(payload) => elyptia_mcp::handle_payload(&db, &who, payload).await,
            Err(e) => Some(elyptia_mcp::parse_error(e)),
        };
        if let Some(reply) = reply {
            let mut s = serde_json::to_string(&reply)?;
            s.push('\n');
            stdout.write_all(s.as_bytes()).await?;
            stdout.flush().await?;
        }
    }
    Ok(())
}
