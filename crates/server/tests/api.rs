//! Tests de la API HTTP v1 contra una base de datos en memoria.

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use orbita_core::Db;
use serde_json::{json, Value};
use tower::ServiceExt;

async fn app() -> Router {
    orbita_server::router(Db::open_in_memory().await.expect("db en memoria"))
}

async fn send(app: &Router, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let mut req = Request::builder().method(method).uri(uri);
    let body = match body {
        Some(v) => {
            req = req.header(header::CONTENT_TYPE, "application/json");
            Body::from(v.to_string())
        }
        None => Body::empty(),
    };
    let res = app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
    let status = res.status();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    let value = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
    (status, value)
}

async fn get_raw(app: &Router, uri: &str) -> (StatusCode, String, String) {
    let res = app
        .clone()
        .oneshot(Request::get(uri).body(Body::empty()).unwrap())
        .await
        .unwrap();
    let status = res.status();
    let ct = res
        .headers()
        .get(header::CONTENT_TYPE)
        .map(|v| v.to_str().unwrap().to_string())
        .unwrap_or_default();
    let bytes = res.into_body().collect().await.unwrap().to_bytes();
    (status, ct, String::from_utf8_lossy(&bytes).into_owned())
}

#[tokio::test]
async fn arbol_inicial() {
    let app = app().await;
    let (status, tree) = send(&app, "GET", "/api/v1/tree", None).await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(tree[0]["name"], "Personal");
    assert_eq!(tree[0]["lists"][0]["statuses"].as_array().unwrap().len(), 3);
}

#[tokio::test]
async fn ciclo_de_vida_de_una_tarea() {
    let app = app().await;

    let (status, task) = send(
        &app,
        "POST",
        "/api/v1/tasks",
        Some(json!({ "list_id": 1, "title": "Escribir tests", "priority": 2, "tags": ["rust"] })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    let id = task["id"].as_i64().unwrap();
    assert_eq!(task["status_name"], "Por hacer");

    let (_, sub) = send(&app, "POST", "/api/v1/tasks", Some(json!({ "parent_id": id, "title": "Sub" }))).await;
    assert_eq!(sub["list_id"], 1);

    let (status, patched) = send(
        &app,
        "PATCH",
        &format!("/api/v1/tasks/{id}"),
        Some(json!({ "due_date": "2026-12-31", "title": "Escribir más tests" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);
    assert_eq!(patched["due_date"], "2026-12-31");

    // null borra la fecha
    let (_, cleared) = send(&app, "PATCH", &format!("/api/v1/tasks/{id}"), Some(json!({ "due_date": null }))).await;
    assert_eq!(cleared["due_date"], Value::Null);

    let (_, done) = send(&app, "POST", &format!("/api/v1/tasks/{id}/complete"), None).await;
    assert_eq!(done["is_done"], true);

    let (status, _) = send(
        &app,
        "POST",
        &format!("/api/v1/tasks/{id}/comments"),
        Some(json!({ "body": "Listo", "author": "agente" })),
    )
    .await;
    assert_eq!(status, StatusCode::OK);

    let (_, detail) = send(&app, "GET", &format!("/api/v1/tasks/{id}"), None).await;
    assert_eq!(detail["subtasks"].as_array().unwrap().len(), 1);
    assert_eq!(detail["comments"][0]["author"], "agente");

    let (_, listed) = send(&app, "GET", "/api/v1/tasks?list_id=1&top_level=true", None).await;
    assert_eq!(listed.as_array().unwrap().len(), 1);

    let (status, _) = send(&app, "DELETE", &format!("/api/v1/tasks/{id}"), None).await;
    assert_eq!(status, StatusCode::NO_CONTENT);
    let (status, body) = send(&app, "GET", &format!("/api/v1/tasks/{id}"), None).await;
    assert_eq!(status, StatusCode::NOT_FOUND);
    assert!(body["error"].as_str().unwrap().contains("tarea"));
}

#[tokio::test]
async fn errores_de_validacion() {
    let app = app().await;
    let (status, body) = send(
        &app,
        "POST",
        "/api/v1/tasks",
        Some(json!({ "list_id": 1, "title": "x", "due_date": "mañana" })),
    )
    .await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
    assert!(body["error"].as_str().unwrap().contains("fecha"));

    let (status, _) = send(&app, "POST", "/api/v1/tasks", Some(json!({ "list_id": 1, "title": "  " }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);

    let (status, _) = send(&app, "POST", "/api/v1/tasks", Some(json!({ "list_id": 1, "title": "x", "priority": 9 }))).await;
    assert_eq!(status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn espacios_listas_y_estados() {
    let app = app().await;
    let (_, space) = send(&app, "POST", "/api/v1/spaces", Some(json!({ "name": "Trabajo" }))).await;
    let sid = space["id"].as_i64().unwrap();
    let (_, list) = send(&app, "POST", "/api/v1/lists", Some(json!({ "space_id": sid, "name": "Sprint" }))).await;
    let lid = list["id"].as_i64().unwrap();
    assert_eq!(list["statuses"].as_array().unwrap().len(), 3);

    let (_, status) = send(
        &app,
        "POST",
        &format!("/api/v1/lists/{lid}/statuses"),
        Some(json!({ "name": "Bloqueado" })),
    )
    .await;
    assert_eq!(status["name"], "Bloqueado");

    let (code, _) = send(&app, "DELETE", &format!("/api/v1/spaces/{sid}"), None).await;
    assert_eq!(code, StatusCode::NO_CONTENT);
    let (code, _) = send(&app, "GET", &format!("/api/v1/lists/{lid}"), None).await;
    assert_eq!(code, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn rutas_desconocidas_de_la_api_dan_404_json() {
    let app = app().await;
    for uri in ["/api/v1/nada", "/api/tree", "/api"] {
        let (status, ct, body) = get_raw(&app, uri).await;
        assert_eq!(status, StatusCode::NOT_FOUND, "{uri}");
        assert!(ct.starts_with("application/json"), "{uri}: {ct}");
        assert!(body.contains("error"), "{uri}");
    }
}

#[tokio::test]
async fn la_interfaz_se_sirve_con_fallback_spa() {
    let app = app().await;
    for uri in ["/", "/l/1/board"] {
        let (status, ct, body) = get_raw(&app, uri).await;
        assert_eq!(status, StatusCode::OK, "{uri}");
        assert!(ct.starts_with("text/html"), "{uri}: {ct}");
        assert!(body.contains("<html"), "{uri}");
    }
    let (status, _, _) = get_raw(&app, "/no-existe.js").await;
    assert_eq!(status, StatusCode::NOT_FOUND);
}
