//! Tests de la API HTTP v1 y del endpoint MCP contra una base de datos en memoria.

use axum::body::Body;
use axum::http::{header, Request, StatusCode};
use axum::Router;
use http_body_util::BodyExt;
use elyptia_core::{Db, NewUser};
use elyptia_server::{router, AppState, Options};
use serde_json::{json, Value};
use tower::ServiceExt;

const PASSWORD: &str = "contraseña-segura";

/// Cliente de prueba: guarda la cookie de sesión o un token Bearer.
#[derive(Clone)]
struct Client {
    app: Router,
    cookie: Option<String>,
    bearer: Option<String>,
    csrf: bool,
    /// Cabeceras para la próxima petición.
    extra: Vec<(String, String)>,
}

struct Res {
    status: StatusCode,
    headers: axum::http::HeaderMap,
    json: Value,
    text: String,
    bytes: Vec<u8>,
}

impl Client {
    fn new(app: &Router) -> Self {
        Client { app: app.clone(), cookie: None, bearer: None, csrf: true, extra: Vec::new() }
    }

    fn with_token(app: &Router, token: &str) -> Self {
        Client { bearer: Some(token.into()), ..Client::new(app) }
    }

    async fn send(&mut self, method: &str, uri: &str, body: Option<Value>) -> Res {
        match body {
            Some(v) => self.send_raw(method, uri, "application/json", v.to_string()).await,
            None => self.send_raw(method, uri, "", String::new()).await,
        }
    }

    async fn send_raw(&mut self, method: &str, uri: &str, content_type: &str, body: String) -> Res {
        let mut req = Request::builder().method(method).uri(uri);
        for (k, v) in std::mem::take(&mut self.extra) {
            req = req.header(k, v);
        }
        if let Some(c) = &self.cookie {
            req = req.header(header::COOKIE, format!("elyptia_session={c}"));
        }
        if let Some(t) = &self.bearer {
            req = req.header(header::AUTHORIZATION, format!("Bearer {t}"));
        }
        if self.csrf {
            req = req.header("X-Requested-With", "elyptia");
        }
        let body = if content_type.is_empty() {
            Body::empty()
        } else {
            req = req.header(header::CONTENT_TYPE, content_type);
            Body::from(body)
        };
        let res = self.app.clone().oneshot(req.body(body).unwrap()).await.unwrap();
        let status = res.status();
        let headers = res.headers().clone();
        // Guarda la cookie si el servidor la pone (o la borra).
        if let Some(set) = headers.get(header::SET_COOKIE).and_then(|v| v.to_str().ok()) {
            let value = set.split(';').next().unwrap().trim_start_matches("elyptia_session=");
            self.cookie = (!value.is_empty()).then(|| value.to_string());
        }
        let bytes = res.into_body().collect().await.unwrap().to_bytes();
        let text = String::from_utf8_lossy(&bytes).into_owned();
        let json = serde_json::from_slice(&bytes).unwrap_or(Value::Null);
        Res { status, headers, json, text, bytes: bytes.to_vec() }
    }

    async fn get(&mut self, uri: &str) -> Res {
        self.send("GET", uri, None).await
    }
    async fn post(&mut self, uri: &str, body: Value) -> Res {
        self.send("POST", uri, Some(body)).await
    }
}

async fn fresh(local_key: Option<&str>) -> (Router, AppState) {
    let db = Db::open_in_memory().await.unwrap();
    let state = AppState::new(db, Options { local_key: local_key.map(Into::into), ..Default::default() }).await.unwrap();
    (router(state.clone()), state)
}

