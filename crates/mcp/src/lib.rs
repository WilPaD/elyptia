//! Servidor MCP (Model Context Protocol) de Orbita: protocolo JSON-RPC 2.0 y herramientas.
//!
//! Lo usan dos transportes:
//! - `orbita-mcp` (stdio): para agentes en el mismo equipo que la base de datos.
//! - `POST /mcp` en `orbita-server` (Streamable HTTP, sin sesiones): para agentes en cualquier lugar,
//!   con un token de API.

mod tools;

use orbita_core::{Actor, Db};
use serde_json::{json, Value};

pub const PROTOCOL_VERSION: &str = "2025-06-18";

const BASE_INSTRUCTIONS: &str = "Orbita es el gestor de proyectos y tareas del usuario. \
Jerarquía: espacio > lista > tarea > subtarea. Cada lista tiene sus propios estados (columnas del tablero). \
Empieza con list_spaces para conocer los ids de listas y los nombres de estados. \
Usa add_comment para dejar notas de progreso en las tareas en las que trabajes. \
Todo lo que hagas queda registrado a nombre del usuario y del agente (tu token).";

/// Instrucciones generales más las que el usuario escribió para cada espacio.
pub async fn instructions(db: &Db, who: &Actor) -> String {
    let mut text = BASE_INSTRUCTIONS.to_string();
    if let Ok(tree) = db.tree(who).await {
        for s in tree.iter().filter(|s| !s.space.agent_instructions.is_empty()) {
            text.push_str(&format!(
                "\n\nInstrucciones del usuario para el espacio «{}» (id {}):\n{}",
                s.space.name, s.space.id, s.space.agent_instructions
            ));
        }
    }
    text
}

/// Procesa un mensaje o un lote JSON-RPC. Devuelve `None` si no hay nada que responder
/// (solo notificaciones).
pub async fn handle_payload(db: &Db, who: &Actor, payload: Value) -> Option<Value> {
    match payload {
        Value::Array(batch) => {
            let mut out = Vec::new();
            for msg in batch {
                if let Some(r) = handle_message(db, who, msg).await {
                    out.push(r);
                }
            }
            (!out.is_empty()).then_some(Value::Array(out))
        }
        msg => handle_message(db, who, msg).await,
    }
}

pub fn parse_error(e: impl std::fmt::Display) -> Value {
    json!({
        "jsonrpc": "2.0",
        "id": null,
        "error": { "code": -32700, "message": format!("JSON inválido: {e}") }
    })
}

/// Procesa un mensaje. Devuelve `None` para notificaciones (sin `id`).
pub async fn handle_message(db: &Db, who: &Actor, msg: Value) -> Option<Value> {
    let Some(method) = msg.get("method").and_then(Value::as_str) else {
        // Respuestas del cliente u objetos sin método: se ignoran si no tienen id.
        let id = msg.get("id").cloned()?;
        return Some(json!({
            "jsonrpc": "2.0",
            "id": id,
            "error": { "code": -32600, "message": "petición inválida" }
        }));
    };
    let id = msg.get("id").cloned()?;
    let params = msg.get("params").cloned().unwrap_or(Value::Null);

    let result: Result<Value, (i64, String)> = match method {
        "initialize" => {
            let version = params
                .get("protocolVersion")
                .and_then(Value::as_str)
                .unwrap_or(PROTOCOL_VERSION);
            Ok(json!({
                "protocolVersion": version,
                "capabilities": { "tools": { "listChanged": false } },
                "serverInfo": { "name": "orbita", "version": env!("CARGO_PKG_VERSION") },
                "instructions": instructions(db, who).await,
            }))
        }
        "ping" => Ok(json!({})),
        "tools/list" => Ok(json!({ "tools": tools::definitions() })),
        "tools/call" => Ok(tools::call(db, who, &params).await),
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
