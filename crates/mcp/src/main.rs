//! Servidor MCP (Model Context Protocol) de Orbita sobre stdio.
//!
//! Protocolo: JSON-RPC 2.0, un mensaje por línea en stdin/stdout.
//! Nunca se escribe nada más en stdout; los avisos van a stderr.

mod tools;

use std::path::PathBuf;

use clap::Parser;
use orbita_core::Db;
use serde_json::{json, Value};
use tokio::io::{AsyncBufReadExt, AsyncWriteExt, BufReader};

const INSTRUCTIONS: &str = "Orbita es el gestor de tareas personal del usuario. \
Jerarquía: espacio > lista > tarea > subtarea. Cada lista tiene sus propios estados (columnas del tablero). \
Empieza con list_spaces para conocer los ids de listas y los nombres de estados. \
Usa add_comment para dejar notas de progreso en las tareas en las que trabajes.";

/// Servidor MCP de Orbita (stdio).
#[derive(Parser)]
#[command(name = "orbita-mcp", version)]
struct Args {
    /// Archivo SQLite (por defecto ~/.local/share/orbita/orbita.db).
    #[arg(long, env = "ORBITA_DB")]
    db: Option<PathBuf>,
}

#[tokio::main]
async fn main() -> anyhow::Result<()> {
    let args = Args::parse();
    let path = args.db.unwrap_or_else(Db::default_path);
    let db = Db::open(&path).await?;
    eprintln!("orbita-mcp: usando {}", path.display());

    let mut lines = BufReader::new(tokio::io::stdin()).lines();
    let mut stdout = tokio::io::stdout();

    while let Some(line) = lines.next_line().await? {
        let line = line.trim();
        if line.is_empty() {
            continue;
        }
        let reply = match serde_json::from_str::<Value>(line) {
            Ok(Value::Array(batch)) => {
                let mut out = Vec::new();
                for msg in batch {
                    if let Some(r) = handle(&db, msg).await {
                        out.push(r);
                    }
                }
                (!out.is_empty()).then_some(Value::Array(out))
            }
            Ok(msg) => handle(&db, msg).await,
            Err(e) => Some(json!({
                "jsonrpc": "2.0",
                "id": null,
                "error": { "code": -32700, "message": format!("JSON inválido: {e}") }
            })),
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

/// Procesa un mensaje. Devuelve `None` para notificaciones (sin `id`).
async fn handle(db: &Db, msg: Value) -> Option<Value> {
    let method = msg.get("method").and_then(Value::as_str)?;
    let id = msg.get("id").cloned()?;
    let params = msg.get("params").cloned().unwrap_or(Value::Null);

    let result: Result<Value, (i64, String)> = match method {
        "initialize" => {
            let version = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or("2025-06-18");
            Ok(json!({
                "protocolVersion": version,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "orbita", "version": env!("CARGO_PKG_VERSION") },
                "instructions": INSTRUCTIONS,
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools::definitions() })),
        "tools/call" => Ok(tools::call(db, &params).await),
        "resources/list" => Ok(json!({ "resources": [] })),
        "prompts/list" => Ok(json!({ "prompts": [] })),
        other => Err((-32601, format!("método no soportado: {other}"))),
    };

    Some(match result {
        Ok(r) => json!({ "jsonrpc": "2.0", "id": id, "result": r }),
        Err((code, message)) => json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": code, "message": message }
        }),
    })
}