/// Servidor con la primera cuenta creada y un cliente con sesión iniciada.
async fn logged_in() -> (Router, AppState, Client) {
    let (app, state) = fresh(None).await;
    let mut c = Client::new(&app);
    let code = state.setup_code().unwrap();
    let r = c
        .post(
            "/api/v1/auth/setup",
            json!({ "code": code, "username": "ana", "name": "Ana", "password": PASSWORD }),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    (app, state, c)
}

#[tokio::test]
async fn configuracion_inicial() {
    let (app, state) = fresh(None).await;
    let mut c = Client::new(&app);

    let r = c.get("/api/v1/auth/status").await;
    assert_eq!(r.json["needs_setup"], true);
    assert_eq!(r.json["user"], Value::Null);

    // Sin sesión no hay datos
    assert_eq!(c.get("/api/v1/tree").await.status, StatusCode::UNAUTHORIZED);

    // Código incorrecto
    let bad = json!({ "code": "AAAA-BBBB-CCCC", "username": "ana", "name": "Ana", "password": PASSWORD });
    assert_eq!(c.post("/api/v1/auth/setup", bad).await.status, StatusCode::UNAUTHORIZED);

    // Código correcto: crea la cuenta y deja la sesión iniciada
    let code = state.setup_code().unwrap().to_lowercase();
    let r = c
        .post("/api/v1/auth/setup", json!({ "code": code, "username": "ana", "name": "Ana", "password": PASSWORD }))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    let set_cookie = r.headers.get(header::SET_COOKIE).unwrap().to_str().unwrap();
    assert!(set_cookie.contains("HttpOnly") && set_cookie.contains("SameSite=Lax"));
    assert!(!set_cookie.contains("Secure"), "sin HTTPS no es Secure");
    assert_eq!(r.json["is_admin"], true);
    assert!(state.setup_code().is_none());

    let r = c.get("/api/v1/auth/status").await;
    assert_eq!(r.json["needs_setup"], false);
    assert_eq!(r.json["user"]["username"], "ana");

    // El espacio inicial ahora es de Ana
    let r = c.get("/api/v1/tree").await;
    assert_eq!(r.json[0]["name"], "Personal");
    assert_eq!(r.json[0]["role"], "owner");

    // Una segunda configuración ya no es posible
    let again = json!({ "code": code, "username": "otro", "name": "Otro", "password": PASSWORD });
    assert_eq!(Client::new(&app).post("/api/v1/auth/setup", again).await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn login_logout_y_csrf() {
    let (app, _, mut c) = logged_in().await;

    // Cookie sin la cabecera CSRF: lectura sí, cambios no
    let mut sin_csrf = Client { csrf: false, ..c.clone() };
    assert_eq!(sin_csrf.get("/api/v1/tree").await.status, StatusCode::OK);
    let r = sin_csrf.post("/api/v1/tasks", json!({ "list_id": 1, "title": "x" })).await;
    assert_eq!(r.status, StatusCode::FORBIDDEN);

    assert_eq!(c.send("POST", "/api/v1/auth/logout", None).await.status, StatusCode::NO_CONTENT);
    assert!(c.cookie.is_none());
    assert_eq!(c.get("/api/v1/tree").await.status, StatusCode::UNAUTHORIZED);

    let mut nuevo = Client::new(&app);
    let r = nuevo.post("/api/v1/auth/login", json!({ "username": "ana", "password": "mala" })).await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    let r = nuevo.post("/api/v1/auth/login", json!({ "username": "Ana", "password": PASSWORD })).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(nuevo.get("/api/v1/auth/me").await.json["name"], "Ana");

    // Cookie Secure detrás de un proxy HTTPS
    let req = Request::post("/api/v1/auth/login")
        .header(header::CONTENT_TYPE, "application/json")
        .header("X-Forwarded-Proto", "https")
        .body(Body::from(json!({ "username": "ana", "password": PASSWORD }).to_string()))
        .unwrap();
    let res = app.clone().oneshot(req).await.unwrap();
    assert!(res.headers()[header::SET_COOKIE].to_str().unwrap().contains("Secure"));
}

#[tokio::test]
async fn cuenta_sesiones_y_contrasena() {
    let (app, _, mut c) = logged_in().await;
    let mut otra = Client::new(&app);
    otra.post("/api/v1/auth/login", json!({ "username": "ana", "password": PASSWORD })).await;

    let r = c.get("/api/v1/auth/sessions").await;
    assert_eq!(r.json.as_array().unwrap().len(), 2);

    let r = c.send("PATCH", "/api/v1/auth/me", Some(json!({ "name": "Ana María" }))).await;
    assert_eq!(r.json["name"], "Ana María");

    let r = c.post("/api/v1/auth/password", json!({ "current": "mala", "new": "nueva-contraseña" })).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    let r = c.post("/api/v1/auth/password", json!({ "current": PASSWORD, "new": "nueva-contraseña" })).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);

    // La otra sesión se cerró; esta sigue
    assert_eq!(otra.get("/api/v1/tree").await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(c.get("/api/v1/tree").await.status, StatusCode::OK);
}

#[tokio::test]
async fn tokens_y_autoria() {
    let (app, _, mut c) = logged_in().await;
    let r = c.post("/api/v1/tokens", json!({ "name": "Claude Code" })).await;
    let secret = r.json["secret"].as_str().unwrap().to_string();
    let token_id = r.json["id"].as_i64().unwrap();
    assert!(secret.starts_with("ely_"));

    // El token no necesita cabecera CSRF y firma con su nombre
    let mut agente = Client { csrf: false, ..Client::with_token(&app, &secret) };
    let r = agente.post("/api/v1/tasks", json!({ "list_id": 1, "title": "Hecha por un agente" })).await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["created_by_name"], "Ana");
    assert_eq!(r.json["created_via"], "Claude Code");
    let task_id = r.json["id"].as_i64().unwrap();

    let r = agente.post(&format!("/api/v1/tasks/{task_id}/comments"), json!({ "body": "Listo" })).await;
    assert_eq!(r.json["author"], "Ana");
    assert_eq!(r.json["via"], "Claude Code");

    // Hecha desde la interfaz: sin "vía"
    let r = c.send("PATCH", &format!("/api/v1/tasks/{task_id}"), Some(json!({ "priority": 1 }))).await;
    assert_eq!(r.json["updated_via"], Value::Null);
    assert_eq!(r.json["created_via"], "Claude Code");

    let r = c.get("/api/v1/tokens").await;
    assert_eq!(r.json[0]["name"], "Claude Code");
    assert!(r.json[0].get("secret").is_none(), "el secreto no se vuelve a mostrar");

    assert_eq!(c.send("DELETE", &format!("/api/v1/tokens/{token_id}"), None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(agente.get("/api/v1/tree").await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn mcp_por_http() {
    let (app, _, mut c) = logged_in().await;
    let secret = c.post("/api/v1/tokens", json!({ "name": "Codex" })).await.json["secret"]
        .as_str()
        .unwrap()
        .to_string();

    // Sin token: 401
    let mut anon = Client { csrf: false, ..Client::new(&app) };
    assert_eq!(anon.post("/mcp", json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" })).await.status, StatusCode::UNAUTHORIZED);
    // Con cookie tampoco: el MCP es para tokens
    assert_eq!(c.post("/mcp", json!({ "jsonrpc": "2.0", "id": 1, "method": "ping" })).await.status, StatusCode::UNAUTHORIZED);

    // Instrucciones del usuario para el espacio
    c.send("PATCH", "/api/v1/spaces/1", Some(json!({ "agent_instructions": "Escribe en español." }))).await;

    let mut mcp = Client { csrf: false, ..Client::with_token(&app, &secret) };
    let r = mcp
        .post("/mcp", json!({ "jsonrpc": "2.0", "id": 1, "method": "initialize", "params": { "protocolVersion": "2025-06-18" } }))
        .await;
    assert_eq!(r.status, StatusCode::OK);
    assert_eq!(r.json["result"]["serverInfo"]["name"], "elyptia");
    assert!(r.json["result"]["instructions"].as_str().unwrap().contains("Escribe en español."));

    // Notificación: 202 sin cuerpo
    let r = mcp.post("/mcp", json!({ "jsonrpc": "2.0", "method": "notifications/initialized" })).await;
    assert_eq!(r.status, StatusCode::ACCEPTED);

    let r = mcp.post("/mcp", json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/list" })).await;
    assert!(r.json["result"]["tools"].as_array().unwrap().len() >= 10);

    let r = mcp
        .post(
            "/mcp",
            json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call",
                    "params": { "name": "create_task", "arguments": { "list_id": 1, "title": "Desde MCP HTTP", "status": "En progreso", "priority": "high" } } }),
        )
        .await;
    assert_eq!(r.json["result"]["isError"], false, "{}", r.text);
    let task: Value = serde_json::from_str(r.json["result"]["content"][0]["text"].as_str().unwrap()).unwrap();
    assert_eq!(task["created_via"], "Codex");
    assert_eq!(task["status_name"], "En progreso");

    // Lotes
    let r = mcp
        .post("/mcp", json!([{ "jsonrpc": "2.0", "id": 4, "method": "ping" }, { "jsonrpc": "2.0", "method": "notifications/x" }]))
        .await;
    assert_eq!(r.json.as_array().unwrap().len(), 1);

    let r = mcp.get("/mcp").await;
    assert_eq!(r.status, StatusCode::METHOD_NOT_ALLOWED);
}

#[tokio::test]
async fn aislamiento_entre_usuarios() {
    let (app, state, mut ana) = logged_in().await;
    state
        .db
        .create_user(NewUser { username: "luis".into(), name: "Luis".into(), password: PASSWORD.into() })
        .await
        .unwrap();
    let task = ana.post("/api/v1/tasks", json!({ "list_id": 1, "title": "Privada" })).await.json["id"].as_i64().unwrap();

    let mut luis = Client::new(&app);
    luis.post("/api/v1/auth/login", json!({ "username": "luis", "password": PASSWORD })).await;
    let tree = luis.get("/api/v1/tree").await.json;
    assert_eq!(tree.as_array().unwrap().len(), 1);
    assert_ne!(tree[0]["id"], 1);
    assert_eq!(luis.get(&format!("/api/v1/tasks/{task}")).await.status, StatusCode::NOT_FOUND);
    assert_eq!(luis.get("/api/v1/tasks").await.json.as_array().unwrap().len(), 0);
    assert_eq!(luis.send("DELETE", "/api/v1/spaces/1", None).await.status, StatusCode::NOT_FOUND);

    // Solo el administrador descarga copias
    assert_eq!(luis.get("/api/v1/backup").await.status, StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn entrada_local_del_escritorio() {
    let (app, _) = fresh(Some("clave-secreta")).await;
    let mut c = Client::new(&app);
    assert_eq!(c.get("/api/v1/auth/status").await.json["local"], true);

    assert_eq!(c.get("/api/v1/auth/local?key=otra").await.status, StatusCode::UNAUTHORIZED);

    let r = c.get("/api/v1/auth/local?key=clave-secreta&next=/l/1/board").await;
    assert_eq!(r.status, StatusCode::SEE_OTHER);
    assert_eq!(r.headers[header::LOCATION], "/l/1/board");
    assert!(c.cookie.is_some());
    assert_eq!(c.get("/api/v1/tree").await.status, StatusCode::OK);

    // No redirige fuera del sitio
    let r = c.get("/api/v1/auth/local?key=clave-secreta&next=//malo.example").await;
    assert_eq!(r.headers[header::LOCATION], "/");

    // Sin clave local configurada, la ruta no sirve
    let (app2, _) = fresh(None).await;
    assert_eq!(Client::new(&app2).get("/api/v1/auth/local?key=").await.status, StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn ciclo_de_vida_de_una_tarea() {
    let (_, _, mut c) = logged_in().await;
    let r = c.post("/api/v1/tasks", json!({ "list_id": 1, "title": "Escribir tests", "priority": 2, "tags": ["rust"] })).await;
    let id = r.json["id"].as_i64().unwrap();
    assert_eq!(r.json["status_name"], "Por hacer");

    let sub = c.post("/api/v1/tasks", json!({ "parent_id": id, "title": "Sub" })).await;
    assert_eq!(sub.json["list_id"], 1);

    let r = c.send("PATCH", &format!("/api/v1/tasks/{id}"), Some(json!({ "due_date": "2026-12-31" }))).await;
    assert_eq!(r.json["due_date"], "2026-12-31");
    let r = c.send("PATCH", &format!("/api/v1/tasks/{id}"), Some(json!({ "due_date": null }))).await;
    assert_eq!(r.json["due_date"], Value::Null);

    let r = c.send("POST", &format!("/api/v1/tasks/{id}/complete"), None).await;
    assert_eq!(r.json["is_done"], true);

    let r = c.get(&format!("/api/v1/tasks/{id}")).await;
    assert_eq!(r.json["subtasks"].as_array().unwrap().len(), 1);

    let r = c.post("/api/v1/tasks", json!({ "list_id": 1, "title": "x", "due_date": "mañana" })).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert!(r.json["error"].as_str().unwrap().contains("fecha"));

    assert_eq!(c.send("DELETE", &format!("/api/v1/tasks/{id}"), None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(c.get(&format!("/api/v1/tasks/{id}")).await.status, StatusCode::NOT_FOUND);
}

#[tokio::test]
async fn rutas_desconocidas_e_interfaz() {
    let (app, _) = fresh(None).await;
    let mut c = Client::new(&app);
    for uri in ["/api/v1/nada", "/api/tree", "/api"] {
        let r = c.get(uri).await;
        assert_eq!(r.status, StatusCode::NOT_FOUND, "{uri}");
        assert!(r.json["error"].is_string(), "{uri}");
    }
    for uri in ["/", "/l/1/board", "/login"] {
        let r = c.get(uri).await;
        assert_eq!(r.status, StatusCode::OK, "{uri}");
        assert!(r.text.contains("<html"), "{uri}");
    }
    assert_eq!(c.get("/no-existe.js").await.status, StatusCode::NOT_FOUND);
    assert_eq!(c.get("/api/v1/health").await.json["ok"], true);
}

#[tokio::test]
async fn fase2_api() {
    let (_, _, mut c) = logged_in().await;

    // Carpeta + lista dentro
    let folder = c.post("/api/v1/folders", json!({ "space_id": 1, "name": "Clientes" })).await.json;
    let list = c
        .post("/api/v1/lists", json!({ "space_id": 1, "name": "Acme", "folder_id": folder["id"] }))
        .await
        .json;
    assert_eq!(list["folder_id"], folder["id"]);
    let tree = c.get("/api/v1/tree").await.json;
    assert_eq!(tree[0]["folders"][0]["name"], "Clientes");
    assert_eq!(tree[0]["members"][0]["username"], "ana");

    // Campo personalizado de selección
    let field = c
        .post(
            "/api/v1/spaces/1/fields",
            json!({ "name": "Esfuerzo", "kind": "select", "options": [{ "name": "S" }, { "name": "M" }, { "name": "L" }] }),
        )
        .await
        .json;
    let fid = field["id"].to_string();
    let me = c.get("/api/v1/auth/me").await.json["id"].as_i64().unwrap();

    let r = c
        .post(
            "/api/v1/tasks",
            json!({ "list_id": 1, "title": "Informe", "start_date": "2026-12-01", "due_date": "2026-12-05",
                    "assignees": [me], "recurrence": { "freq": "weekly", "interval": 1 }, "fields": { "Esfuerzo": "M" } }),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let task = r.json;
    let id = task["id"].as_i64().unwrap();
    assert_eq!(task["assignees"][0]["username"], "ana");
    assert_eq!(task["recurrence"]["freq"], "weekly");
    assert_eq!(task["fields"][&fid], field["options"][1]["id"]);

    // Completar una recurrente la reabre una semana después
    let r = c.send("POST", &format!("/api/v1/tasks/{id}/complete"), None).await;
    assert_eq!(r.json["is_done"], false);
    assert_eq!(r.json["due_date"], "2026-12-12");

    // Dependencias
    let other = c.post("/api/v1/tasks", json!({ "list_id": 1, "title": "Datos" })).await.json["id"].as_i64().unwrap();
    let r = c.post(&format!("/api/v1/tasks/{id}/dependencies"), json!({ "depends_on": other })).await;
    assert_eq!(r.json["blocked_by"][0]["id"], other);
    assert_eq!(r.json["blocked"], true);
    let r = c.post(&format!("/api/v1/tasks/{other}/dependencies"), json!({ "depends_on": id })).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "ciclo");
    let r = c.send("DELETE", &format!("/api/v1/tasks/{id}/dependencies/{other}"), None).await;
    assert!(r.json["blocked_by"].as_array().unwrap().is_empty());

    // Tiempo
    let r = c.post(&format!("/api/v1/tasks/{id}/timer"), json!({})).await;
    assert_eq!(r.json["ended_at"], Value::Null);
    assert_eq!(c.get("/api/v1/timer").await.json["task_id"], id);
    let r = c.post("/api/v1/timer/stop", json!({})).await;
    assert!(r.json["ended_at"].is_string());
    assert_eq!(c.get("/api/v1/timer").await.json, Value::Null);
    let r = c.post(&format!("/api/v1/tasks/{id}/time"), json!({ "minutes": 30, "note": "Revisión" })).await;
    assert_eq!(r.json["duration"], 1800);
    let entry = r.json["id"].as_i64().unwrap();
    assert_eq!(c.send("DELETE", &format!("/api/v1/time/{entry}"), None).await.status, StatusCode::NO_CONTENT);

    // Actividad
    let activity = c.get(&format!("/api/v1/tasks/{id}/activity")).await.json;
    let kinds: Vec<&str> = activity.as_array().unwrap().iter().map(|a| a["kind"].as_str().unwrap()).collect();
    assert!(kinds.contains(&"task_created") && kinds.contains(&"task_recurred") && kinds.contains(&"dependency_added"));

    // Vistas guardadas
    let v = c
        .post("/api/v1/lists/1/views", json!({ "name": "Mías", "kind": "table", "config": { "filters": [] } }))
        .await
        .json;
    assert_eq!(c.get("/api/v1/lists/1/views").await.json[0]["name"], "Mías");
    let r = c.send("PATCH", &format!("/api/v1/views/{}", v["id"]), Some(json!({ "name": "Las mías" }))).await;
    assert_eq!(r.json["name"], "Las mías");

    // Filtros nuevos
    let r = c.get(&format!("/api/v1/tasks?assignee_id={me}&due_from=2026-12-10")).await;
    assert_eq!(r.json.as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn bandeja_por_agente() {
    let (app, _, mut c) = logged_in().await;
    let secret = c.post("/api/v1/tokens", json!({ "name": "Claude Code" })).await.json["secret"]
        .as_str()
        .unwrap()
        .to_string();
    let mut agente = Client { csrf: false, ..Client::with_token(&app, &secret) };
    let id = agente.post("/api/v1/tasks", json!({ "list_id": 1, "title": "Del agente" })).await.json["id"].as_i64().unwrap();
    agente.send("POST", &format!("/api/v1/tasks/{id}/complete"), None).await;

    assert_eq!(c.get("/api/v1/inbox/count").await.json["unread"], 2);
    let inbox = c.get("/api/v1/inbox?unread=true").await.json;
    assert_eq!(inbox[0]["kind"], "task_completed");
    assert_eq!(inbox[0]["via"], "Claude Code");
    assert!(inbox[0]["notification_id"].is_i64() && inbox[0]["id"].is_i64());
    let r = c.post("/api/v1/inbox/read", json!({ "ids": [inbox[0]["notification_id"]] })).await;
    assert_eq!(r.json["marked"], 1);
    let r = c.post("/api/v1/inbox/read", json!({})).await;
    assert_eq!(r.json["marked"], 1);
    assert_eq!(c.get("/api/v1/inbox/count").await.json["unread"], 0);
}

#[tokio::test]
async fn mcp_fase2() {
    let (app, _, mut c) = logged_in().await;
    c.post("/api/v1/spaces/1/fields", json!({ "name": "Cliente", "kind": "select", "options": [{ "name": "Acme" }] })).await;
    let secret = c.post("/api/v1/tokens", json!({ "name": "Codex" })).await.json["secret"].as_str().unwrap().to_string();
    let mut mcp = Client { csrf: false, ..Client::with_token(&app, &secret) };
    let call = |name: &str, args: Value| json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } });
    let parse = |r: &Res| -> Value {
        assert_eq!(r.json["result"]["isError"], false, "{}", r.text);
        serde_json::from_str(r.json["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    };

    let spaces = parse(&mcp.post("/mcp", call("list_spaces", json!({}))).await);
    assert_eq!(spaces["spaces"][0]["fields"][0]["options"][0], "Acme");

    let task = parse(
        &mcp.post(
            "/mcp",
            call("create_task", json!({ "list_id": 1, "title": "Facturar", "assignees": ["me"], "due_date": "2026-12-31",
                                         "recurrence": "monthly", "fields": { "Cliente": "acme" } })),
        )
        .await,
    );
    assert_eq!(task["assignees"][0], "ana");
    assert_eq!(task["fields"]["Cliente"], "Acme");
    assert_eq!(task["priority"], "none");
    let id = task["id"].as_i64().unwrap();

    let listed = parse(&mcp.post("/mcp", call("list_tasks", json!({ "assignee": "me" }))).await);
    assert_eq!(listed["count"], 1);
    assert_eq!(listed["tasks"][0]["fields"]["Cliente"], "Acme");

    let log = parse(&mcp.post("/mcp", call("log_time", json!({ "task_id": id, "minutes": 25 }))).await);
    assert_eq!(log["duration"], 1500);

    let done = parse(&mcp.post("/mcp", call("complete_task", json!({ "id": id }))).await);
    assert_eq!(done["due_date"], "2027-01-31", "recurrente: se reabre al mes siguiente");

    let detail = parse(&mcp.post("/mcp", call("get_task", json!({ "id": id }))).await);
    assert_eq!(detail["fields"]["Cliente"], "Acme");
    assert_eq!(detail["time_entries"].as_array().unwrap().len(), 1);

    let inbox = parse(&mcp.post("/mcp", call("get_inbox", json!({ "mark_read": true }))).await);
    assert!(inbox["count"].as_i64().unwrap() >= 2);
    let inbox = parse(&mcp.post("/mcp", call("get_inbox", json!({}))).await);
    assert_eq!(inbox["count"], 0);

    // Errores útiles para el agente
    let r = mcp.post("/mcp", call("update_task", json!({ "id": id, "fields": { "Cliente": "Nadie" } }))).await;
    assert_eq!(r.json["result"]["isError"], true);
    assert!(r.json["result"]["content"][0]["text"].as_str().unwrap().contains("Disponibles: Acme"));
}

#[tokio::test]
async fn fase3_docs_sprints_plantillas_paneles() {
    let (_, _, mut c) = logged_in().await;
    let task = c.post("/api/v1/tasks", json!({ "list_id": 1, "title": "Diseñar API" })).await.json["id"].as_i64().unwrap();

    // Docs en Markdown con mención
    let r = c
        .post("/api/v1/docs", json!({ "space_id": 1, "title": "Plan", "markdown": format!("# Plan\n\n- [ ] [@Diseñar API](elyptia://task/{task})") }))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let doc = r.json["id"].as_i64().unwrap();
    assert_eq!(r.json["mentions"][0]["id"], task);
    assert_eq!(r.json["content"]["content"][1]["type"], "taskList");
    assert_eq!(c.get("/api/v1/docs?space_id=1&q=plan").await.json.as_array().unwrap().len(), 1);
    let r = c.send("PATCH", &format!("/api/v1/docs/{doc}"), Some(json!({ "append_markdown": "Nota final" }))).await;
    assert!(r.json["markdown"].as_str().unwrap().ends_with("Nota final"));
    assert_eq!(c.get(&format!("/api/v1/tasks/{task}")).await.json["mentioned_in"][0]["title"], "Plan");

    // Sprint con puntos
    let sprint = c
        .post("/api/v1/spaces/1/sprints", json!({ "name": "S1", "start_date": "2026-12-01", "end_date": "2026-12-14" }))
        .await
        .json;
    let r = c.send("PATCH", &format!("/api/v1/tasks/{task}"), Some(json!({ "sprint_id": sprint["id"], "points": 5 }))).await;
    assert_eq!((r.json["sprint_id"].clone(), r.json["points"].clone()), (sprint["id"].clone(), json!(5.0)));
    let report = c.get(&format!("/api/v1/sprints/{}/report", sprint["id"])).await.json;
    assert_eq!((report["unit"].as_str(), report["total"].as_f64()), (Some("points"), Some(5.0)));
    assert_eq!(report["burndown"].as_array().unwrap().len(), 14);

    // Plantilla de tarea
    let tpl = c.post(&format!("/api/v1/tasks/{task}/template"), json!({ "name": "API" })).await.json;
    let r = c.post(&format!("/api/v1/templates/{}/apply", tpl["id"]), json!({ "list_id": 1, "name": "Diseñar API v2" })).await;
    assert_eq!(r.json["title"], "Diseñar API v2");
    assert_eq!(c.get("/api/v1/spaces/1/templates").await.json.as_array().unwrap().len(), 1);

    // Panel y estadísticas
    let d = c.post("/api/v1/spaces/1/dashboards", json!({ "name": "Resumen", "widgets": [{ "type": "totals" }] })).await.json;
    assert_eq!(d["widgets"][0]["type"], "totals");
    let stats = c.get("/api/v1/spaces/1/stats").await.json;
    assert_eq!(stats["totals"]["open"], 2);
    assert_eq!(stats["completed_per_week"].as_array().unwrap().len(), 8);
}

#[tokio::test]
async fn fase3_automatizaciones() {
    let (_, _, mut c) = logged_in().await;
    let r = c
        .post(
            "/api/v1/spaces/1/automations",
            json!({ "name": "Etiquetar urgentes", "trigger": { "event": "task_created" },
                    "conditions": [{ "field": "priority", "op": "is", "value": "urgent" }],
                    "actions": [{ "type": "add_tag", "tag": "urgente" }, { "type": "add_assignee", "user": "me" }] }),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let t = c.post("/api/v1/tasks", json!({ "list_id": 1, "title": "Caída", "priority": 1 })).await.json;
    let t = c.get(&format!("/api/v1/tasks/{}", t["id"])).await.json;
    assert_eq!(t["tags"][0], "urgente");
    assert_eq!(t["assignees"][0]["username"], "ana");
    assert!(t["activity"].as_array().unwrap().iter().any(|x| x["via"] == "Automatización: Etiquetar urgentes"));

    let bad = c.post("/api/v1/spaces/1/automations", json!({ "name": "x", "trigger": { "event": "nunca" }, "actions": [] })).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);
    let id = r.json["id"].as_i64().unwrap();
    let r = c.send("PATCH", &format!("/api/v1/automations/{id}"), Some(json!({ "enabled": false }))).await;
    assert_eq!(r.json["enabled"], false);
}

#[tokio::test]
async fn fase3_recordatorios_por_ntfy_y_escritorio() {
    use std::sync::{Arc, Mutex};
    // Servidor ntfy falso
    let received: Arc<Mutex<Vec<(String, String)>>> = Arc::default();
    let sink = received.clone();
    let ntfy = Router::new().route(
        "/{topic}",
        axum::routing::post(move |headers: axum::http::HeaderMap, body: String| {
            let sink = sink.clone();
            async move {
                let title = headers.get("Title").map(|v| v.to_str().unwrap_or("").to_string()).unwrap_or_default();
                sink.lock().unwrap().push((title, body));
                "ok"
            }
        }),
    );
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let ntfy_addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, ntfy).await.unwrap() });

    // Elyptia con aviso para el escritorio
    let desktop: Arc<Mutex<Vec<String>>> = Arc::default();
    let seen = desktop.clone();
    let db = Db::open_in_memory().await.unwrap();
    let state = AppState::new(
        db,
        Options { on_reminder: Some(Arc::new(move |r| seen.lock().unwrap().push(r.task_title.clone()))), ..Default::default() },
    )
    .await
    .unwrap();
    let app = router(state.clone());
    let mut c = Client::new(&app);
    let code = state.setup_code().unwrap();
    c.post("/api/v1/auth/setup", json!({ "code": code, "username": "ana", "name": "Ana", "password": PASSWORD })).await;

    let r = c.send("PATCH", "/api/v1/settings", Some(json!({ "ntfy_url": format!("http://{ntfy_addr}/elyptia") }))).await;
    assert_eq!(r.json["ntfy_url"], format!("http://{ntfy_addr}/elyptia"));
    assert_eq!(c.send("PATCH", "/api/v1/settings", Some(json!({ "otra": 1 }))).await.status, StatusCode::BAD_REQUEST);
    // La introducción se marca como vista por usuario
    assert_eq!(c.get("/api/v1/settings").await.json.get("onboarding_done"), None);
    let r = c.send("PATCH", "/api/v1/settings", Some(json!({ "onboarding_done": true }))).await;
    assert_eq!(r.json["onboarding_done"], true);

    let t = c.post("/api/v1/tasks", json!({ "list_id": 1, "title": "Pagar impuestos" })).await.json["id"].as_i64().unwrap();
    let r = c.post(&format!("/api/v1/tasks/{t}/reminders"), json!({ "remind_at": "2020-01-01T09:00:00Z", "note": "Vence hoy" })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);

    assert_eq!(elyptia_server::deliver_reminders(&state).await.unwrap(), 1);
    assert_eq!(received.lock().unwrap().as_slice(), [("Pagar impuestos".to_string(), "Vence hoy".to_string())]);
    assert_eq!(desktop.lock().unwrap().as_slice(), ["Pagar impuestos".to_string()]);
    let inbox = c.get("/api/v1/inbox?unread=true").await.json;
    assert_eq!(inbox[0]["kind"], "reminder");
    assert_eq!(elyptia_server::deliver_reminders(&state).await.unwrap(), 0, "no se repite");

    // Prueba de canales
    let r = c.post("/api/v1/settings/test-notification", json!({})).await;
    assert_eq!(r.json["ok"], true);
    assert_eq!(received.lock().unwrap().len(), 2);
}

#[tokio::test]
async fn mcp_fase3() {
    let (app, _, mut c) = logged_in().await;
    let secret = c.post("/api/v1/tokens", json!({ "name": "Claude Code" })).await.json["secret"].as_str().unwrap().to_string();
    let mut mcp = Client { csrf: false, ..Client::with_token(&app, &secret) };
    let call = |name: &str, args: Value| json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } });
    let parse = |r: &Res| -> Value {
        assert_eq!(r.json["result"]["isError"], false, "{}", r.text);
        serde_json::from_str(r.json["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let today = elyptia_core::today();
    let s = parse(&mcp.post("/mcp", call("create_sprint", json!({ "space_id": 1, "name": "Actual",
        "start_date": (today - chrono::Duration::days(1)).to_string(), "end_date": (today + chrono::Duration::days(6)).to_string() }))).await);
    let task = parse(&mcp.post("/mcp", call("create_task", json!({ "list_id": 1, "title": "Login", "sprint": "current", "points": 3 }))).await);
    assert_eq!(task["sprint_id"], s["id"]);
    let doc = parse(&mcp.post("/mcp", call("create_doc", json!({ "space_id": 1, "title": "Notas", "markdown": format!("Ver [@Login](elyptia://task/{})", task["id"]) }))).await);
    assert_eq!(doc["mentions"][0]["title"], "Login");
    let doc = parse(&mcp.post("/mcp", call("update_doc", json!({ "id": doc["id"], "markdown": "- Hecho el login" }))).await);
    assert!(doc["markdown"].as_str().unwrap().ends_with("- Hecho el login"));
    let report = parse(&mcp.post("/mcp", call("sprint_report", json!({ "id": s["id"] }))).await);
    assert_eq!(report["total"], 3.0);
    let rem = parse(&mcp.post("/mcp", call("set_reminder", json!({ "task_id": task["id"], "remind_at": "2030-01-01T09:00:00+01:00" }))).await);
    assert_eq!(rem["remind_at"], "2030-01-01T08:00:00.000Z");
    let auto = parse(&mcp.post("/mcp", call("create_automation", json!({ "space_id": 1, "name": "Comentar al cerrar",
        "trigger": { "event": "task_completed" }, "actions": [{ "type": "add_comment", "body": "Bien hecho" }] }))).await);
    assert_eq!(auto["enabled"], true);
    let stats = parse(&mcp.post("/mcp", call("get_stats", json!({ "space_id": 1 }))).await);
    assert_eq!(stats["totals"]["open"], 1);
    let r = mcp.post("/mcp", call("update_task", json!({ "id": task["id"], "sprint": "Inexistente" }))).await;
    assert!(r.json["result"]["content"][0]["text"].as_str().unwrap().contains("Disponibles: Actual"));
}

#[tokio::test]
async fn fase4_tokens_con_alcance() {
    let (app, _, mut c) = logged_in().await;
    let trabajo = c.post("/api/v1/spaces", json!({ "name": "Trabajo" })).await.json["id"].as_i64().unwrap();
    let lista = c.post("/api/v1/lists", json!({ "space_id": trabajo, "name": "Clientes" })).await.json["id"].as_i64().unwrap();
    c.post("/api/v1/tasks", json!({ "list_id": lista, "title": "Del trabajo" })).await;
    c.post("/api/v1/tasks", json!({ "list_id": 1, "title": "Personal" })).await;

    // Validación al crear
    let bad = c.post("/api/v1/tokens", json!({ "name": "x", "space_ids": [999] })).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST, "{}", bad.text);

    // Solo lectura y solo el espacio Trabajo, 30 días
    let r = c
        .post("/api/v1/tokens", json!({ "name": "Lector", "read_only": true, "space_ids": [trabajo], "expires_in_days": 30 }))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!((r.json["read_only"].clone(), r.json["space_ids"].clone()), (json!(true), json!([trabajo])));
    let secret = r.json["secret"].as_str().unwrap().to_string();
    let mut t = Client::with_token(&app, &secret);

    let tree = t.get("/api/v1/tree").await.json;
    assert_eq!(tree.as_array().unwrap().len(), 1, "solo ve su espacio");
    let tasks = t.get("/api/v1/tasks").await.json;
    assert_eq!(tasks.as_array().unwrap().iter().map(|x| x["title"].as_str().unwrap()).collect::<Vec<_>>(), ["Del trabajo"]);
    assert_eq!(t.get("/api/v1/lists/1").await.status, StatusCode::NOT_FOUND);

    let w = t.post("/api/v1/tasks", json!({ "list_id": lista, "title": "No" })).await;
    assert_eq!(w.status, StatusCode::FORBIDDEN);
    assert!(w.text.contains("solo lectura"));
    // No puede gestionar la cuenta (ni siquiera leer los tokens)
    assert_eq!(t.get("/api/v1/tokens").await.status, StatusCode::FORBIDDEN);
    assert_eq!(t.get("/api/v1/backup").await.status, StatusCode::FORBIDDEN);

    // Último uso con IP (detrás de un proxy) y cliente
    let mut req_ip = Client::with_token(&app, &secret);
    req_ip.send("GET", "/api/v1/tree", None).await;
    let list = c.get("/api/v1/tokens").await.json;
    let info = list.as_array().unwrap().iter().find(|x| x["name"] == "Lector").unwrap().clone();
    assert!(info["last_used_at"].is_string());

    // Limitado a espacios pero con escritura: escribe en el suyo, no fuera ni crea espacios
    let r = c.post("/api/v1/tokens", json!({ "name": "Agente del trabajo", "space_ids": [trabajo] })).await;
    let mut w = Client::with_token(&app, r.json["secret"].as_str().unwrap());
    assert_eq!(w.post("/api/v1/tasks", json!({ "list_id": lista, "title": "Sí" })).await.status, StatusCode::OK);
    assert_eq!(w.post("/api/v1/tasks", json!({ "list_id": 1, "title": "No" })).await.status, StatusCode::NOT_FOUND);
    assert_eq!(w.post("/api/v1/spaces", json!({ "name": "Otro" })).await.status, StatusCode::FORBIDDEN);
    assert_eq!(w.post("/api/v1/tokens", json!({ "name": "Escalada" })).await.status, StatusCode::FORBIDDEN);

    // MCP de solo lectura: solo herramientas de consulta
    let mut mcp = Client { csrf: false, ..Client::with_token(&app, &secret) };
    let tools = mcp.post("/mcp", json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/list" })).await.json;
    let names: Vec<&str> = tools["result"]["tools"].as_array().unwrap().iter().map(|t| t["name"].as_str().unwrap()).collect();
    assert!(names.contains(&"list_tasks") && !names.contains(&"create_task"), "{names:?}");
    let r = mcp
        .post("/mcp", json!({ "jsonrpc": "2.0", "id": 2, "method": "tools/call", "params": { "name": "create_task", "arguments": { "list_id": lista, "title": "x" } } }))
        .await;
    assert_eq!(r.json["result"]["isError"], true);
    assert!(r.json["result"]["content"][0]["text"].as_str().unwrap().contains("solo lectura"));
    let r = mcp
        .post("/mcp", json!({ "jsonrpc": "2.0", "id": 3, "method": "tools/call", "params": { "name": "list_tasks", "arguments": {} } }))
        .await;
    assert!(r.json["result"]["content"][0]["text"].as_str().unwrap().contains("Del trabajo"));
    assert!(!r.json["result"]["content"][0]["text"].as_str().unwrap().contains("\"Personal\""));
}

#[tokio::test]
async fn fase4_token_caducado() {
    let (app, state, mut c) = logged_in().await;
    let r = c.post("/api/v1/tokens", json!({ "name": "Temporal", "expires_in_days": 1 })).await;
    let id = r.json["id"].as_i64().unwrap();
    let mut t = Client::with_token(&app, r.json["secret"].as_str().unwrap());
    assert_eq!(t.get("/api/v1/tree").await.status, StatusCode::OK);
    // Se adelanta la caducidad
    state.db.expire_token_for_tests(id).await;
    let r = t.get("/api/v1/tree").await;
    assert_eq!(r.status, StatusCode::UNAUTHORIZED);
    assert!(r.text.contains("caducó"), "{}", r.text);
}

#[tokio::test]
async fn fase4_exportar_e_importar() {
    let (_, _, mut c) = logged_in().await;
    let t = c.post("/api/v1/tasks", json!({ "list_id": 1, "title": "Exportable", "priority": 2 })).await.json["id"].as_i64().unwrap();
    c.post("/api/v1/docs", json!({ "space_id": 1, "title": "Plan", "markdown": format!("Ver [@Exportable](elyptia://task/{t})") })).await;

    // JSON completo
    let r = c.get("/api/v1/export?format=json&space_id=1").await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert!(r.headers[header::CONTENT_DISPOSITION].to_str().unwrap().contains("elyptia-personal-"));
    assert_eq!(r.json["format"], "elyptia-export");
    let export = r.json.clone();

    // Vista previa y luego importación de verdad
    let preview = c.post("/api/v1/import?dry_run=true", export.clone()).await;
    assert_eq!((preview.json["dry_run"].clone(), preview.json["counts"]["tasks"].clone()), (json!(true), json!(1)));
    assert_eq!(c.get("/api/v1/tree").await.json.as_array().unwrap().len(), 1);
    let r = c.post("/api/v1/import", export).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let new_space = r.json["spaces"][0]["id"].as_i64().unwrap();
    let tasks = c.get(&format!("/api/v1/tasks?space_id={new_space}")).await.json;
    assert_eq!(tasks[0]["title"], "Exportable");
    let bad = c.post("/api/v1/import", json!({ "format": "otra-cosa" })).await;
    assert_eq!(bad.status, StatusCode::BAD_REQUEST);

    // CSV de tareas
    let r = c.get("/api/v1/export?format=csv").await;
    assert!(r.headers[header::CONTENT_TYPE].to_str().unwrap().starts_with("text/csv"));
    assert!(r.text.contains("Exportable"));

    // Docs en ZIP
    let r = c.get("/api/v1/export?format=markdown&space_id=1").await;
    assert_eq!(r.headers[header::CONTENT_TYPE], "application/zip");
    let mut zip = zip::ZipArchive::new(std::io::Cursor::new(r.bytes.clone())).unwrap();
    let mut md = String::new();
    std::io::Read::read_to_string(&mut zip.by_name("Personal/Plan.md").unwrap(), &mut md).unwrap();
    assert!(md.contains(&format!("elyptia://task/{t}")));

    // Importar CSV (vista previa y de verdad)
    let csv = "Nombre;Estado;Vencimiento\nComprar pan;Por hacer;20/12/2026\nPagar luz;Hecho;\n";
    let r = c.send_raw("POST", "/api/v1/import/csv?space_id=1&list_id=1&dry_run=true", "text/csv", csv.into()).await;
    assert_eq!((r.json["rows"].clone(), r.json["created"].clone()), (json!(2), json!(0)), "{}", r.text);
    let r = c.send_raw("POST", "/api/v1/import/csv?space_id=1&list_id=1", "text/csv", csv.into()).await;
    assert_eq!(r.json["created"], 2, "{}", r.text);
    let tasks = c.get("/api/v1/tasks?list_id=1&include_done=true&q=Comprar").await.json;
    assert_eq!(tasks[0]["due_date"], "2026-12-20");
    // Un token de solo lectura puede exportar pero no importar
    let ro = c.post("/api/v1/tokens", json!({ "name": "Lector", "read_only": true })).await.json["secret"].as_str().unwrap().to_string();
    let (app2, _, _) = (c.app.clone(), (), ());
    let mut t = Client::with_token(&app2, &ro);
    assert_eq!(t.get("/api/v1/export?format=json").await.status, StatusCode::OK);
    assert_eq!(t.post("/api/v1/import", json!({})).await.status, StatusCode::FORBIDDEN);
}

/// API de ClickUp de mentira, con las formas de la documentación oficial.
async fn fake_clickup() -> (String, std::sync::Arc<std::sync::atomic::AtomicUsize>) {
    use std::sync::atomic::{AtomicUsize, Ordering};
    let calls = std::sync::Arc::new(AtomicUsize::new(0));
    let counter = calls.clone();
    let handler = move |headers: axum::http::HeaderMap, uri: axum::http::Uri| {
        let counter = counter.clone();
        async move {
            counter.fetch_add(1, Ordering::SeqCst);
            if headers.get("authorization").and_then(|v| v.to_str().ok()) != Some("pk_test") {
                return (StatusCode::UNAUTHORIZED, axum::Json(json!({ "err": "Token invalid", "ECODE": "OAUTH_025" })));
            }
            let path = uri.path();
            let q = uri.query().unwrap_or("");
            let page = if q.contains("page=1") { 1 } else { 0 };
            let ms = |d: &str| (chrono::NaiveDate::parse_from_str(d, "%Y-%m-%d").unwrap().and_hms_opt(12, 0, 0).unwrap().and_utc().timestamp_millis()).to_string();
            let fields = json!([
                { "id": "cf-dd", "name": "Fase", "type": "drop_down", "value": 1,
                  "type_config": { "options": [{ "id": "op-1", "name": "Idea", "orderindex": 0 }, { "id": "op-2", "name": "Diseño", "orderindex": 1 }] } },
                { "id": "cf-num", "name": "Horas", "type": "number", "value": "8" },
                { "id": "cf-rel", "name": "Relacionada", "type": "tasks", "value": [{ "id": "t3", "name": "Tres" }] },
                { "id": "cf-usr", "name": "Revisor", "type": "users", "value": [{ "id": 9, "username": "wil" }] },
                { "id": "cf-f", "name": "Fórmula", "type": "formula", "value": 3 },
                { "id": "cf-empty", "name": "Vacío", "type": "short_text" }
            ]);
            let body = match path {
                "/api/v2/user" => json!({ "user": { "id": 9, "username": "wil", "email": "wil@example.org" } }),
                "/api/v2/team" => json!({ "teams": [{ "id": "t1", "name": "Mi workspace", "members": [] }] }),
                "/api/v2/team/t1/space" => json!({ "spaces": [{ "id": "s1", "name": "Producto", "color": "#ff5500", "statuses": [
                    { "status": "to do", "type": "open", "orderindex": 0, "color": "#d3d3d3" },
                    { "status": "complete", "type": "closed", "orderindex": 1, "color": "#6bc950" }] }] }),
                "/api/v2/space/s1/folder" => json!({ "folders": [{ "id": "f1", "name": "Clientes", "lists": [] }] }),
                "/api/v2/folder/f1/list" => json!({ "lists": [{ "id": "l1", "name": "Acme", "task_count": "3" }] }),
                "/api/v2/space/s1/list" => json!({ "lists": [{ "id": "l2", "name": "Backlog", "task_count": 1 }] }),
                "/api/v2/list/l1" => json!({ "id": "l1", "statuses": [
                    { "status": "to do", "type": "open", "orderindex": 0, "color": "#d3d3d3" },
                    { "status": "in review", "type": "custom", "orderindex": 1, "color": "#ffcc00" },
                    { "status": "complete", "type": "closed", "orderindex": 2, "color": "#6bc950" }] }),
                "/api/v2/list/l2" => json!({ "id": "l2" }),
                "/api/v2/list/l1/task" if page == 0 => json!({ "last_page": false, "tasks": [
                    { "id": "t1", "name": "Uno", "markdown_description": "**Importante**", "status": { "status": "in review", "type": "custom" },
                      "priority": { "id": "1", "priority": "urgent" }, "due_date": ms("2026-12-20"), "start_date": ms("2026-12-15"),
                      "date_created": "1765000000000", "tags": [{ "name": "web" }], "parent": null,
                      "assignees": [{ "id": 9, "username": "wil" }, { "id": 5, "username": "otra" }], "creator": { "id": 9, "username": "wil" },
                      "points": 3, "custom_fields": fields, "dependencies": [], "time_spent": 5400000 },
                    { "id": "t2", "name": "Sub de uno", "status": { "status": "complete", "type": "closed" }, "priority": null,
                      "date_done": "1765100000000", "parent": "t1", "creator": { "id": 5, "username": "otra" }, "tags": [], "assignees": [] }
                ] }),
                "/api/v2/list/l1/task" => json!({ "last_page": true, "tasks": [
                    { "id": "t3", "name": "Tres", "status": { "status": "to do", "type": "open" }, "priority": { "id": "3" },
                      "tags": [], "assignees": [], "creator": { "id": 9 },
                      "dependencies": [{ "task_id": "t3", "depends_on": "t1", "type": 1 }] }
                ] }),
                "/api/v2/list/l2/task" => json!({ "last_page": true, "tasks": [
                    { "id": "t4", "name": "Idea suelta", "text_content": "texto", "status": { "status": "to do", "type": "open" }, "tags": [], "assignees": [] }
                ] }),
                "/api/v2/task/t1/comment" => json!({ "comments": [
                    { "id": "c2", "comment_text": "Revisado", "user": { "id": 5, "username": "otra" }, "date": "1765300000000" },
                    { "id": "c1", "comment_text": "Empiezo", "user": { "id": 9, "username": "wil" }, "date": "1765200000000" }
                ] }),
                "/api/v2/task/t1/time" => json!({ "data": [
                    { "user": { "id": 9, "username": "wil" }, "time": 3600000, "intervals": [{ "id": "i1", "start": "1765000000000", "end": "1765003600000", "time": "3600000" }] },
                    { "user": { "id": 5, "username": "otra" }, "time": 1800000, "intervals": [{ "id": "i2", "start": "1765010000000", "end": "1765011800000", "time": "1800000" }] }
                ] }),
                p if p.starts_with("/api/v2/task/") => json!({ "comments": [] }),
                "/api/v3/workspaces/t1/docs" => json!({ "docs": [
                    { "id": "d1", "name": "Manual", "parent": { "id": "s1", "type": 4 }, "date_created": 1765400000000_i64 }
                ], "next_cursor": "" }),
                "/api/v3/workspaces/t1/docs/d1/pages" => json!([
                    { "name": "Manual", "content": "# Hola\n\n- [ ] Revisar", "pages": [{ "name": "Detalle", "content": "Texto", "pages": [] }] }
                ]),
                _ => return (StatusCode::NOT_FOUND, axum::Json(json!({ "err": format!("ruta desconocida {path}") }))),
            };
            (StatusCode::OK, axum::Json(body))
        }
    };
    let app = Router::new().fallback(handler);
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, app).await.unwrap() });
    (format!("http://{addr}"), calls)
}

#[tokio::test]
async fn fase4_importar_desde_clickup() {
    let (base, calls) = fake_clickup().await;
    let db = Db::open_in_memory().await.unwrap();
    let state = AppState::new(db, Options { clickup_base: Some(base), ..Default::default() }).await.unwrap();
    let app = router(state.clone());
    let mut c = Client::new(&app);
    let code = state.setup_code().unwrap();
    c.post("/api/v1/auth/setup", json!({ "code": code, "username": "ana", "name": "Ana", "password": PASSWORD })).await;

    // Token incorrecto: error claro
    let r = c.post("/api/v1/import/clickup/preview", json!({ "token": "pk_malo" })).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
    assert!(r.text.contains("token"), "{}", r.text);

    // Vista previa
    let r = c.post("/api/v1/import/clickup/preview", json!({ "token": "pk_test" })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["user"]["username"], "wil");
    assert_eq!(r.json["teams"][0]["spaces"][0]["tasks"], 4);

    // Importación en segundo plano
    let r = c
        .post("/api/v1/import/clickup", json!({ "token": "pk_test", "team_id": "t1", "space_ids": ["s1"], "include_comments": true, "include_docs": true }))
        .await;
    let job = r.json["job_id"].as_str().unwrap().to_string();
    let mut status = Value::Null;
    for _ in 0..200 {
        status = c.get(&format!("/api/v1/import/jobs/{job}")).await.json;
        if status["status"] != "running" {
            break;
        }
        tokio::time::sleep(std::time::Duration::from_millis(25)).await;
    }
    assert_eq!(status["status"], "done", "{status}");
    let report = &status["report"];
    assert_eq!((report["counts"]["tasks"].clone(), report["counts"]["docs"].clone(), report["counts"]["comments"].clone()), (json!(4), json!(2), json!(2)), "{report}");
    let warnings = report["warnings"].to_string();
    assert!(!warnings.contains("asignaciones"), "ya se importan: {warnings}");
    assert_eq!(report["people"], json!(["otra"]), "{report}");
    assert!(warnings.contains("formula"), "{warnings}");
    assert!(calls.load(std::sync::atomic::Ordering::SeqCst) > 10);

    // Lo importado
    let space = report["spaces"][0]["id"].as_i64().unwrap();
    let tree = c.get("/api/v1/tree").await.json;
    let s = tree.as_array().unwrap().iter().find(|s| s["id"] == space).unwrap();
    assert_eq!(s["name"], "Producto");
    assert_eq!(s["folders"][0]["name"], "Clientes");
    let acme = s["lists"].as_array().unwrap().iter().find(|l| l["name"] == "Acme").unwrap();
    let names: Vec<&str> = acme["statuses"].as_array().unwrap().iter().map(|x| x["name"].as_str().unwrap()).collect();
    assert_eq!(names, ["To do", "In review", "Complete"]);
    let backlog = s["lists"].as_array().unwrap().iter().find(|l| l["name"] == "Backlog").unwrap();
    assert_eq!(backlog["statuses"].as_array().unwrap().len(), 2, "estados del espacio");

    let tasks = c.get(&format!("/api/v1/tasks?space_id={space}&include_done=true")).await.json;
    let find = |t: &str| tasks.as_array().unwrap().iter().find(|x| x["title"] == t).unwrap().clone();
    let (uno, sub, tres) = (find("Uno"), find("Sub de uno"), find("Tres"));
    assert_eq!((uno["priority"].clone(), uno["status_name"].clone(), uno["due_date"].clone(), uno["start_date"].clone()), (json!(1), json!("In review"), json!("2026-12-20"), json!("2026-12-15")));
    assert_eq!((uno["tags"].clone(), uno["points"].clone()), (json!(["web"]), json!(3.0)));
    let mut who: Vec<&str> = uno["assignees"].as_array().unwrap().iter().map(|a| a["username"].as_str().unwrap()).collect();
    who.sort();
    assert_eq!(who, ["ana", "otra"], "la otra persona, sin acceso");
    // Tiempo: 60 min de quien importa y 30 de la otra persona
    let detail = c.get(&format!("/api/v1/tasks/{}", uno["id"])).await.json;
    let mut time: Vec<(String, i64)> = detail["time_entries"].as_array().unwrap().iter().map(|e| (e["user_name"].as_str().unwrap().to_string(), e["duration"].as_i64().unwrap() / 60)).collect();
    time.sort();
    assert_eq!(time, [("Ana".to_string(), 60), ("otra".to_string(), 30)], "{detail}");
    // «otra» no puede entrar
    let mut intruso = Client::new(&app);
    assert_eq!(intruso.post("/api/v1/auth/login", json!({ "username": "otra", "password": PASSWORD })).await.status, StatusCode::UNAUTHORIZED);
    assert_eq!(uno["description"], "**Importante**");
    assert_eq!(uno["created_via"], "ClickUp");
    assert_eq!((sub["parent_id"].clone(), sub["is_done"].clone()), (uno["id"].clone(), json!(true)));
    assert!(sub["completed_at"].as_str().unwrap().starts_with("2025-12"));
    assert_eq!(sub["created_via"], "ClickUp: otra");
    // Campos: selección por orderindex, número, relación y persona
    let field_id = |n: &str| s["fields"].as_array().unwrap().iter().find(|f| f["name"] == n).unwrap()["id"].to_string();
    let fase_opts = s["fields"].as_array().unwrap().iter().find(|f| f["name"] == "Fase").unwrap()["options"].clone();
    assert_eq!(uno["fields"][field_id("Fase")], json!("op-2"), "{fase_opts}");
    assert_eq!(uno["fields"][field_id("Horas")], json!(8.0));
    assert_eq!(uno["fields"][field_id("Relacionada")], json!([tres["id"]]));
    assert_eq!(uno["fields"][field_id("Revisor")], uno["assignees"][0]["id"]);
    assert!(s["fields"].as_array().unwrap().iter().all(|f| f["name"] != "Fórmula"));
    // Dependencia y comentarios (en orden, con su autor)
    let d = c.get(&format!("/api/v1/tasks/{}", tres["id"])).await.json;
    assert_eq!(d["blocked_by"][0]["id"], uno["id"]);
    let d = c.get(&format!("/api/v1/tasks/{}", uno["id"])).await.json;
    let comments: Vec<(String, String)> = d["comments"].as_array().unwrap().iter().map(|c| (c["body"].as_str().unwrap().into(), c["via"].as_str().unwrap_or("").into())).collect();
    assert_eq!(comments, [("Empiezo".into(), "ClickUp".into()), ("Revisado".into(), "ClickUp: otra".into())]);
    // Docs con subpáginas
    let docs = c.get(&format!("/api/v1/docs?space_id={space}")).await.json;
    let titles: Vec<&str> = docs.as_array().unwrap().iter().map(|d| d["title"].as_str().unwrap()).collect();
    assert_eq!(titles, ["Manual", "Manual / Detalle"]);
    let doc = c.get(&format!("/api/v1/docs/{}", docs[0]["id"])).await.json;
    assert_eq!(doc["content"]["content"][1]["type"], "taskList");
}

/// Descifra un aviso push como lo haría el navegador (RFC 8291), para comprobar el envío.
fn decrypt_push(body: &[u8], ua_secret: &p256::SecretKey, auth: &[u8]) -> Vec<u8> {
    use aes_gcm::aead::{Aead, KeyInit};
    use p256::elliptic_curve::sec1::ToEncodedPoint;
    let salt = &body[..16];
    assert_eq!(u32::from_be_bytes(body[16..20].try_into().unwrap()), 4096);
    assert_eq!(body[20], 65);
    let as_public = &body[21..86];
    let as_key = p256::PublicKey::from_sec1_bytes(as_public).unwrap();
    let shared = p256::ecdh::diffie_hellman(ua_secret.to_nonzero_scalar(), as_key.as_affine());
    let ua_public = ua_secret.public_key().to_encoded_point(false);
    let mut info = b"WebPush: info\0".to_vec();
    info.extend_from_slice(ua_public.as_bytes());
    info.extend_from_slice(as_public);
    let mut ikm = [0u8; 32];
    hkdf::Hkdf::<sha2::Sha256>::new(Some(auth), shared.raw_secret_bytes().as_slice()).expand(&info, &mut ikm).unwrap();
    let hk = hkdf::Hkdf::<sha2::Sha256>::new(Some(salt), &ikm);
    let (mut cek, mut nonce) = ([0u8; 16], [0u8; 12]);
    hk.expand(b"Content-Encoding: aes128gcm\0", &mut cek).unwrap();
    hk.expand(b"Content-Encoding: nonce\0", &mut nonce).unwrap();
    let mut plain = aes_gcm::Aes128Gcm::new_from_slice(&cek).unwrap().decrypt(aes_gcm::Nonce::from_slice(&nonce), &body[86..]).unwrap();
    assert_eq!(plain.pop(), Some(2), "delimitador de relleno");
    plain
}

#[tokio::test]
async fn fase4_notificaciones_push() {
    use base64::Engine;
    use p256::elliptic_curve::sec1::ToEncodedPoint;
    use std::sync::{Arc, Mutex};
    let b64 = base64::engine::general_purpose::URL_SAFE_NO_PAD;

    // Servicio de push falso: guarda lo recibido; /gone responde 410 (suscripción anulada)
    type Received = Arc<Mutex<Vec<(axum::http::HeaderMap, Vec<u8>)>>>;
    let received: Received = Arc::default();
    let sink = received.clone();
    let push_service = Router::new()
        .route("/push/ok", axum::routing::post(move |h: axum::http::HeaderMap, body: axum::body::Bytes| {
            let sink = sink.clone();
            async move {
                sink.lock().unwrap().push((h, body.to_vec()));
                StatusCode::CREATED
            }
        }))
        .route("/push/gone", axum::routing::post(|| async { StatusCode::GONE }));
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    tokio::spawn(async move { axum::serve(listener, push_service).await.unwrap() });

    let db = Db::open_in_memory().await.unwrap();
    let state = AppState::new(db, Options { push_allow_local: true, ..Default::default() }).await.unwrap();
    let app = router(state.clone());
    let mut c = Client::new(&app);
    let code = state.setup_code().unwrap();
    c.post("/api/v1/auth/setup", json!({ "code": code, "username": "ana", "name": "Ana", "password": PASSWORD })).await;

    let key = c.get("/api/v1/push/key").await.json["public_key"].as_str().unwrap().to_string();
    assert_eq!(b64.decode(&key).unwrap().len(), 65);
    // El «navegador»: su par de claves y su secreto
    let ua_secret = p256::SecretKey::random(&mut rand_core::OsRng);
    let ua_public = b64.encode(ua_secret.public_key().to_encoded_point(false).as_bytes());
    let auth = [7u8; 16];
    for path in ["ok", "gone"] {
        let r = c
            .post("/api/v1/push/subscriptions", json!({ "endpoint": format!("http://{addr}/push/{path}"), "keys": { "p256dh": ua_public, "auth": b64.encode(auth) } }))
            .await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    }
    assert_eq!(c.get("/api/v1/push/subscriptions").await.json.as_array().unwrap().len(), 2);

    // Un recordatorio vencido llega por push, cifrado para este navegador
    let t = c.post("/api/v1/tasks", json!({ "list_id": 1, "title": "Pagar la luz" })).await.json["id"].as_i64().unwrap();
    c.post(&format!("/api/v1/tasks/{t}/reminders"), json!({ "remind_at": "2020-01-01T09:00:00Z", "note": "Vence hoy" })).await;
    assert_eq!(elyptia_server::deliver_reminders(&state).await.unwrap(), 1);
    let got = received.lock().unwrap().clone();
    assert_eq!(got.len(), 1);
    let (headers, body) = &got[0];
    assert_eq!(headers["content-encoding"], "aes128gcm");
    let authz = headers["authorization"].to_str().unwrap();
    assert!(authz.starts_with("vapid t=") && authz.ends_with(&format!("k={key}")), "{authz}");
    let payload: Value = serde_json::from_slice(&decrypt_push(body, &ua_secret, &auth)).unwrap();
    assert_eq!((payload["title"].as_str(), payload["body"].as_str()), (Some("Pagar la luz"), Some("Vence hoy")));
    assert_eq!(payload["url"], format!("/?task={t}"));

    // La suscripción anulada (410) se olvida; la buena queda con su último envío
    let subs = c.get("/api/v1/push/subscriptions").await.json;
    assert_eq!(subs.as_array().unwrap().len(), 1);
    assert!(subs[0]["last_ok_at"].is_string());
    assert!(subs[0].get("p256dh").is_none(), "las claves no se devuelven");

    // Prueba desde Ajustes
    let r = c.post("/api/v1/settings/test-notification", json!({})).await;
    assert_eq!(r.json["push_devices"], 1);
    // Darse de baja
    c.send("DELETE", "/api/v1/push/subscriptions", Some(json!({ "endpoint": format!("http://{addr}/push/ok") }))).await;
    assert!(c.get("/api/v1/push/subscriptions").await.json.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn fase4_push_solo_https() {
    let (_, _, mut c) = logged_in().await;
    let r = c
        .post("/api/v1/push/subscriptions", json!({ "endpoint": "http://192.168.1.5/push", "keys": { "p256dh": "x", "auth": "y" } }))
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn fase4_sin_conexion_ultimo_cambio_e_idempotencia() {
    let (_, _, mut c) = logged_in().await;
    let id = c.post("/api/v1/tasks", json!({ "list_id": 1, "title": "Original" })).await.json["id"].as_i64().unwrap();
    // Cambio en línea ahora
    c.send("PATCH", &format!("/api/v1/tasks/{id}"), Some(json!({ "title": "Desde el portátil" }))).await;
    // Llega uno hecho sin conexión hace 5 minutos (título y prioridad)
    let old = (chrono::Utc::now() - chrono::Duration::minutes(5)).timestamp_millis();
    c.extra.push(("X-Elyptia-Client-Time".into(), old.to_string()));
    let r = c.send("PATCH", &format!("/api/v1/tasks/{id}"), Some(json!({ "title": "Desde el móvil", "priority": 1 }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.headers["x-elyptia-ignored"], "title");
    assert_eq!((r.json["title"].clone(), r.json["priority"].clone()), (json!("Desde el portátil"), json!(1)));
    // Uno posterior sí gana
    let new = (chrono::Utc::now() + chrono::Duration::seconds(2)).timestamp_millis();
    c.extra.push(("X-Elyptia-Client-Time".into(), new.to_string()));
    let r = c.send("PATCH", &format!("/api/v1/tasks/{id}"), Some(json!({ "title": "Desde el móvil" }))).await;
    assert!(r.headers.get("x-elyptia-ignored").is_none());
    assert_eq!(r.json["title"], "Desde el móvil");

    // Reintentar una creación con la misma clave no duplica
    for _ in 0..2 {
        c.extra.push(("X-Elyptia-Idempotency-Key".into(), "crear-123".into()));
        let r = c.post("/api/v1/tasks", json!({ "list_id": 1, "title": "Hecha sin conexión" })).await;
        assert_eq!(r.status, StatusCode::OK);
    }
    let tasks = c.get("/api/v1/tasks?list_id=1&q=sin%20conexi%C3%B3n").await.json;
    assert_eq!(tasks.as_array().unwrap().len(), 1);
    for _ in 0..2 {
        c.extra.push(("X-Elyptia-Idempotency-Key".into(), "coment-1".into()));
        c.post(&format!("/api/v1/tasks/{id}/comments"), json!({ "body": "Una sola vez" })).await;
    }
    assert_eq!(c.get(&format!("/api/v1/tasks/{id}")).await.json["comments"].as_array().unwrap().len(), 1);
}

#[tokio::test]
async fn comentarios_se_editan_y_borran() {
    let (_, _, mut c) = logged_in().await;
    let id = c
        .post("/api/v1/tasks", json!({ "list_id": 1, "title": "Comentarios" }))
        .await
        .json["id"]
        .as_i64()
        .unwrap();
    let comment = c.post(&format!("/api/v1/tasks/{id}/comments"), json!({ "body": "Hola" })).await.json;
    let cid = comment["id"].as_i64().unwrap();
    let r = c
        .send("PATCH", &format!("/api/v1/tasks/{id}/comments/{cid}"), Some(json!({ "body": "Hola, editado" })))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["body"], "Hola, editado");
    assert!(r.json["edited_at"].is_string(), "{}", r.text);
    let r = c.send("DELETE", &format!("/api/v1/tasks/{id}/comments/{cid}"), None).await;
    assert_eq!(r.status, StatusCode::NO_CONTENT);
    assert!(c.get(&format!("/api/v1/tasks/{id}")).await.json["comments"].as_array().unwrap().is_empty());
}

#[tokio::test]
async fn fase4_docs_colaborativos_por_websocket() {
    use futures_util::{SinkExt, StreamExt};
    use tokio_tungstenite::tungstenite::{client::IntoClientRequest, Message};
    use yrs::updates::decoder::Decode;
    use yrs::updates::encoder::Encode;
    use yrs::{GetString, ReadTxn, Text, Transact, XmlFragment};

    let db = Db::open_in_memory().await.unwrap();
    let state = AppState::new(db, Options::default()).await.unwrap();
    let app = router(state.clone());
    let mut c = Client::new(&app);
    let code = state.setup_code().unwrap();
    c.post("/api/v1/auth/setup", json!({ "code": code, "username": "ana", "name": "Ana", "password": PASSWORD })).await;
    let doc_id = c.post("/api/v1/docs", json!({ "space_id": 1, "title": "Acta", "markdown": "Hola" })).await.json["id"].as_i64().unwrap();
    let cookie = format!("elyptia_session={}", c.cookie.clone().unwrap());

    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let addr = listener.local_addr().unwrap();
    let st2 = state.clone();
    tokio::spawn(async move { elyptia_server::serve(st2, listener).await.unwrap() });

    // Lectura de un mensaje de y-websocket: (tipo, subtipo, datos)
    fn parse(m: &[u8]) -> (u8, u8, Vec<u8>) {
        let len_start = 2;
        let mut pos = len_start;
        let mut n = 0usize;
        let mut shift = 0;
        loop {
            let b = m[pos];
            pos += 1;
            n |= ((b & 0x7f) as usize) << shift;
            if b < 0x80 { break; }
            shift += 7;
        }
        (m[0], m[1], m[pos..pos + n].to_vec())
    }
    fn frame(sub: u8, payload: &[u8]) -> Vec<u8> {
        let mut out = vec![0, sub];
        let mut n = payload.len();
        while n >= 0x80 { out.push((n as u8 & 0x7f) | 0x80); n >>= 7; }
        out.push(n as u8);
        out.extend_from_slice(payload);
        out
    }
    // Un «navegador»: se conecta y se sincroniza
    let connect = |origin: Option<&'static str>| {
        let cookie = cookie.clone();
        async move {
            let mut req = format!("ws://{addr}/api/v1/docs/{doc_id}/ws").into_client_request().unwrap();
            req.headers_mut().insert("Cookie", cookie.parse().unwrap());
            if let Some(o) = origin {
                req.headers_mut().insert("Origin", o.parse().unwrap());
            }
            tokio_tungstenite::connect_async(req).await
        }
    };
    let new_client = || {
        let d = elyptia_core::collab::new_doc();
        d.get_or_insert_xml_fragment("default");
        d
    };
    async fn sync(ws: &mut (impl StreamExt<Item = Result<Message, tokio_tungstenite::tungstenite::Error>> + SinkExt<Message> + Unpin), doc: &yrs::Doc) {
        // Paso 1 del servidor → respondemos; pedimos lo que nos falta
        let Some(Ok(Message::Binary(m))) = ws.next().await else { panic!("paso 1") };
        let (_, sub, _) = parse(&m);
        assert_eq!(sub, 0);
        let sv = doc.transact().state_vector().encode_v1();
        let _ = ws.send(Message::Binary(frame(0, &sv).into())).await;
        let Some(Ok(Message::Binary(m))) = ws.next().await else { panic!("paso 2") };
        let (_, sub, diff) = parse(&m);
        assert_eq!(sub, 1);
        doc.transact_mut().apply_update(yrs::Update::decode_v1(&diff).unwrap()).unwrap();
    }
    let text_of = |doc: &yrs::Doc| -> String {
        let f = doc.get_or_insert_xml_fragment("default");
        let txn = doc.transact();
        let mut out = Vec::new();
        for i in 0..f.len(&txn) {
            if let Some(yrs::types::xml::XmlOut::Element(p)) = f.get(&txn, i) {
                out.push(p.get_string(&txn));
            }
        }
        out.join("|")
    };

    // Desde otra web: rechazado
    assert!(connect(Some("http://malvado.example")).await.is_err());

    let (mut a, _) = connect(None).await.unwrap();
    let (mut b, _) = connect(Some(Box::leak(format!("http://{addr}").into_boxed_str()))).await.unwrap();
    let (doc_a, doc_b) = (new_client(), new_client());
    sync(&mut a, &doc_a).await;
    sync(&mut b, &doc_b).await;
    assert_eq!(text_of(&doc_a), "<paragraph>Hola</paragraph>");

    // A escribe: le llega a B
    let update = {
        let f = doc_a.get_or_insert_xml_fragment("default");
        let mut txn = doc_a.transact_mut();
        let Some(yrs::types::xml::XmlOut::Element(p)) = f.get(&txn, 0) else { panic!() };
        let Some(yrs::types::xml::XmlOut::Text(t)) = p.get(&txn, 0) else { panic!() };
        t.insert(&mut txn, 4, ", equipo");
        txn.encode_update_v1()
    };
    a.send(Message::Binary(frame(2, &update).into())).await.unwrap();
    let Some(Ok(Message::Binary(m))) = tokio::time::timeout(std::time::Duration::from_secs(5), b.next()).await.unwrap() else { panic!() };
    let (_, sub, upd) = parse(&m);
    assert_eq!(sub, 2);
    doc_b.transact_mut().apply_update(yrs::Update::decode_v1(&upd).unwrap()).unwrap();
    assert_eq!(text_of(&doc_b), "<paragraph>Hola, equipo</paragraph>");

    // Se guarda (cada segundo) y los agentes lo leen en Markdown
    tokio::time::sleep(std::time::Duration::from_millis(1500)).await;
    let r = c.get(&format!("/api/v1/docs/{doc_id}")).await.json;
    assert_eq!(r["markdown"], "Hola, equipo");

    // Un agente añade por la API: llega a los dos editores
    c.send("PATCH", &format!("/api/v1/docs/{doc_id}"), Some(json!({ "append_markdown": "- Punto nuevo" }))).await;
    for (ws, doc) in [(&mut a, &doc_a), (&mut b, &doc_b)] {
        let Some(Ok(Message::Binary(m))) = tokio::time::timeout(std::time::Duration::from_secs(5), ws.next()).await.unwrap() else { panic!() };
        let (_, _, upd) = parse(&m);
        doc.transact_mut().apply_update(yrs::Update::decode_v1(&upd).unwrap()).unwrap();
        assert!(text_of(doc).contains("Punto nuevo"), "{}", text_of(doc));
    }
}

#[tokio::test]
async fn fase4_todo_sin_conexion_idempotencia_temporizador_y_docs() {
    use base64::Engine;
    use yrs::updates::decoder::Decode;
    use yrs::{GetString, ReadTxn, Text, Transact, XmlFragment};
    let (_, _, mut c) = logged_in().await;

    // Cualquier creación con clave: el reintento recibe la misma respuesta y no duplica
    let mut first = Value::Null;
    for _ in 0..2 {
        c.extra.push(("X-Elyptia-Idempotency-Key".into(), "lista-abc".into()));
        let r = c.post("/api/v1/lists", json!({ "space_id": 1, "name": "Hecha sin red" })).await;
        assert_eq!(r.status, StatusCode::OK, "{}", r.text);
        if first.is_null() {
            first = r.json.clone();
        } else {
            assert_eq!(r.json, first, "misma respuesta");
        }
    }
    let tree = c.get("/api/v1/tree").await.json;
    let n = tree[0]["lists"].as_array().unwrap().iter().filter(|l| l["name"] == "Hecha sin red").count();
    assert_eq!(n, 1);
    // Los errores no se guardan: un reintento corregido funciona
    c.extra.push(("X-Elyptia-Idempotency-Key".into(), "carpeta-1".into()));
    assert_eq!(c.post("/api/v1/folders", json!({ "space_id": 1, "name": "" })).await.status, StatusCode::BAD_REQUEST);
    c.extra.push(("X-Elyptia-Idempotency-Key".into(), "carpeta-1".into()));
    assert_eq!(c.post("/api/v1/folders", json!({ "space_id": 1, "name": "Clientes" })).await.status, StatusCode::OK);

    // Temporizador con la hora en que se pulsó
    let task = c.post("/api/v1/tasks", json!({ "list_id": 1, "title": "Medir" })).await.json["id"].as_i64().unwrap();
    let start = chrono::Utc::now() - chrono::Duration::minutes(50);
    let stop = start + chrono::Duration::minutes(25);
    c.extra.push(("X-Elyptia-Client-Time".into(), start.timestamp_millis().to_string()));
    c.post(&format!("/api/v1/tasks/{task}/timer"), json!({})).await;
    c.extra.push(("X-Elyptia-Client-Time".into(), stop.timestamp_millis().to_string()));
    let r = c.post("/api/v1/timer/stop", json!({})).await;
    assert_eq!(r.json["duration"], 25 * 60, "{}", r.text);
    // Un reloj en el futuro no vale: se usa la hora del servidor
    let future = chrono::Utc::now() + chrono::Duration::days(2);
    c.extra.push(("X-Elyptia-Client-Time".into(), future.timestamp_millis().to_string()));
    let r = c.post(&format!("/api/v1/tasks/{task}/timer"), json!({})).await;
    assert!(r.json["started_at"].as_str().unwrap() < future.to_rfc3339().as_str());
    c.post("/api/v1/timer/stop", json!({})).await;

    // Doc escrito sin conexión: se crea con la misma historia Yjs que el dispositivo
    let device = elyptia_core::collab::new_doc();
    {
        let f = device.get_or_insert_xml_fragment("default");
        let mut txn = device.transact_mut();
        let p = f.push_back(&mut txn, yrs::XmlElementPrelim::empty("paragraph"));
        let t = p.push_back(&mut txn, yrs::XmlTextPrelim::new(""));
        t.insert(&mut txn, 0, "Escrito en el tren");
    }
    let state = device.transact().encode_state_as_update_v1(&yrs::StateVector::default());
    let b64 = base64::engine::general_purpose::STANDARD.encode(&state);
    let r = c.post("/api/v1/docs", json!({ "space_id": 1, "title": "Notas", "ystate": b64 })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let id = r.json["id"].as_i64().unwrap();
    let doc = c.get(&format!("/api/v1/docs/{id}")).await.json;
    assert_eq!(doc["markdown"], "Escrito en el tren");
    let epoch = doc["yepoch"].as_str().unwrap().to_string();
    assert!(!epoch.is_empty());
    // El estado del servidor es la misma historia: lo que el dispositivo ya tiene no se duplica
    let server_state = base64::engine::general_purpose::STANDARD.decode(doc["ystate"].as_str().unwrap()).unwrap();
    device.transact_mut().apply_update(yrs::Update::decode_v1(&server_state).unwrap()).unwrap();
    let f = device.get_or_insert_xml_fragment("default");
    let txn = device.transact();
    assert_eq!(f.len(&txn), 1, "sin duplicar");
    assert_eq!(f.get_string(&txn), "<paragraph>Escrito en el tren</paragraph>");
    drop(txn);
    // La época se mantiene entre lecturas
    assert_eq!(c.get(&format!("/api/v1/docs/{id}")).await.json["yepoch"], json!(epoch));
}

#[tokio::test]
async fn equipo_invitaciones_por_enlace() {
    let (app, _, mut ana) = logged_in().await;
    // Invitación de editor
    let inv = ana.post("/api/v1/spaces/1/invites", json!({ "role": "editor", "days": 3 })).await;
    assert_eq!(inv.status, StatusCode::OK, "{}", inv.text);
    let token = inv.json["token"].as_str().unwrap().to_string();
    // Cualquiera con el enlace ve de qué es (sin entrar)
    let mut anon = Client::new(&app);
    let info = anon.get(&format!("/api/v1/invites/{token}")).await;
    assert_eq!((info.status, info.json["role"].clone()), (StatusCode::OK, json!("member")));
    // Acepta creando su cuenta: queda con sesión y ve el espacio
    let r = anon.post(&format!("/api/v1/invites/{token}/accept"), json!({ "username": "luis", "name": "Luis", "password": PASSWORD })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["space_id"], 1);
    assert!(r.headers.get("set-cookie").is_some());
    anon.cookie = r.headers.get("set-cookie").and_then(|v| v.to_str().ok()).and_then(|c| c.split(';').next()).and_then(|c| c.split('=').nth(1)).map(str::to_string);
    let tree = anon.get("/api/v1/tree").await.json;
    assert!(tree.as_array().unwrap().iter().any(|s| s["id"] == 1), "{tree}");
    // Un solo uso
    assert_eq!(anon.get(&format!("/api/v1/invites/{token}")).await.status, StatusCode::BAD_REQUEST);
    // Miembros: el propietario cambia el rol; el editor no gestiona el equipo
    let members = ana.get("/api/v1/spaces/1/members").await.json;
    let luis = members.as_array().unwrap().iter().find(|m| m["username"] == "luis").unwrap()["id"].as_i64().unwrap();
    assert_eq!(anon.post("/api/v1/spaces/1/invites", json!({})).await.status, StatusCode::FORBIDDEN);
    assert_eq!(ana.send("PATCH", &format!("/api/v1/spaces/1/members/{luis}"), Some(json!({ "role": "owner" }))).await.status, StatusCode::NO_CONTENT);
    assert_eq!(ana.send("DELETE", &format!("/api/v1/spaces/1/members/{luis}"), None).await.status, StatusCode::NO_CONTENT);
    assert!(!anon.get("/api/v1/tree").await.json.as_array().unwrap().iter().any(|s| s["id"] == 1));
    // Invitar a alguien que ya tiene cuenta: acepta con su sesión
    let inv2 = ana.post("/api/v1/spaces/1/invites", json!({})).await.json["token"].as_str().unwrap().to_string();
    assert_eq!(anon.post(&format!("/api/v1/invites/{inv2}/accept"), json!({})).await.json["space_id"], 1);
    // Un token con límites no gestiona el equipo
    let limited = ana.post("/api/v1/tokens", json!({ "name": "lector", "read_only": true })).await.json["secret"].as_str().unwrap().to_string();
    let mut bot = Client::new(&app);
    bot.bearer = Some(limited);
    assert_eq!(bot.get("/api/v1/spaces/1/invites").await.status, StatusCode::FORBIDDEN);
}

/// Una interfaz de cuando el proyecto se llamaba «Orbita» (aún en caché) sigue pudiendo vaciar su
/// cola sin conexión: cookie, cabecera anti-CSRF y cabeceras propias con el nombre anterior.
#[tokio::test]
async fn acepta_los_nombres_de_orbita() {
    let (app, _, c) = logged_in().await;
    let mut old = Client::new(&app);
    old.csrf = false;
    let session = c.cookie.clone().unwrap();
    let send = |key: &str| {
        Request::builder()
            .method("POST")
            .uri("/api/v1/tasks")
            .header(header::COOKIE, format!("orbita_session={session}"))
            .header("X-Requested-With", "orbita")
            .header("X-Orbita-Idempotency-Key", key)
            .header(header::CONTENT_TYPE, "application/json")
            .body(Body::from(json!({ "list_id": 1, "title": "De la cola antigua" }).to_string()))
            .unwrap()
    };
    for _ in 0..2 {
        let r = app.clone().oneshot(send("antigua-1")).await.unwrap();
        assert_eq!(r.status(), StatusCode::OK);
    }
    old.extra.push((header::COOKIE.to_string(), format!("orbita_session={session}")));
    let tasks = old.get("/api/v1/tasks?list_id=1&q=cola%20antigua").await;
    assert_eq!(tasks.json.as_array().unwrap().len(), 1, "sin duplicar: {}", tasks.text);
    // Sin la cabecera anti-CSRF, ni la nueva ni la antigua, se rechaza.
    let r = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/v1/tasks")
                .header(header::COOKIE, format!("orbita_session={session}"))
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(json!({ "list_id": 1, "title": "x" }).to_string()))
                .unwrap(),
        )
        .await
        .unwrap();
    assert_eq!(r.status(), StatusCode::FORBIDDEN);
}

#[tokio::test]
async fn workspaces_y_aislamiento() {
    let (app, _, mut c) = logged_in().await;
    let list = c.get("/api/v1/workspaces").await;
    assert_eq!(list.status, StatusCode::OK, "{}", list.text);
    assert_eq!(list.json.as_array().unwrap().len(), 1);
    assert_eq!((list.json[0]["name"].clone(), list.json[0]["role"].clone()), (json!("Mi espacio de trabajo"), json!("owner")));

    // Crear un segundo workspace con su espacio inicial
    let creado = c.post("/api/v1/workspaces", json!({ "name": "Segundo" })).await;
    assert_eq!(creado.status, StatusCode::OK, "{}", creado.text);
    let ws2 = creado.json["id"].as_i64().unwrap();
    assert_eq!(creado.json["role"], "owner");
    assert_eq!(c.get("/api/v1/workspaces").await.json.as_array().unwrap().len(), 2);

    // Sin cabecera usa el primero: solo ve su espacio
    let tree1 = c.get("/api/v1/tree").await.json;
    assert_eq!(tree1.as_array().unwrap().len(), 1);
    assert_eq!(tree1[0]["workspace_id"], 1);

    // Con cabecera del segundo ve su espacio inicial y crea una tarea allí
    c.extra.push(("X-Elyptia-Workspace".to_string(), ws2.to_string()));
    let tree2 = c.get("/api/v1/tree").await.json;
    assert_eq!(tree2.as_array().unwrap().len(), 1);
    assert_eq!(tree2[0]["workspace_id"], ws2);
    let space2 = tree2[0]["id"].as_i64().unwrap();
    let list2 = tree2[0]["lists"][0]["id"].as_i64().unwrap();
    c.extra.push(("X-Elyptia-Workspace".to_string(), ws2.to_string()));
    let task = c.post("/api/v1/tasks", json!({ "list_id": list2, "title": "Solo del segundo" })).await;
    assert_eq!(task.status, StatusCode::OK, "{}", task.text);
    let task_id = task.json["id"].as_i64().unwrap();
    c.extra.push(("X-Elyptia-Workspace".to_string(), ws2.to_string()));
    let doc = c.post("/api/v1/docs", json!({ "space_id": space2, "title": "Doc del segundo" })).await;
    assert_eq!(doc.status, StatusCode::OK, "{}", doc.text);

    // Desde el primero no se ven ni la tarea, ni el espacio, ni el doc
    c.extra.push(("X-Elyptia-Workspace".to_string(), "1".to_string()));
    let tree1 = c.get("/api/v1/tree").await.json;
    assert!(tree1.as_array().unwrap().iter().all(|s| s["workspace_id"] == 1));
    c.extra.push(("X-Elyptia-Workspace".to_string(), "1".to_string()));
    let tasks1 = c.get("/api/v1/tasks").await.json;
    assert!(tasks1.as_array().unwrap().is_empty(), "{tasks1}");
    c.extra.push(("X-Elyptia-Workspace".to_string(), "1".to_string()));
    assert_eq!(c.get(&format!("/api/v1/tasks/{task_id}")).await.status, StatusCode::NOT_FOUND);
    c.extra.push(("X-Elyptia-Workspace".to_string(), "1".to_string()));
    assert_eq!(c.get(&format!("/api/v1/spaces/{space2}")).await.status, StatusCode::NOT_FOUND);
    c.extra.push(("X-Elyptia-Workspace".to_string(), "1".to_string()));
    let docs1 = c.get("/api/v1/docs").await.json;
    assert!(docs1.as_array().unwrap().is_empty(), "{docs1}");
    // Un workspace ajeno o inexistente es 404
    c.extra.push(("X-Elyptia-Workspace".to_string(), "999".to_string()));
    assert_eq!(c.get("/api/v1/tree").await.status, StatusCode::NOT_FOUND);

    // Renombrar el segundo desde su contexto
    c.extra.push(("X-Elyptia-Workspace".to_string(), ws2.to_string()));
    let r = c.send("PATCH", &format!("/api/v1/workspaces/{ws2}"), Some(json!({ "name": "Renombrado" }))).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["name"], "Renombrado");

    // La exportación directa con workspace_id también respeta el aislamiento
    let mut sin_ws = Client::new(&app);
    sin_ws.cookie = c.cookie.clone();
    let exp = sin_ws.get(&format!("/api/v1/export?format=json&workspace_id={ws2}")).await;
    assert_eq!(exp.status, StatusCode::OK, "{}", exp.text);
    assert!(exp.text.contains("Solo del segundo"), "{}", exp.text);
    let exp1 = sin_ws.get("/api/v1/export?format=json&workspace_id=1").await;
    assert!(!exp1.text.contains("Solo del segundo"), "{}", exp1.text);

    // El MCP por HTTP también respeta el workspace elegido
    let secret = c.post("/api/v1/tokens", json!({ "name": "Bot" })).await.json["secret"].as_str().unwrap().to_string();
    let mut bot = Client { csrf: false, ..Client::with_token(&app, &secret) };
    let call = |name: &str, args: Value| json!({ "jsonrpc": "2.0", "id": 1, "method": "tools/call", "params": { "name": name, "arguments": args } });
    let parse = |r: &Res| -> Value {
        assert_eq!(r.json["result"]["isError"], false, "{}", r.text);
        serde_json::from_str(r.json["result"]["content"][0]["text"].as_str().unwrap()).unwrap()
    };
    let spaces = parse(&bot.post("/mcp", call("list_spaces", json!({}))).await);
    assert_eq!(spaces["spaces"][0]["workspace_id"], 1);
    bot.extra.push(("X-Elyptia-Workspace".to_string(), ws2.to_string()));
    let spaces2 = parse(&bot.post("/mcp", call("list_spaces", json!({}))).await);
    assert_eq!(spaces2["spaces"][0]["workspace_id"], ws2);
    let workspaces = parse(&bot.post("/mcp", call("list_workspaces", json!({}))).await);
    assert_eq!(workspaces["workspaces"].as_array().unwrap().len(), 2);
}

#[tokio::test]
async fn equipo_del_workspace_y_acceso_por_espacio() {
    let (app, state, mut ana) = logged_in().await;
    let luis = state
        .db
        .create_user(NewUser { username: "luis".into(), name: "Luis".into(), password: PASSWORD.into() })
        .await
        .unwrap();
    let r = ana.post("/api/v1/spaces", json!({ "name": "Secreto" })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let space2 = r.json["id"].as_i64().unwrap();

    // Añadir a Luis al workspace con acceso solo al espacio inicial
    let r = ana
        .post(
            "/api/v1/workspaces/1/members",
            json!({ "username": "luis", "role": "member", "all_spaces": false, "space_ids": [1] }),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!((r.json["role"].clone(), r.json["all_spaces"].clone()), (json!("member"), json!(false)));
    assert_eq!(r.json["space_ids"], json!([1]));

    let mut c_luis = Client::new(&app);
    let r = c_luis
        .post("/api/v1/auth/login", json!({ "username": "luis", "password": PASSWORD }))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let tree = c_luis.get("/api/v1/tree").await.json;
    assert_eq!(tree.as_array().unwrap().iter().map(|s| s["id"].as_i64().unwrap()).collect::<Vec<_>>(), vec![1]);
    assert_eq!(c_luis.get(&format!("/api/v1/spaces/{space2}")).await.status, StatusCode::NOT_FOUND);

    // Todos los espacios → aparece el nuevo; luego solo el nuevo
    let r = ana
        .send("PATCH", &format!("/api/v1/workspaces/1/members/{}", luis.id), Some(json!({ "all_spaces": true })))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["all_spaces"], true);
    let tree = c_luis.get("/api/v1/tree").await.json;
    assert_eq!(tree.as_array().unwrap().len(), 2);
    let r = ana
        .send(
            "PATCH",
            &format!("/api/v1/workspaces/1/members/{}", luis.id),
            Some(json!({ "all_spaces": false, "space_ids": [space2] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["space_ids"], json!([space2]));
    let tree = c_luis.get("/api/v1/tree").await.json;
    assert_eq!(tree.as_array().unwrap().iter().map(|s| s["id"].as_i64().unwrap()).collect::<Vec<_>>(), vec![space2]);
    // Un miembro no administra el equipo
    assert_eq!(
        c_luis
            .post(
                "/api/v1/workspaces/1/members",
                json!({ "username": "nadie", "role": "member" })
            )
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let members = ana.get("/api/v1/workspaces/1/members").await.json;
    assert_eq!(members.as_array().unwrap().len(), 2);

    // Invitación a un espacio concreto
    let inv = ana
        .post(
            "/api/v1/workspaces/1/invites",
            json!({ "role": "member", "all_spaces": false, "space_ids": [space2] }),
        )
        .await;
    assert_eq!(inv.status, StatusCode::OK, "{}", inv.text);
    let token = inv.json["token"].as_str().unwrap().to_string();
    assert_eq!(inv.json["space_ids"], json!([space2]));
    let mut anon = Client::new(&app);
    let info = anon.get(&format!("/api/v1/invites/{token}")).await;
    assert_eq!(info.status, StatusCode::OK, "{}", info.text);
    assert_eq!(info.json["workspace_name"], "Mi espacio de trabajo");
    assert_eq!(info.json["role"], "member");
    assert_eq!(info.json["space_names"], json!(["Secreto"]));
    let r = anon
        .post(
            &format!("/api/v1/invites/{token}/accept"),
            json!({ "username": "marta", "name": "Marta", "password": PASSWORD }),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!((r.json["workspace_id"].clone(), r.json["space_id"].clone()), (json!(1), json!(space2)));
    let cookie = r
        .headers
        .get("set-cookie")
        .and_then(|v| v.to_str().ok())
        .and_then(|c| c.split(';').next())
        .and_then(|c| c.split('=').nth(1))
        .map(str::to_string);
    anon.cookie = cookie;
    let tree = anon.get("/api/v1/tree").await.json;
    assert_eq!(tree.as_array().unwrap().iter().map(|s| s["id"].as_i64().unwrap()).collect::<Vec<_>>(), vec![space2]);

    // Invitación como administrador: todos los espacios
    let inv2 = ana
        .post("/api/v1/workspaces/1/invites", json!({ "role": "admin" }))
        .await
        .json["token"]
        .as_str()
        .unwrap()
        .to_string();
    let info2 = anon.get(&format!("/api/v1/invites/{inv2}")).await;
    assert_eq!((info2.json["role"].clone(), info2.json["all_spaces"].clone()), (json!("admin"), json!(true)));
    // Revocar una invitación pendiente
    let pending = ana.get("/api/v1/workspaces/1/invites").await.json;
    let id = pending[0]["id"].as_i64().unwrap();
    assert_eq!(ana.send("DELETE", &format!("/api/v1/invites/{id}"), None).await.status, StatusCode::NO_CONTENT);
    assert!(ana.get("/api/v1/workspaces/1/invites").await.json.as_array().unwrap().is_empty());
}

#[tokio::test]
async fn permisos_centralizados_y_concedibles() {
    let (app, state, mut ana) = logged_in().await;
    let luis = state
        .db
        .create_user(NewUser { username: "luis".into(), name: "Luis".into(), password: PASSWORD.into() })
        .await
        .unwrap();
    ana.post(
        "/api/v1/workspaces/1/members",
        json!({ "username": "luis", "role": "member", "all_spaces": false, "space_ids": [1] }),
    )
    .await;
    let mut c_luis = Client::new(&app);
    assert_eq!(
        c_luis.post("/api/v1/auth/login", json!({ "username": "luis", "password": PASSWORD })).await.status,
        StatusCode::OK
    );

    // Un editor no puede renombrar/editar el espacio (corrección de update_space)
    assert_eq!(
        c_luis.send("PATCH", "/api/v1/spaces/1", Some(json!({ "name": "Otro" }))).await.status,
        StatusCode::FORBIDDEN
    );
    // Un miembro no crea espacios sin permiso
    assert_eq!(c_luis.post("/api/v1/spaces", json!({ "name": "X" })).await.status, StatusCode::FORBIDDEN);
    // Un miembro no gestiona permisos
    assert_eq!(
        c_luis
            .send("PUT", "/api/v1/workspaces/1/permissions/spaces.create", Some(json!({ "all_members": true })))
            .await
            .status,
        StatusCode::FORBIDDEN
    );
    let states = ana.get("/api/v1/workspaces/1/permissions").await;
    assert_eq!(states.status, StatusCode::OK, "{}", states.text);
    let create_state = states.json.as_array().unwrap().iter().find(|p| p["permission"] == "spaces.create").unwrap();
    assert_eq!((create_state["grantable"].clone(), create_state["all_members"].clone()), (json!(true), json!(false)));
    // El propietario concede crear espacios a todo el equipo
    let r = ana
        .send("PUT", "/api/v1/workspaces/1/permissions/spaces.create", Some(json!({ "all_members": true })))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["all_members"], true);
    let r = c_luis.post("/api/v1/spaces", json!({ "name": "De Luis" })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let ws = c_luis.get("/api/v1/workspaces").await.json;
    let w1 = ws.as_array().unwrap().iter().find(|w| w["id"] == 1).unwrap();
    assert!(w1["permissions"].as_array().unwrap().contains(&json!("spaces.create")));
    // Solo a un miembro concreto, y luego a ninguno
    let r = ana
        .send(
            "PUT",
            "/api/v1/workspaces/1/permissions/spaces.create",
            Some(json!({ "all_members": false, "member_ids": [luis.id] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["member_ids"], json!([luis.id]));
    assert_eq!(c_luis.post("/api/v1/spaces", json!({ "name": "Otro de Luis" })).await.status, StatusCode::OK);
    ana.send(
        "PUT",
        "/api/v1/workspaces/1/permissions/spaces.create",
        Some(json!({ "all_members": false, "member_ids": [] })),
    )
    .await;
    assert_eq!(c_luis.post("/api/v1/spaces", json!({ "name": "Ya no" })).await.status, StatusCode::FORBIDDEN);
    // Un permiso no concedible no se puede asignar aparte
    assert_eq!(
        ana.send("PUT", "/api/v1/workspaces/1/permissions/workspace.manage", Some(json!({ "all_members": true })))
            .await
            .status,
        StatusCode::BAD_REQUEST
    );
}

#[tokio::test]
async fn grupos_y_permisos_concedidos_a_grupos() {
    let (app, state, mut ana) = logged_in().await;
    let luis = state
        .db
        .create_user(NewUser { username: "luis".into(), name: "Luis".into(), password: PASSWORD.into() })
        .await
        .unwrap();
    let maria = state
        .db
        .create_user(NewUser { username: "maria".into(), name: "María".into(), password: PASSWORD.into() })
        .await
        .unwrap();
    for u in ["luis", "maria"] {
        ana.post(
            "/api/v1/workspaces/1/members",
            json!({ "username": u, "role": "member", "all_spaces": false, "space_ids": [1] }),
        )
        .await;
    }
    let mut c_luis = Client::new(&app);
    c_luis.post("/api/v1/auth/login", json!({ "username": "luis", "password": PASSWORD })).await;
    let mut c_maria = Client::new(&app);
    c_maria.post("/api/v1/auth/login", json!({ "username": "maria", "password": PASSWORD })).await;

    // Crear grupo solo como administrador
    assert_eq!(
        c_luis.post("/api/v1/workspaces/1/groups", json!({ "name": "X", "member_ids": [] })).await.status,
        StatusCode::FORBIDDEN
    );
    let r = ana.post("/api/v1/workspaces/1/groups", json!({ "name": "Desarrollo", "member_ids": [luis.id] })).await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    let gid = r.json["id"].as_i64().unwrap();
    assert_eq!(r.json["members"][0]["username"], "luis");
    assert_eq!(ana.get("/api/v1/workspaces/1/groups").await.json.as_array().unwrap().len(), 1);
    // Conceder crear espacios al grupo
    let r = ana
        .send(
            "PUT",
            "/api/v1/workspaces/1/permissions/spaces.create",
            Some(json!({ "all_members": false, "member_ids": [], "group_ids": [gid] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(r.json["group_ids"], json!([gid]));
    assert_eq!(c_luis.post("/api/v1/spaces", json!({ "name": "De Luis" })).await.status, StatusCode::OK);
    assert_eq!(c_maria.post("/api/v1/spaces", json!({ "name": "No" })).await.status, StatusCode::FORBIDDEN);
    // Cambiar miembros del grupo
    let r = ana
        .send("PATCH", &format!("/api/v1/workspaces/1/groups/{gid}"), Some(json!({ "member_ids": [maria.id] })))
        .await;
    assert_eq!(r.status, StatusCode::OK, "{}", r.text);
    assert_eq!(c_luis.post("/api/v1/spaces", json!({ "name": "Ya no" })).await.status, StatusCode::FORBIDDEN);
    assert_eq!(c_maria.post("/api/v1/spaces", json!({ "name": "De María" })).await.status, StatusCode::OK);
    // Borrar grupo quita la concesión
    assert_eq!(
        ana.send("DELETE", &format!("/api/v1/workspaces/1/groups/{gid}"), None).await.status,
        StatusCode::NO_CONTENT
    );
    assert_eq!(c_maria.post("/api/v1/spaces", json!({ "name": "Ya no" })).await.status, StatusCode::FORBIDDEN);
    assert!(ana.get("/api/v1/workspaces/1/groups").await.json.as_array().unwrap().is_empty());
    // Grupo de otro workspace en una concesión: error
    let r = ana
        .send(
            "PUT",
            "/api/v1/workspaces/1/permissions/spaces.create",
            Some(json!({ "all_members": false, "member_ids": [], "group_ids": [9999] })),
        )
        .await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST);
}

#[tokio::test]
async fn eliminar_workspace() {
    let (_, _, mut c) = logged_in().await;
    let creado = c.post("/api/v1/workspaces", json!({ "name": "Temporal" })).await;
    assert_eq!(creado.status, StatusCode::OK, "{}", creado.text);
    let id = creado.json["id"].as_i64().unwrap();
    assert_eq!(c.send("DELETE", &format!("/api/v1/workspaces/{id}"), None).await.status, StatusCode::NO_CONTENT);
    assert_eq!(c.get("/api/v1/workspaces").await.json.as_array().unwrap().len(), 1);
    // El último workspace no se puede borrar
    let r = c.send("DELETE", "/api/v1/workspaces/1", None).await;
    assert_eq!(r.status, StatusCode::BAD_REQUEST, "{}", r.text);
}
