//! La herramienta `import_tasks`: lo que usa un agente para migrar tareas de otra herramienta.

use elyptia_core::*;
use serde_json::{json, Value};

async fn setup() -> (Db, Actor) {
    let db = Db::open_in_memory().await.unwrap();
    let u = db.create_user(NewUser { username: "wil".into(), name: "Wil".into(), password: "contraseña-segura".into() }).await.unwrap();
    (db, Actor::via(u.id, "Claude Code"))
}

fn lote() -> Value {
    json!([
        { "key": "cu-1", "title": "Rediseñar portada", "list": "Web", "folder": "Clientes", "status": "in review",
          "priority": "high", "due_date": "2026-12-20", "tags": ["web"], "assignees": ["Wil", "Marta Gómez"],
          "created_at": "1765000000000",
          "time": [{ "person": "Marta Gómez", "minutes": 90, "date": "2026-12-10", "note": "maqueta" }, { "minutes": 30 }],
          "comments": [{ "author": "Marta Gómez", "text": "¿Lo vemos el lunes?", "date": "2026-12-09" }, { "text": "Sí" }] },
        { "key": "cu-2", "parent": "cu-1", "title": "Elegir tipografía", "status": "complete", "completed_at": "2026-12-11" },
        { "key": "cu-3", "title": "Sin lista" },
        { "title": "   " },
        { "key": "cu-4", "title": "Campo raro", "list": "Web", "fields": { "No existe": 1 }, "priority": "altísima" }
    ])
}

#[tokio::test]
async fn migracion_por_lotes() {
    let (db, who) = setup().await;
    // Vista previa: no crea nada
    let preview = elyptia_mcp::call_tool(&db, &who, "import_tasks", json!({ "space_id": 1, "tasks": lote(), "dry_run": true })).await.unwrap();
    assert_eq!(preview["people_created"], json!(["Marta Gómez"]), "{preview}");
    assert_eq!((preview["time_entries"].clone(), preview["comments"].clone()), (json!(2), json!(2)));
    assert_eq!(preview["lists_created"], json!(["Web", "Importadas"]));
    assert!(preview.get("columns").is_none());
    assert_eq!(db.list_users().await.unwrap().len(), 1);

    let r = elyptia_mcp::call_tool(&db, &who, "import_tasks", json!({ "space_id": 1, "tasks": lote() })).await.unwrap();
    assert_eq!(r["created"], 4, "{r}");
    assert!(r["errors"].to_string().contains("sin título"), "{r}");
    let warnings = r["warnings"].to_string();
    assert!(warnings.contains("No existe") && warnings.contains("prioridades"), "{warnings}");
    let ids = r["ids"].as_object().unwrap();
    let (uno, dos) = (ids["cu-1"].as_i64().unwrap(), ids["cu-2"].as_i64().unwrap());

    let t = db.task_detail(&who, uno).await.unwrap();
    let mut who_names: Vec<String> = t.task.assignees.iter().map(|a| a.name.clone()).collect();
    who_names.sort();
    assert_eq!(who_names, ["Marta Gómez", "Wil"]);
    assert_eq!((t.task.status_name.as_str(), t.task.priority, t.task.due_date.as_deref()), ("in review", 2, Some("2026-12-20")));
    assert!(t.task.created_at.starts_with("2025-12-05") || t.task.created_at.starts_with("2025-12-06"), "{}", t.task.created_at);
    assert_eq!(t.task.created_via.as_deref(), Some("Importación: Claude Code"));
    let mut time: Vec<(String, i64, String)> = t.time_entries.iter().map(|e| (e.user_name.clone(), e.duration / 60, e.note.clone())).collect();
    time.sort();
    assert_eq!(time, [("Marta Gómez".into(), 90, "maqueta".into()), ("Wil".into(), 30, String::new())], "el tiempo sin persona es del primer responsable");
    let comments: Vec<(String, String)> = t.comments.iter().map(|c| (c.author.clone(), c.body.clone())).collect();
    assert_eq!(comments, [("Marta Gómez".into(), "¿Lo vemos el lunes?".into()), ("Wil".into(), "Sí".into())]);
    let sub = db.task_detail(&who, dos).await.unwrap();
    assert_eq!(sub.task.parent_id, Some(uno));
    assert!(sub.task.is_done);
    // Sin notificaciones por importar
    assert!(db.inbox(&who, true, 50).await.unwrap().is_empty());

    // Segundo lote: una subtarea de una tarea ya importada, con parent_id
    let r2 = elyptia_mcp::call_tool(&db, &who, "import_tasks", json!({ "space_id": 1, "tasks": [
        { "key": "cu-9", "parent_id": uno, "title": "Revisar contraste", "assignees": ["marta gómez"] }
    ] }))
    .await
    .unwrap();
    assert_eq!(r2["people_created"], json!([]), "Marta ya existe: {r2}");
    let nueva = db.task_detail(&who, r2["ids"]["cu-9"].as_i64().unwrap()).await.unwrap();
    assert_eq!(nueva.task.parent_id, Some(uno));
    assert_eq!(nueva.task.assignees[0].name, "Marta Gómez");
    assert_eq!(db.list_users().await.unwrap().len(), 2);

    // Campos desconocidos en una tarea: error claro
    let bad = elyptia_mcp::call_tool(&db, &who, "import_tasks", json!({ "space_id": 1, "tasks": [{ "title": "x", "nope": 1 }] })).await;
    assert!(bad.unwrap_err().contains("nope"));
    // Un token de solo lectura no puede importar
    let ro = who.clone().with_scope(Scope { read_only: true, ..Default::default() });
    assert!(elyptia_mcp::call_tool(&db, &ro, "import_tasks", json!({ "space_id": 1, "tasks": lote() })).await.is_err());
}
