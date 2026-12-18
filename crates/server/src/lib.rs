//! Servidor de Elyptia: API HTTP (`/api/v1`), endpoint MCP (`/mcp`) e interfaz web incrustada.
//!
//! Autenticación:
//! - **Cookie de sesión** (`elyptia_session`, HttpOnly, SameSite=Lax) para la interfaz. Los cambios
//!   hechos con cookie deben llevar `X-Requested-With: elyptia` (protección CSRF: otro sitio no
//!   puede añadir esa cabecera sin una petición CORS previa, que el servidor nunca concede).
//! - **Token Bearer** (`Authorization: Bearer ely_…`) para agentes y scripts. Lo que se hace con un
//!   token queda firmado con su nombre ("vía mi agente").

use elyptia_clickup as clickup;
mod collab_ws;
mod notify;
pub mod push;

use std::collections::HashMap;
use std::net::{IpAddr, SocketAddr};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use axum::extract::{ConnectInfo, DefaultBodyLimit, FromRequestParts, Path, Query, State, WebSocketUpgrade};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, HeaderValue, Method, StatusCode, Uri};
use axum::response::{IntoResponse, Redirect, Response};
use axum::routing::{delete, get, patch, post, put};
use axum::{Json, Router};
use elyptia_core::*;
use rust_embed::RustEmbed;
use serde::Deserialize;
use serde_json::{json, Value};

/// Prefijo de la API. Los cambios incompatibles irán a `/api/v2`.
pub const API_PREFIX: &str = "/api/v1";
pub const SESSION_COOKIE: &str = "elyptia_session";
pub const CSRF_HEADER: &str = "x-requested-with";
pub const CSRF_VALUE: &str = "elyptia";
/// Nombres de cuando el proyecto se llamaba «Orbita»: los acepta una interfaz antigua aún en caché
/// (p. ej. al vaciar la cola sin conexión justo después de actualizar).
const LEGACY_SESSION_COOKIE: &str = "orbita_session";
const LEGACY_CSRF_VALUE: &str = "orbita";
const SESSION_MAX_AGE: i64 = 30 * 24 * 3600;

/// Interfaz compilada (`web/dist`), copiada a OUT_DIR por `build.rs`.
#[derive(RustEmbed)]
#[folder = "$OUT_DIR/web"]
struct Web;

// ---------- Estado ----------

/// Se llama con cada recordatorio que vence (la app de escritorio muestra una notificación).
pub type ReminderHook = Arc<dyn Fn(&Reminder) + Send + Sync>;

#[derive(Default)]
pub struct Options {
    /// Modo "en este equipo" (app de escritorio): una clave aleatoria permite entrar sin contraseña
    /// mediante `/api/v1/auth/local?key=…`.
    pub local_key: Option<String>,
    pub on_reminder: Option<ReminderHook>,
    /// Dirección pública (p. ej. `https://elyptia.example.org`) para los enlaces de las notificaciones.
    pub public_url: Option<String>,
    /// API de ClickUp (por defecto la real; las pruebas usan una falsa).
    pub clickup_base: Option<String>,
    /// Admitir suscripciones push a direcciones locales o sin HTTPS (solo pruebas).
    pub push_allow_local: bool,
}

#[derive(Clone)]
pub struct AppState {
    pub db: Db,
    inner: Arc<Inner>,
}

struct Inner {
    setup_code: Mutex<Option<String>>,
    local_key: Option<String>,
    on_reminder: Option<ReminderHook>,
    public_url: Option<String>,
    clickup_base: String,
    /// Importaciones en curso o terminadas (desde ClickUp), por id.
    jobs: Mutex<HashMap<String, ImportJob>>,
    /// Clave para firmar los avisos push (VAPID).
    vapid: push::Vapid,
    push_allow_local: bool,
}

/// Una importación larga que corre en segundo plano.
#[derive(Clone)]
struct ImportJob {
    user_id: i64,
    status: &'static str,
    progress: Arc<Mutex<clickup::Progress>>,
    report: Option<Value>,
    error: Option<String>,
    started: std::time::Instant,
}

impl AppState {
    pub async fn new(db: Db, opts: Options) -> Result<Self> {
        let setup_code = (db.user_count().await? == 0).then(auth::setup_code);
        // Clave VAPID: se crea la primera vez y se conserva (las suscripciones dependen de ella).
        let vapid = match db.server_setting("vapid_private").await?.and_then(|k| push::Vapid::from_private(&k)) {
            Some(v) => v,
            None => {
                let v = push::Vapid::generate();
                db.set_server_setting("vapid_private", &v.private_b64()).await?;
                v
            }
        };
        Ok(AppState {
            db,
            inner: Arc::new(Inner {
                setup_code: Mutex::new(setup_code),
                local_key: opts.local_key,
                on_reminder: opts.on_reminder,
                public_url: opts.public_url.map(|u| u.trim_end_matches('/').to_string()),
                clickup_base: opts.clickup_base.unwrap_or_else(|| clickup::DEFAULT_BASE.into()),
                jobs: Mutex::new(HashMap::new()),
                vapid,
                push_allow_local: opts.push_allow_local,
            }),
        })
    }

    /// Código para crear la primera cuenta (solo mientras no hay usuarios).
    pub fn setup_code(&self) -> Option<String> {
        self.inner.setup_code.lock().unwrap().clone()
    }

    fn is_local(&self) -> bool {
        self.inner.local_key.is_some()
    }
}

pub fn router(state: AppState) -> Router {
    Router::new()
        .nest(API_PREFIX, api_v1().layer(axum::middleware::from_fn_with_state(state.clone(), idempotency)))
        .route("/mcp", post(mcp).get(mcp_get).delete(mcp_get))
        .fallback(web)
        .with_state(state)
}

/// Sirve la API y la interfaz en el listener dado (y arranca el planificador de recordatorios).
pub async fn serve(state: AppState, listener: tokio::net::TcpListener) -> std::io::Result<()> {
    spawn_scheduler(state.clone());
    // La dirección del cliente se anota en el último uso de cada token.
    axum::serve(listener, router(state).into_make_service_with_connect_info::<SocketAddr>()).await
}

/// Cada 20 s dispara los recordatorios vencidos: bandeja, ntfy/Telegram y escritorio.
/// Y cada segundo guarda los docs editados en colaboración.
pub fn spawn_scheduler(state: AppState) {
    let docs = state.db.clone();
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(1));
        loop {
            tick.tick().await;
            if let Err(e) = docs.persist_dirty_docs().await {
                tracing::warn!("docs: {e}");
            }
        }
    });
    tokio::spawn(async move {
        let mut tick = tokio::time::interval(Duration::from_secs(20));
        loop {
            tick.tick().await;
            if let Err(e) = deliver_reminders(&state).await {
                tracing::warn!("recordatorios: {e}");
            }
            // Automatizaciones por fecha y hora («cuando llega la fecha límite», «cada lunes»).
            if let Err(e) = state.db.run_time_automations().await {
                tracing::warn!("automatizaciones: {e}");
            }
        }
    });
}

/// Envía los recordatorios vencidos. Público para poder probarlo.
pub async fn deliver_reminders(state: &AppState) -> Result<usize> {
    let due = state.db.fire_due_reminders().await?;
    for r in &due {
        if let Some(hook) = &state.inner.on_reminder {
            hook(r);
        }
        let settings = state.db.user_settings(r.user_id).await?;
        let link = state.inner.public_url.as_ref().map(|u| format!("{u}/?task={}", r.task_id));
        let body = if r.note.is_empty() { "Recordatorio de Elyptia".to_string() } else { r.note.clone() };
        let payload = json!({ "title": r.task_title, "body": body, "url": format!("/?task={}", r.task_id), "tag": format!("reminder-{}", r.id) });
        push_to_user(state, r.user_id, payload).await;
        for e in notify::send(settings, r.task_title.clone(), body, link).await {
            tracing::warn!("recordatorio {}: {e}", r.id);
        }
    }
    Ok(due.len())
}

/// Creaciones hechas sin conexión: un POST con `X-Elyptia-Idempotency-Key` guarda su respuesta y
/// un reintento con la misma clave (p. ej. si se cortó la conexión antes de recibirla) la recibe
/// tal cual, sin repetir la operación.
async fn idempotency(State(st): State<AppState>, req: axum::extract::Request, next: axum::middleware::Next) -> Response {
    const MAX_BODY: usize = 4 * 1024 * 1024;
    if req.method() != Method::POST {
        return next.run(req).await;
    }
    let Some(key) = idempotency_key(req.headers()) else { return next.run(req).await };
    let (mut parts, body) = req.into_parts();
    let user = match Auth::from_request_parts(&mut parts, &st).await {
        Ok(a) => a.user.id,
        // Sin sesión: que responda el handler (401).
        Err(_) => return next.run(axum::extract::Request::from_parts(parts, body)).await,
    };
    match st.db.idempotent_response(user, &key).await {
        Ok(Some((status, bytes))) => {
            let status = StatusCode::from_u16(status).unwrap_or(StatusCode::OK);
            return (status, [(header::CONTENT_TYPE, "application/json")], bytes).into_response();
        }
        Ok(None) => {}
        Err(e) => return ApiError::from(e).into_response(),
    }
    let res = next.run(axum::extract::Request::from_parts(parts, body)).await;
    if !res.status().is_success() {
        return res;
    }
    let (parts, body) = res.into_parts();
    let bytes = match axum::body::to_bytes(body, MAX_BODY).await {
        Ok(b) => b,
        Err(_) => return (StatusCode::INTERNAL_SERVER_ERROR, "respuesta demasiado grande").into_response(),
    };
    if let Err(e) = st.db.remember_response(user, &key, parts.status.as_u16(), &bytes).await {
        tracing::warn!("idempotencia: {e}");
    }
    Response::from_parts(parts, axum::body::Body::from(bytes))
}

fn api_v1() -> Router<AppState> {
    Router::new()
        // Públicas
        .route("/health", get(health))
        .route("/auth/status", get(auth_status))
        .route("/auth/setup", post(auth_setup))
        .route("/auth/login", post(auth_login))
        .route("/auth/logout", post(auth_logout))
        .route("/auth/local", get(auth_local))
        // Cuenta
        .route("/auth/me", get(me).patch(update_me))
        .route("/auth/password", post(change_password))
        .route("/auth/sessions", get(list_sessions))
        .route("/auth/sessions/others", delete(logout_others))
        .route("/auth/sessions/{id}", delete(delete_session))
        .route("/tokens", get(list_tokens).post(create_token))
        .route("/tokens/{id}", delete(revoke_token))
        .route("/backup", get(backup))
        // Datos
        .route("/workspaces", get(list_workspaces).post(create_workspace))
        .route("/workspaces/{id}", patch(update_workspace).delete(delete_workspace))
        .route("/workspaces/{id}/members", get(list_workspace_members).post(add_workspace_member))
        .route(
            "/workspaces/{id}/members/{user_id}",
            patch(update_workspace_member).delete(remove_workspace_member),
        )
        .route("/workspaces/{id}/invites", get(list_workspace_invites).post(create_workspace_invite))
        .route("/workspaces/{id}/groups", get(list_groups).post(create_group))
        .route("/workspaces/{id}/groups/{group_id}", patch(update_group).delete(delete_group))
        .route("/workspaces/{id}/permissions", get(list_workspace_permissions))
        .route("/workspaces/{id}/permissions/{permission}", put(set_workspace_permission))
        .route("/rev", get(revision))
        .route("/tree", get(tree))
        .route("/spaces", post(create_space))
        .route("/spaces/{id}", get(get_space).patch(update_space).delete(delete_space))
        .route("/lists", post(create_list))
        .route("/lists/{id}", get(get_list).patch(update_list).delete(delete_list))
        .route("/lists/{id}/statuses", get(list_statuses).post(create_status))
        .route("/statuses/{id}", patch(update_status).delete(delete_status))
        .route("/tasks", get(list_tasks).post(create_task))
        .route("/tasks/{id}", get(task_detail).patch(update_task).delete(delete_task))
        .route("/tasks/{id}/complete", post(complete_task))
        .route("/tasks/{id}/comments", get(list_comments).post(add_comment))
        .route("/tasks/{id}/comments/{comment_id}", patch(edit_comment).delete(delete_comment))
        // Fase 2
        .route("/spaces/{id}/members", get(list_members).post(add_member))
        .route("/spaces/{id}/members/{user_id}", patch(set_member_role).delete(remove_member))
        .route("/spaces/{id}/invites", get(list_invites).post(create_invite))
        // Públicas: ver y aceptar una invitación (con sesión, o creando la cuenta).
        .route("/invites/{key}", get(invite_info).delete(revoke_invite))
        .route("/invites/{key}/accept", post(accept_invite))
        .route("/spaces/{id}/fields", get(list_fields).post(create_field))
        .route("/fields/{id}", patch(update_field).delete(delete_field))
        .route("/folders", post(create_folder))
        .route("/folders/{id}", patch(update_folder).delete(delete_folder))
        .route("/lists/{id}/views", get(list_views).post(create_view))
        .route("/views/{id}", patch(update_view).delete(delete_view))
        .route("/lists/{id}/dependencies", get(list_dependencies))
        .route("/tasks/{id}/dependencies", post(add_dependency))
        .route("/tasks/{id}/dependencies/{other}", delete(remove_dependency))
        .route("/tasks/{id}/activity", get(task_activity))
        .route("/tasks/{id}/time", post(add_time_entry))
        .route("/tasks/{id}/timer", post(start_timer))
        .route("/timer", get(running_timer))
        .route("/timer/stop", post(stop_timer))
        .route("/time/{id}", delete(delete_time_entry))
        .route("/inbox", get(inbox))
        .route("/inbox/count", get(inbox_count))
        .route("/inbox/read", post(inbox_read))
        // Fase 3
        .route("/docs", get(list_docs).post(create_doc))
        .route("/docs/{id}", get(get_doc).patch(update_doc).delete(delete_doc))
        .route("/docs/{id}/ws", get(doc_ws))
        .route("/spaces/{id}/sprints", get(list_sprints).post(create_sprint))
        .route("/sprints/{id}", patch(update_sprint).delete(delete_sprint))
        .route("/sprints/{id}/report", get(sprint_report))
        .route("/spaces/{id}/automations", get(list_automations).post(create_automation))
        .route("/automations/{id}", patch(update_automation).delete(delete_automation))
        .route("/tasks/{id}/reminders", post(add_reminder))
        .route("/reminders/{id}", delete(delete_reminder))
        .route("/settings", get(get_settings).patch(update_settings))
        .route("/settings/test-notification", post(test_notification))
        .route("/spaces/{id}/templates", get(list_templates))
        .route("/tasks/{id}/template", post(save_task_template))
        .route("/lists/{id}/template", post(save_list_template))
        .route("/templates/{id}", delete(delete_template))
        .route("/templates/{id}/apply", post(apply_template))
        .route("/spaces/{id}/dashboards", get(list_dashboards).post(create_dashboard))
        .route("/dashboards/{id}", patch(update_dashboard).delete(delete_dashboard))
        .route("/spaces/{id}/stats", get(space_stats))
        // Fase 4.2: exportar e importar
        .route("/export", get(export))
        .route("/import", post(import_json).layer(DefaultBodyLimit::max(IMPORT_LIMIT)))
        .route("/import/csv", post(import_csv).layer(DefaultBodyLimit::max(IMPORT_LIMIT)))
        .route("/import/clickup/preview", post(clickup_preview))
        .route("/import/clickup", post(clickup_import))
        .route("/import/jobs/{id}", get(import_job))
        .route("/push/key", get(push_key))
        .route("/push/subscriptions", get(list_push).post(add_push).delete(remove_push))
        .route("/push/subscriptions/{id}", delete(remove_push_by_id))
        .fallback(api_not_found)
}

// ---------- Errores ----------

pub struct ApiError(Error);

impl From<Error> for ApiError {
    fn from(e: Error) -> Self {
        ApiError(e)
    }
}

impl IntoResponse for ApiError {
    fn into_response(self) -> Response {
        let status = match &self.0 {
            Error::NotFound(_) => StatusCode::NOT_FOUND,
            Error::Invalid(_) => StatusCode::BAD_REQUEST,
            Error::Unauthorized(_) => StatusCode::UNAUTHORIZED,
            Error::Forbidden(_) => StatusCode::FORBIDDEN,
            Error::TooManyAttempts(_) => StatusCode::TOO_MANY_REQUESTS,
            _ => {
                tracing::error!("{}", self.0);
                StatusCode::INTERNAL_SERVER_ERROR
            }
        };
        (status, Json(json!({ "error": self.0.to_string() }))).into_response()
    }
}

type ApiResult<T> = Result<Json<T>, ApiError>;
type Empty = Result<StatusCode, ApiError>;

async fn api_not_found() -> Response {
    (StatusCode::NOT_FOUND, Json(json!({ "error": "ruta de la API no encontrada" }))).into_response()
}

// ---------- Autenticación ----------

/// Usuario autenticado de la petición.
pub struct Auth {
    pub user: User,
    pub actor: Actor,
    /// Id interno de la sesión, si entró con cookie.
    pub session_id: Option<String>,
}

fn cookie_value<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get_all(header::COOKIE)
        .iter()
        .filter_map(|v| v.to_str().ok())
        .flat_map(|v| v.split(';'))
        .filter_map(|kv| kv.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v)
}

/// Secreto de la sesión de la cookie (también la del nombre anterior).
fn session_secret(headers: &HeaderMap) -> Option<&str> {
    cookie_value(headers, SESSION_COOKIE).or_else(|| cookie_value(headers, LEGACY_SESSION_COOKIE))
}

/// Cabecera propia `x-elyptia-…`, o la `x-orbita-…` del nombre anterior.
fn own_header<'a>(headers: &'a HeaderMap, name: &str) -> Option<&'a str> {
    headers
        .get(format!("x-elyptia-{name}"))
        .or_else(|| headers.get(format!("x-orbita-{name}")))
        .and_then(|v| v.to_str().ok())
}

/// Workspace pedido en la cabecera `X-Elyptia-Workspace` (si la hay).
fn requested_workspace(headers: &HeaderMap) -> Result<Option<i64>> {
    match own_header(headers, "workspace").map(str::trim).filter(|s| !s.is_empty()) {
        None => Ok(None),
        Some(v) => v
            .parse::<i64>()
            .map(Some)
            .map_err(|_| Error::Invalid("cabecera X-Elyptia-Workspace no válida".into())),
    }
}

/// Fija el workspace del actor: el pedido (comprobando que es miembro) o el primero del usuario.
async fn with_workspace(db: &Db, actor: Actor, user_id: i64, headers: &HeaderMap) -> Result<Actor> {
    let requested = requested_workspace(headers)?;
    let ws = db.resolve_workspace(user_id, requested).await?;
    Ok(actor.in_workspace(Some(ws)))
}

fn bearer(headers: &HeaderMap) -> Option<&str> {
    headers
        .get(header::AUTHORIZATION)?
        .to_str()
        .ok()?
        .strip_prefix("Bearer ")
        .map(str::trim)
}

impl FromRequestParts<AppState> for Auth {
    type Rejection = ApiError;

    async fn from_request_parts(parts: &mut Parts, state: &AppState) -> Result<Self, Self::Rejection> {
        if let Some(token) = bearer(&parts.headers) {
            let ip = client_ip(parts);
            let TokenAuth { user, actor } = state
                .db
                .token_user(token, ip.as_deref(), &user_agent(&parts.headers))
                .await?
                .ok_or_else(|| Error::Unauthorized("token no válido o revocado".into()))?;
            token_policy(&actor.scope, &parts.method, parts.uri.path())?;
            let actor = with_workspace(&state.db, actor, user.id, &parts.headers).await?;
            return Ok(Auth { actor, user, session_id: None });
        }
        if let Some(secret) = session_secret(&parts.headers) {
            if let Some((user, session_id)) = state.db.session_user(secret).await? {
                let safe = matches!(parts.method, Method::GET | Method::HEAD | Method::OPTIONS);
                let csrf_ok = parts
                    .headers
                    .get(CSRF_HEADER)
                    .is_some_and(|v| {
                        [CSRF_VALUE, LEGACY_CSRF_VALUE].iter().any(|ok| v.as_bytes().eq_ignore_ascii_case(ok.as_bytes()))
                    });
                if !safe && !csrf_ok {
                    return Err(Error::Forbidden(format!(
                        "falta la cabecera {CSRF_HEADER}: {CSRF_VALUE}"
                    ))
                    .into());
                }
                let actor = with_workspace(&state.db, Actor::user(user.id), user.id, &parts.headers).await?;
                return Ok(Auth {
                    actor,
                    user,
                    session_id: Some(session_id),
                });
            }
        }
        Err(Error::Unauthorized("inicia sesión para continuar".into()).into())
    }
}

/// Qué no puede hacer un token con límites:
/// - de solo lectura: nada que no sea leer;
/// - cualquier token limitado: gestionar la cuenta (tokens, sesiones, contraseña, perfil, ajustes)
///   ni descargar la copia de seguridad (que contiene todos los espacios). Así no sirve para
///   conseguir más permisos.
fn token_policy(scope: &Scope, method: &Method, path: &str) -> Result<()> {
    if !scope.is_limited() {
        return Ok(());
    }
    let read = matches!(*method, Method::GET | Method::HEAD | Method::OPTIONS);
    if scope.read_only && !read {
        return Err(Error::Forbidden("este token es de solo lectura".into()));
    }
    let p = path.strip_prefix("/api/v1").unwrap_or(path);
    let account = p.starts_with("/tokens")
        || p.starts_with("/workspaces")
        || p.starts_with("/auth/sessions")
        || p.starts_with("/auth/password")
        || p.starts_with("/backup")
        || p.starts_with("/push")
        // El equipo: invitaciones y cambios de miembros.
        || p.contains("/invites")
        || (!read && p.contains("/members"))
        || (!read && (p.starts_with("/auth/me") || p.starts_with("/settings")));
    if account {
        return Err(Error::Forbidden("un token con límites no puede gestionar la cuenta".into()));
    }
    Ok(())
}

/// IP del cliente. Si la conexión llega de un proxy de la misma máquina o red (Caddy, Nginx…),
/// se usa la primera dirección de `X-Forwarded-For`.
fn client_ip(parts: &Parts) -> Option<String> {
    let peer = parts.extensions.get::<ConnectInfo<SocketAddr>>().map(|c| c.0.ip());
    let forwarded = parts
        .headers
        .get("x-forwarded-for")
        .and_then(|v| v.to_str().ok())
        .and_then(|v| v.split(',').next())
        .map(str::trim)
        .and_then(|v| v.parse::<IpAddr>().ok());
    let behind_proxy = |ip: IpAddr| match ip {
        IpAddr::V4(v4) => v4.is_loopback() || v4.is_private(),
        IpAddr::V6(v6) => v6.is_loopback() || (v6.segments()[0] & 0xfe00) == 0xfc00,
    };
    match (peer, forwarded) {
        (Some(p), Some(f)) if behind_proxy(p) => Some(f.to_string()),
        (Some(p), _) => Some(p.to_string()),
        // Sin dirección de la conexión (pruebas en memoria).
        (None, f) => f.map(|f| f.to_string()),
    }
}

/// HTTPS directo o detrás de un proxy que lo indica: la cookie se marca `Secure`.
fn is_https(headers: &HeaderMap) -> bool {
    headers
        .get("x-forwarded-proto")
        .and_then(|v| v.to_str().ok())
        .is_some_and(|v| v.eq_ignore_ascii_case("https"))
}

fn session_cookie(secret: &str, headers: &HeaderMap) -> HeaderValue {
    let secure = if is_https(headers) { "; Secure" } else { "" };
    HeaderValue::from_str(&format!(
        "{SESSION_COOKIE}={secret}; Path=/; HttpOnly; SameSite=Lax; Max-Age={SESSION_MAX_AGE}{secure}"
    ))
    .expect("cookie válida")
}

fn clear_cookie() -> HeaderValue {
    HeaderValue::from_static("elyptia_session=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0")
}

fn clear_legacy_cookie() -> HeaderValue {
    HeaderValue::from_static("orbita_session=; Path=/; HttpOnly; SameSite=Lax; Max-Age=0")
}

fn user_agent(headers: &HeaderMap) -> String {
    headers
        .get(header::USER_AGENT)
        .and_then(|v| v.to_str().ok())
        .unwrap_or("")
        .to_string()
}

async fn start_session(state: &AppState, user: &User, headers: &HeaderMap) -> Result<HeaderValue> {
    let secret = state.db.create_session(user.id, &user_agent(headers)).await?;
    Ok(session_cookie(&secret, headers))
}

// ---------- Handlers: autenticación ----------

async fn health() -> Json<Value> {
    Json(json!({ "ok": true, "version": env!("CARGO_PKG_VERSION") }))
}

async fn auth_status(State(st): State<AppState>, headers: HeaderMap) -> ApiResult<Value> {
    let needs_setup = st.db.user_count().await? == 0;
    let user = match session_secret(&headers) {
        Some(secret) => st.db.session_user(secret).await?.map(|(u, _)| u),
        None => None,
    };
    Ok(Json(json!({ "needs_setup": needs_setup, "local": st.is_local(), "user": user })))
}

#[derive(Deserialize)]
struct SetupBody {
    code: String,
    username: String,
    name: String,
    password: String,
}

async fn auth_setup(State(st): State<AppState>, headers: HeaderMap, Json(b): Json<SetupBody>) -> Result<Response, ApiError> {
    let expected = st.setup_code();
    let given = b.code.trim().to_uppercase();
    match expected {
        None => return Err(Error::Forbidden("el servidor ya tiene una cuenta".into()).into()),
        Some(code) if code != given => {
            return Err(Error::Unauthorized(
                "código de configuración incorrecto (está en el registro del servidor)".into(),
            )
            .into())
        }
        Some(_) => {}
    }
    let user = st
        .db
        .create_user(NewUser { username: b.username, name: b.name, password: b.password })
        .await?;
    *st.inner.setup_code.lock().unwrap() = None;
    let cookie = start_session(&st, &user, &headers).await?;
    Ok(([(header::SET_COOKIE, cookie)], Json(user)).into_response())
}

#[derive(Deserialize)]
struct LoginBody {
    username: String,
    password: String,
}

async fn auth_login(State(st): State<AppState>, headers: HeaderMap, Json(b): Json<LoginBody>) -> Result<Response, ApiError> {
    let user = st.db.verify_login(&b.username, &b.password).await?;
    let cookie = start_session(&st, &user, &headers).await?;
    Ok(([(header::SET_COOKIE, cookie)], Json(user)).into_response())
}

async fn auth_logout(State(st): State<AppState>, headers: HeaderMap) -> Result<Response, ApiError> {
    if let Some(secret) = session_secret(&headers) {
        st.db.delete_session_by_secret(secret).await?;
    }
    let clear = axum::response::AppendHeaders([(header::SET_COOKIE, clear_cookie()), (header::SET_COOKIE, clear_legacy_cookie())]);
    Ok((StatusCode::NO_CONTENT, clear).into_response())
}

#[derive(Deserialize)]
struct LocalQuery {
    key: String,
    next: Option<String>,
}

/// Entrada sin contraseña para la app de escritorio en modo "en este equipo".
async fn auth_local(State(st): State<AppState>, headers: HeaderMap, Query(q): Query<LocalQuery>) -> Result<Response, ApiError> {
    let valid = st
        .inner
        .local_key
        .as_deref()
        .is_some_and(|k| constant_time_eq(k.as_bytes(), q.key.as_bytes()));
    if !valid {
        return Err(Error::Unauthorized("clave local no válida".into()).into());
    }
    let system = std::env::var("USER").or_else(|_| std::env::var("USERNAME")).unwrap_or_else(|_| "yo".into());
    let user = st.db.ensure_local_user(&system).await?;
    *st.inner.setup_code.lock().unwrap() = None;
    // Solo rutas relativas de este mismo sitio.
    let next = q
        .next
        .filter(|n| n.starts_with('/') && !n.starts_with("//") && !n.contains('\\'))
        .unwrap_or_else(|| "/".into());
    // Si ya hay una sesión válida, se reutiliza.
    if let Some(secret) = session_secret(&headers) {
        if st.db.session_user(secret).await?.is_some_and(|(u, _)| u.id == user.id) {
            return Ok(Redirect::to(&next).into_response());
        }
    }
    let cookie = start_session(&st, &user, &headers).await?;
    Ok(([(header::SET_COOKIE, cookie)], Redirect::to(&next)).into_response())
}

fn constant_time_eq(a: &[u8], b: &[u8]) -> bool {
    a.len() == b.len() && a.iter().zip(b).fold(0u8, |acc, (x, y)| acc | (x ^ y)) == 0
}

async fn me(auth: Auth) -> Json<User> {
    Json(auth.user)
}

#[derive(Deserialize)]
struct MeBody {
    name: String,
}

async fn update_me(State(st): State<AppState>, auth: Auth, Json(b): Json<MeBody>) -> ApiResult<User> {
    Ok(Json(st.db.update_user_name(auth.user.id, &b.name).await?))
}

#[derive(Deserialize)]
struct PasswordBody {
    current: String,
    new: String,
}

async fn change_password(State(st): State<AppState>, auth: Auth, Json(b): Json<PasswordBody>) -> Empty {
    if !st.db.check_password(auth.user.id, &b.current).await? {
        return Err(Error::Invalid("la contraseña actual no es correcta".into()).into());
    }
    st.db
        .set_password(auth.user.id, &b.new, auth.session_id.as_deref())
        .await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_sessions(State(st): State<AppState>, auth: Auth) -> ApiResult<Vec<SessionInfo>> {
    Ok(Json(
        st.db
            .list_sessions(auth.user.id, auth.session_id.as_deref())
            .await?,
    ))
}

async fn delete_session(State(st): State<AppState>, auth: Auth, Path(id): Path<String>) -> Empty {
    st.db.delete_session(auth.user.id, &id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn logout_others(State(st): State<AppState>, auth: Auth) -> ApiResult<Value> {
    let keep = auth.session_id.unwrap_or_default();
    let n = st.db.delete_other_sessions(auth.user.id, &keep).await?;
    Ok(Json(json!({ "closed": n })))
}

async fn list_tokens(State(st): State<AppState>, auth: Auth) -> ApiResult<Vec<TokenInfo>> {
    Ok(Json(st.db.list_tokens(auth.user.id).await?))
}

async fn create_token(State(st): State<AppState>, auth: Auth, Json(b): Json<NewToken>) -> ApiResult<CreatedToken> {
    Ok(Json(st.db.create_token(auth.user.id, b).await?))
}

async fn revoke_token(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.revoke_token(auth.user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Copia de seguridad de toda la base de datos (solo el administrador del servidor).
async fn backup(State(st): State<AppState>, auth: Auth) -> Result<Response, ApiError> {
    if !auth.user.is_admin {
        return Err(Error::Forbidden("solo el administrador del servidor puede descargar copias".into()).into());
    }
    let dir = std::env::temp_dir().join(format!("elyptia-backup-{}", auth::random_secret(8)));
    std::fs::create_dir_all(&dir).map_err(Error::from)?;
    let file = dir.join("elyptia.db");
    let result = async {
        st.db.backup_to(&file).await?;
        Ok::<_, Error>(tokio::fs::read(&file).await?)
    }
    .await;
    let _ = std::fs::remove_dir_all(&dir);
    let bytes = result?;
    let name = format!("elyptia-{}.db", chrono_stamp());
    Ok((
        [
            (header::CONTENT_TYPE, "application/vnd.sqlite3".to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\"")),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        bytes,
    )
        .into_response())
}

// ---------- Exportar e importar ----------

/// Tamaño máximo de un archivo importado.
const IMPORT_LIMIT: usize = 256 * 1024 * 1024;

#[derive(Deserialize)]
struct ExportQuery {
    /// json (completo), csv (tareas) o markdown (docs en un ZIP)
    #[serde(default = "default_export_format")]
    format: String,
    space_id: Option<i64>,
    /// Para descargas directas (enlaces sin cabecera): workspace que se exporta.
    workspace_id: Option<i64>,
}

fn default_export_format() -> String {
    "json".into()
}

/// Nombre de archivo sin caracteres problemáticos.
fn file_slug(s: &str) -> String {
    let slug: String = s
        .chars()
        .map(|c| if c.is_alphanumeric() { c.to_lowercase().next().unwrap_or(c) } else { '-' })
        .collect();
    let slug = slug.split('-').filter(|p| !p.is_empty()).collect::<Vec<_>>().join("-");
    if slug.is_empty() { "espacio".into() } else { slug.chars().take(40).collect() }
}

async fn export(State(st): State<AppState>, auth: Auth, Query(q): Query<ExportQuery>) -> Result<Response, ApiError> {
    let actor = match q.workspace_id {
        Some(ws) => auth.actor.in_workspace(Some(st.db.resolve_workspace(auth.user.id, Some(ws)).await?)),
        None => auth.actor,
    };
    let scope = match q.space_id {
        Some(id) => file_slug(&st.db.get_space(&actor, id).await?.name),
        None => "todo".into(),
    };
    let stamp = chrono::Local::now().format("%Y-%m-%d");
    let (mime, ext, bytes): (&str, &str, Vec<u8>) = match q.format.as_str() {
        "json" => {
            let v = st.db.export_json(&actor, q.space_id).await?;
            ("application/json", "json", serde_json::to_vec_pretty(&v).map_err(|e| Error::Invalid(e.to_string()))?)
        }
        "csv" => ("text/csv; charset=utf-8", "csv", st.db.export_tasks_csv(&actor, q.space_id).await?.into_bytes()),
        "markdown" => {
            let files = st.db.export_docs_markdown(&actor, q.space_id).await?;
            ("application/zip", "zip", transfer::zip_files(&files).map_err(|e| Error::Invalid(format!("no se pudo crear el ZIP: {e}")))?)
        }
        other => return Err(Error::Invalid(format!("formato desconocido '{other}' (json, csv o markdown)")).into()),
    };
    let name = format!("elyptia-{scope}-{stamp}.{ext}");
    Ok((
        [
            (header::CONTENT_TYPE, mime.to_string()),
            (header::CONTENT_DISPOSITION, format!("attachment; filename=\"{name}\"")),
            (header::CACHE_CONTROL, "no-store".to_string()),
        ],
        bytes,
    )
        .into_response())
}

#[derive(Deserialize)]
struct DryRun {
    #[serde(default)]
    dry_run: bool,
}

async fn import_json(State(st): State<AppState>, auth: Auth, Query(q): Query<DryRun>, Json(body): Json<Value>) -> ApiResult<transfer::ImportReport> {
    Ok(Json(st.db.import_json(&auth.actor, &body, q.dry_run).await?))
}

#[derive(Deserialize)]
struct CsvQuery {
    space_id: i64,
    list_id: Option<i64>,
    #[serde(default)]
    dry_run: bool,
}

async fn import_csv(State(st): State<AppState>, auth: Auth, Query(q): Query<CsvQuery>, body: String) -> ApiResult<csv_import::CsvReport> {
    let opts = csv_import::CsvOptions { space_id: q.space_id, list_id: q.list_id };
    Ok(Json(st.db.import_csv(&auth.actor, &body, opts, q.dry_run).await?))
}

#[derive(Deserialize)]
struct ClickUpTokenBody {
    token: String,
}

async fn clickup_preview(State(st): State<AppState>, auth: Auth, Json(b): Json<ClickUpTokenBody>) -> ApiResult<Value> {
    if auth.actor.scope.is_limited() {
        return Err(Error::Forbidden("un token con límites no puede importar".into()).into());
    }
    let base = st.inner.clickup_base.clone();
    let v = tokio::task::spawn_blocking(move || {
        let c = clickup::Client::new(&base, &b.token);
        clickup::preview(&c).map(|mut v| {
            // Cuántas llamadas hará, para estimar el tiempo (100 por minuto).
            v["calls"] = json!(*c.calls.lock().unwrap());
            v
        })
    })
    .await
    .map_err(|e| Error::Invalid(e.to_string()))?
    .map_err(Error::Invalid)?;
    Ok(Json(v))
}

async fn clickup_import(State(st): State<AppState>, auth: Auth, Json(req): Json<clickup::ImportRequest>) -> ApiResult<Value> {
    if auth.actor.scope.is_limited() {
        return Err(Error::Forbidden("un token con límites no puede importar".into()).into());
    }
    if req.space_ids.is_empty() {
        return Err(Error::Invalid("elige al menos un espacio de ClickUp".into()).into());
    }
    let id = auth::random_secret(12);
    let progress = Arc::new(Mutex::new(clickup::Progress { step: "Empezando…".into(), calls: 0 }));
    st.inner.jobs.lock().unwrap().insert(
        id.clone(),
        ImportJob { user_id: auth.user.id, status: "running", progress: progress.clone(), report: None, error: None, started: std::time::Instant::now() },
    );
    let (state, job_id, actor, user) = (st.clone(), id.clone(), auth.actor.clone(), auth.user.clone());
    tokio::spawn(async move {
        let base = state.inner.clickup_base.clone();
        let p2 = progress.clone();
        let built = tokio::task::spawn_blocking(move || {
            let c = clickup::Client::new(&base, &req.token);
            clickup::build_export(&c, &req, (&user.username, &user.name), &p2)
        })
        .await
        .map_err(|e| e.to_string())
        .and_then(|r| r);
        let result = match built {
            Ok((export, warnings)) => match state.db.import_json(&actor, &export, false).await {
                Ok(mut report) => {
                    report.warnings.retain(|w| !w.contains("a tu nombre"));
                    report.warnings.extend(warnings);
                    Ok(serde_json::to_value(report).unwrap_or(Value::Null))
                }
                Err(e) => Err(e.to_string()),
            },
            Err(e) => Err(e),
        };
        if let Some(job) = state.inner.jobs.lock().unwrap().get_mut(&job_id) {
            match result {
                Ok(r) => {
                    job.status = "done";
                    job.report = Some(r);
                }
                Err(e) => {
                    job.status = "error";
                    job.error = Some(e);
                }
            }
        }
    });
    Ok(Json(json!({ "job_id": id })))
}

async fn import_job(State(st): State<AppState>, auth: Auth, Path(id): Path<String>) -> ApiResult<Value> {
    let mut jobs = st.inner.jobs.lock().unwrap();
    // Se olvidan los trabajos terminados hace más de un día.
    jobs.retain(|_, j| j.status == "running" || j.started.elapsed() < Duration::from_secs(86_400));
    let job = jobs
        .get(&id)
        .filter(|j| j.user_id == auth.user.id)
        .cloned()
        .ok_or_else(|| Error::NotFound("importación".into()))?;
    let p = job.progress.lock().unwrap().clone();
    Ok(Json(json!({
        "status": job.status,
        "step": p.step,
        "calls": p.calls,
        "seconds": job.started.elapsed().as_secs(),
        "report": job.report,
        "error": job.error,
    })))
}

fn chrono_stamp() -> String {
    chrono::Utc::now().format("%Y%m%d-%H%M%S").to_string()
}

// ---------- MCP por HTTP ----------

/// `POST /mcp`: MCP Streamable HTTP sin sesiones. Requiere un token Bearer.
async fn mcp(State(st): State<AppState>, parts: Parts, body: String) -> Result<Response, ApiError> {
    let token = bearer(&parts.headers).ok_or_else(|| {
        Error::Unauthorized("el endpoint MCP necesita 'Authorization: Bearer <token>'".into())
    })?;
    let ip = client_ip(&parts);
    let TokenAuth { user, actor: who } = st
        .db
        .token_user(token, ip.as_deref(), &user_agent(&parts.headers))
        .await?
        .ok_or_else(|| Error::Unauthorized("token no válido o revocado".into()))?;
    let who = with_workspace(&st.db, who, user.id, &parts.headers).await?;

    let reply = match serde_json::from_str::<Value>(&body) {
        Ok(payload) => elyptia_mcp::handle_payload(&st.db, &who, payload).await,
        Err(e) => Some(elyptia_mcp::parse_error(e)),
    };
    Ok(match reply {
        Some(v) => Json(v).into_response(),
        // Solo notificaciones o respuestas: 202 sin cuerpo.
        None => StatusCode::ACCEPTED.into_response(),
    })
}

/// Sin sesiones ni flujo de eventos del servidor.
async fn mcp_get() -> Response {
    (
        StatusCode::METHOD_NOT_ALLOWED,
        [(header::ALLOW, "POST")],
        Json(json!({ "error": "usa POST" })),
    )
        .into_response()
}

// ---------- Interfaz ----------

/// Archivos de la interfaz. Las rutas sin archivo (p. ej. `/l/3/board`) reciben `index.html`,
/// porque las resuelve el router del frontend.
async fn web(uri: Uri) -> Response {
    let path = uri.path().trim_start_matches('/');
    if path == "api" || path.starts_with("api/") {
        return api_not_found().await;
    }
    if let Some(file) = (!path.is_empty()).then(|| Web::get(path)).flatten() {
        // Los archivos de assets/ llevan un hash en el nombre: se pueden cachear para siempre.
        let cache = if path.starts_with("assets/") {
            "public, max-age=31536000, immutable"
        } else {
            "no-cache"
        };
        return (
            [
                (header::CONTENT_TYPE, file.metadata.mimetype().to_string()),
                (header::CACHE_CONTROL, cache.to_string()),
            ],
            file.data,
        )
            .into_response();
    }
    // Un archivo que no existe (con extensión) es un 404 de verdad.
    if path.rsplit('/').next().is_some_and(|last| last.contains('.')) {
        return StatusCode::NOT_FOUND.into_response();
    }
    match Web::get("index.html") {
        Some(index) => (
            [
                (header::CONTENT_TYPE, "text/html; charset=utf-8"),
                (header::CACHE_CONTROL, "no-cache"),
            ],
            index.data,
        )
            .into_response(),
        None => StatusCode::NOT_FOUND.into_response(),
    }
}

// ---------- Handlers: datos ----------

async fn list_workspaces(State(st): State<AppState>, auth: Auth) -> ApiResult<Vec<WorkspaceInfo>> {
    Ok(Json(st.db.workspace_list(auth.user.id).await?))
}

async fn create_workspace(State(st): State<AppState>, auth: Auth, Json(b): Json<NewWorkspace>) -> ApiResult<WorkspaceInfo> {
    Ok(Json(st.db.create_workspace(&auth.actor, b).await?))
}

async fn update_workspace(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>, Json(b): Json<WorkspacePatch>) -> ApiResult<WorkspaceInfo> {
    Ok(Json(st.db.update_workspace(&auth.actor, id, b).await?))
}

async fn delete_workspace(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.delete_workspace(&auth.actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_workspace_members(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Vec<elyptia_core::team::WorkspaceMember>> {
    Ok(Json(st.db.workspace_members(&auth.actor, id).await?))
}

async fn add_workspace_member(
    State(st): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(b): Json<elyptia_core::team::AddWorkspaceMember>,
) -> ApiResult<elyptia_core::team::WorkspaceMember> {
    Ok(Json(st.db.add_workspace_member(&auth.actor, id, b).await?))
}

async fn update_workspace_member(
    State(st): State<AppState>,
    auth: Auth,
    Path((id, user_id)): Path<(i64, i64)>,
    Json(b): Json<elyptia_core::team::WorkspaceMemberPatch>,
) -> ApiResult<elyptia_core::team::WorkspaceMember> {
    Ok(Json(st.db.update_workspace_member(&auth.actor, id, user_id, b).await?))
}

async fn remove_workspace_member(State(st): State<AppState>, auth: Auth, Path((id, user_id)): Path<(i64, i64)>) -> Empty {
    st.db.remove_workspace_member(&auth.actor, id, user_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_workspace_invites(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Vec<elyptia_core::team::Invite>> {
    Ok(Json(st.db.list_workspace_invites(&auth.actor, id).await?))
}

async fn create_workspace_invite(
    State(st): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(b): Json<elyptia_core::team::NewWorkspaceInvite>,
) -> ApiResult<elyptia_core::team::CreatedInvite> {
    Ok(Json(st.db.create_workspace_invite(&auth.actor, id, b).await?))
}

async fn list_workspace_permissions(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Vec<PermissionState>> {
    Ok(Json(st.db.permission_states(&auth.actor, id).await?))
}

async fn list_groups(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Vec<Group>> {
    Ok(Json(st.db.list_groups(&auth.actor, id).await?))
}

async fn create_group(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>, Json(b): Json<NewGroup>) -> ApiResult<Group> {
    Ok(Json(st.db.create_group(&auth.actor, id, b).await?))
}

async fn update_group(
    State(st): State<AppState>,
    auth: Auth,
    Path((id, group_id)): Path<(i64, i64)>,
    Json(b): Json<GroupPatch>,
) -> ApiResult<Group> {
    Ok(Json(st.db.update_group(&auth.actor, id, group_id, b).await?))
}

async fn delete_group(State(st): State<AppState>, auth: Auth, Path((id, group_id)): Path<(i64, i64)>) -> Empty {
    st.db.delete_group(&auth.actor, id, group_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct PermissionBody {
    #[serde(default)]
    all_members: bool,
    #[serde(default)]
    member_ids: Vec<i64>,
    #[serde(default)]
    group_ids: Vec<i64>,
}

async fn set_workspace_permission(
    State(st): State<AppState>,
    auth: Auth,
    Path((id, permission)): Path<(i64, String)>,
    Json(b): Json<PermissionBody>,
) -> ApiResult<PermissionState> {
    Ok(Json(st.db.set_permission(&auth.actor, id, &permission, b.all_members, &b.member_ids, &b.group_ids).await?))
}

async fn revision(State(st): State<AppState>, _auth: Auth) -> ApiResult<Value> {
    Ok(Json(json!({ "rev": st.db.revision().await? })))
}

async fn tree(State(st): State<AppState>, auth: Auth) -> ApiResult<Vec<SpaceTree>> {
    Ok(Json(st.db.tree(&auth.actor).await?))
}

async fn create_space(State(st): State<AppState>, auth: Auth, Json(b): Json<NewSpace>) -> ApiResult<Space> {
    Ok(Json(st.db.create_space(&auth.actor, b).await?))
}

async fn get_space(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Space> {
    Ok(Json(st.db.get_space(&auth.actor, id).await?))
}

async fn update_space(
    State(st): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(b): Json<SpacePatch>,
) -> ApiResult<Space> {
    Ok(Json(st.db.update_space(&auth.actor, id, b).await?))
}

async fn delete_space(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.delete_space(&auth.actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn create_list(State(st): State<AppState>, auth: Auth, Json(b): Json<NewList>) -> ApiResult<ListTree> {
    Ok(Json(st.db.create_list(&auth.actor, b).await?))
}

async fn get_list(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<List> {
    Ok(Json(st.db.get_list(&auth.actor, id).await?))
}

async fn update_list(
    State(st): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(b): Json<ListPatch>,
) -> ApiResult<List> {
    Ok(Json(st.db.update_list(&auth.actor, id, b).await?))
}

async fn delete_list(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.delete_list(&auth.actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_statuses(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Vec<Status>> {
    Ok(Json(st.db.statuses(&auth.actor, id).await?))
}

async fn create_status(
    State(st): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(b): Json<NewStatus>,
) -> ApiResult<Status> {
    Ok(Json(st.db.create_status(&auth.actor, id, b).await?))
}

async fn update_status(
    State(st): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(b): Json<StatusPatch>,
) -> ApiResult<Status> {
    Ok(Json(st.db.update_status(&auth.actor, id, b).await?))
}

async fn delete_status(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.delete_status(&auth.actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_tasks(State(st): State<AppState>, auth: Auth, Query(f): Query<TaskFilter>) -> ApiResult<Vec<Task>> {
    Ok(Json(st.db.list_tasks(&auth.actor, f).await?))
}

/// Clave que manda el cliente al reintentar creaciones hechas sin conexión.
fn idempotency_key(headers: &HeaderMap) -> Option<String> {
    own_header(headers, "idempotency-key")
        .map(str::trim)
        .filter(|k| !k.is_empty() && k.len() <= 100)
        .map(str::to_string)
}

/// Cuándo se hizo el cambio en el dispositivo (milisegundos), si viene de la cola sin conexión.
fn client_time(headers: &HeaderMap) -> Option<chrono::DateTime<chrono::Utc>> {
    let ms: i64 = own_header(headers, "client-time")?.parse().ok()?;
    chrono::DateTime::from_timestamp_millis(ms)
}

async fn create_task(State(st): State<AppState>, auth: Auth, headers: HeaderMap, Json(b): Json<NewTask>) -> ApiResult<Task> {
    let key = idempotency_key(&headers);
    if let Some(k) = &key {
        if let Some(id) = st.db.idempotent_result(auth.user.id, k, "task").await? {
            return Ok(Json(st.db.get_task(&auth.actor, id).await?));
        }
    }
    let task = st.db.create_task(&auth.actor, b).await?;
    if let Some(k) = &key {
        st.db.remember_idempotent(auth.user.id, k, "task", task.id).await?;
    }
    Ok(Json(task))
}

async fn task_detail(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<TaskDetail> {
    Ok(Json(st.db.task_detail(&auth.actor, id).await?))
}

/// Con `X-Elyptia-Client-Time` (cambio hecho sin conexión), los campos que alguien cambió
/// después no se tocan; van en la cabecera `X-Elyptia-Ignored`.
async fn update_task(
    State(st): State<AppState>,
    auth: Auth,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(b): Json<TaskPatch>,
) -> Result<Response, ApiError> {
    let (task, ignored) = st.db.update_task_at(&auth.actor, id, b, client_time(&headers)).await?;
    let mut res = Json(task).into_response();
    if !ignored.is_empty() {
        if let Ok(v) = HeaderValue::from_str(&ignored.join(",")) {
            res.headers_mut().insert("x-elyptia-ignored", v);
        }
    }
    Ok(res)
}

async fn complete_task(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Task> {
    Ok(Json(st.db.complete_task(&auth.actor, id).await?))
}

async fn delete_task(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.delete_task(&auth.actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_comments(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Vec<Comment>> {
    Ok(Json(st.db.comments(&auth.actor, id).await?))
}

async fn edit_comment(
    State(st): State<AppState>,
    auth: Auth,
    Path((id, comment_id)): Path<(i64, i64)>,
    Json(b): Json<NewComment>,
) -> ApiResult<Comment> {
    Ok(Json(st.db.edit_comment(&auth.actor, id, comment_id, b).await?))
}

async fn delete_comment(
    State(st): State<AppState>,
    auth: Auth,
    Path((id, comment_id)): Path<(i64, i64)>,
) -> Empty {
    st.db.delete_comment(&auth.actor, id, comment_id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn add_comment(
    State(st): State<AppState>,
    auth: Auth,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(b): Json<NewComment>,
) -> ApiResult<Comment> {
    let key = idempotency_key(&headers);
    if let Some(k) = &key {
        if let Some(cid) = st.db.idempotent_result(auth.user.id, k, "comment").await? {
            if let Some(c) = st.db.task_detail(&auth.actor, id).await?.comments.into_iter().find(|c| c.id == cid) {
                return Ok(Json(c));
            }
        }
    }
    let comment = st.db.add_comment(&auth.actor, id, b).await?;
    if let Some(k) = &key {
        st.db.remember_idempotent(auth.user.id, k, "comment", comment.id).await?;
    }
    Ok(Json(comment))
}

// ---------- Handlers: fase 2 ----------

async fn list_members(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Vec<Member>> {
    Ok(Json(st.db.members(&auth.actor, id).await?))
}

async fn list_fields(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Vec<CustomField>> {
    Ok(Json(st.db.list_fields(&auth.actor, id).await?))
}

async fn create_field(
    State(st): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(b): Json<NewField>,
) -> ApiResult<CustomField> {
    Ok(Json(st.db.create_field(&auth.actor, id, b).await?))
}

async fn update_field(
    State(st): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(b): Json<FieldPatch>,
) -> ApiResult<CustomField> {
    Ok(Json(st.db.update_field(&auth.actor, id, b).await?))
}

async fn delete_field(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.delete_field(&auth.actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn create_folder(State(st): State<AppState>, auth: Auth, Json(b): Json<NewFolder>) -> ApiResult<Folder> {
    Ok(Json(st.db.create_folder(&auth.actor, b).await?))
}

async fn update_folder(
    State(st): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(b): Json<FolderPatch>,
) -> ApiResult<Folder> {
    Ok(Json(st.db.update_folder(&auth.actor, id, b).await?))
}

async fn delete_folder(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.delete_folder(&auth.actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_views(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Vec<SavedView>> {
    Ok(Json(st.db.list_views(&auth.actor, id).await?))
}

async fn create_view(
    State(st): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(b): Json<NewView>,
) -> ApiResult<SavedView> {
    Ok(Json(st.db.create_view(&auth.actor, id, b).await?))
}

async fn update_view(
    State(st): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(b): Json<ViewPatch>,
) -> ApiResult<SavedView> {
    Ok(Json(st.db.update_view(&auth.actor, id, b).await?))
}

async fn delete_view(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.delete_view(&auth.actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_dependencies(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Value> {
    let pairs = st.db.list_dependencies(&auth.actor, id).await?;
    Ok(Json(json!(pairs.iter().map(|(t, d)| json!({ "task_id": t, "depends_on": d })).collect::<Vec<_>>())))
}

#[derive(Deserialize)]
struct DependencyBody {
    depends_on: i64,
}

async fn add_dependency(
    State(st): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(b): Json<DependencyBody>,
) -> ApiResult<TaskDetail> {
    st.db.add_dependency(&auth.actor, id, b.depends_on).await?;
    Ok(Json(st.db.task_detail(&auth.actor, id).await?))
}

async fn remove_dependency(
    State(st): State<AppState>,
    auth: Auth,
    Path((id, other)): Path<(i64, i64)>,
) -> ApiResult<TaskDetail> {
    st.db.remove_dependency(&auth.actor, id, other).await?;
    Ok(Json(st.db.task_detail(&auth.actor, id).await?))
}

async fn task_activity(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Vec<Activity>> {
    Ok(Json(st.db.task_activity(&auth.actor, id).await?))
}

async fn add_time_entry(
    State(st): State<AppState>,
    auth: Auth,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Json(b): Json<NewTimeEntry>,
) -> ApiResult<TimeEntry> {
    Ok(Json(st.db.add_time_entry_at(&auth.actor, id, b, client_time(&headers)).await?))
}

/// Con `X-Elyptia-Client-Time` (hecho sin conexión), el temporizador empieza o se para a esa hora.
async fn start_timer(State(st): State<AppState>, auth: Auth, headers: HeaderMap, Path(id): Path<i64>) -> ApiResult<TimeEntry> {
    Ok(Json(st.db.start_timer_at(&auth.actor, id, client_time(&headers)).await?))
}

async fn running_timer(State(st): State<AppState>, auth: Auth) -> ApiResult<Option<TimeEntry>> {
    Ok(Json(st.db.running_timer(&auth.actor).await?))
}

async fn stop_timer(State(st): State<AppState>, auth: Auth, headers: HeaderMap) -> ApiResult<Option<TimeEntry>> {
    Ok(Json(st.db.stop_timer_at(&auth.actor, client_time(&headers)).await?))
}

async fn delete_time_entry(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.delete_time_entry(&auth.actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct InboxQuery {
    #[serde(default)]
    unread: bool,
    limit: Option<i64>,
}

async fn inbox(State(st): State<AppState>, auth: Auth, Query(q): Query<InboxQuery>) -> ApiResult<Vec<Notification>> {
    Ok(Json(st.db.inbox(&auth.actor, q.unread, q.limit.unwrap_or(100)).await?))
}

async fn inbox_count(State(st): State<AppState>, auth: Auth) -> ApiResult<Value> {
    Ok(Json(json!({ "unread": st.db.unread_count(&auth.actor).await? })))
}

#[derive(Deserialize)]
struct ReadBody {
    /// Sin ids: todas.
    ids: Option<Vec<i64>>,
}

async fn inbox_read(State(st): State<AppState>, auth: Auth, Json(b): Json<ReadBody>) -> ApiResult<Value> {
    let n = st.db.mark_read(&auth.actor, b.ids.as_deref()).await?;
    Ok(Json(json!({ "marked": n })))
}

// ---------- Equipo ----------

#[derive(Deserialize)]
struct AddMemberBody {
    username: String,
    role: Option<String>,
}

async fn add_member(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>, Json(b): Json<AddMemberBody>) -> ApiResult<Member> {
    Ok(Json(st.db.add_member(&auth.actor, id, &b.username, b.role.as_deref()).await?))
}

#[derive(Deserialize)]
struct RoleBody {
    role: String,
}

async fn set_member_role(State(st): State<AppState>, auth: Auth, Path((id, user)): Path<(i64, i64)>, Json(b): Json<RoleBody>) -> Empty {
    st.db.set_member_role(&auth.actor, id, user, &b.role).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_member(State(st): State<AppState>, auth: Auth, Path((id, user)): Path<(i64, i64)>) -> Empty {
    st.db.remove_member(&auth.actor, id, user).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_invites(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Vec<elyptia_core::team::Invite>> {
    Ok(Json(st.db.list_invites(&auth.actor, id).await?))
}

async fn create_invite(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>, Json(b): Json<elyptia_core::team::NewInvite>) -> ApiResult<elyptia_core::team::CreatedInvite> {
    Ok(Json(st.db.create_invite(&auth.actor, id, b).await?))
}

async fn revoke_invite(State(st): State<AppState>, auth: Auth, Path(key): Path<String>) -> Empty {
    let id: i64 = key.parse().map_err(|_| Error::NotFound("invitación".into()))?;
    st.db.revoke_invite(&auth.actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn invite_info(State(st): State<AppState>, Path(key): Path<String>) -> ApiResult<elyptia_core::team::InviteInfo> {
    Ok(Json(st.db.invite_info(&key).await?))
}

/// Con sesión (o token), se acepta con esa cuenta; sin ella, se crea la cuenta (o se reclama la
/// de la persona sin acceso) y se entra.
async fn accept_invite(State(st): State<AppState>, request: axum::extract::Request) -> Result<Response, ApiError> {
    let (mut parts, body) = request.into_parts();
    let key = parts.uri.path().rsplit('/').nth(1).unwrap_or_default().to_string();
    let has_credentials = bearer(&parts.headers).is_some() || session_secret(&parts.headers).is_some();
    if has_credentials {
        if let Ok(auth) = Auth::from_request_parts(&mut parts, &st).await {
            let res = st.db.accept_invite(auth.user.id, &key).await?;
            return Ok(Json(json!({ "workspace_id": res.workspace_id, "space_id": res.space_id, "user": st.db.get_user(auth.user.id).await? })).into_response());
        }
    }
    let bytes = axum::body::to_bytes(body, 64 * 1024).await.map_err(|_| Error::Invalid("cuerpo no válido".into()))?;
    let signup: elyptia_core::team::InviteSignup = serde_json::from_slice(&bytes)
        .map_err(|_| Error::Invalid("indica usuario, nombre y contraseña para crear tu cuenta".into()))?;
    let (user, res) = st.db.accept_invite_signup(&key, signup).await?;
    let cookie = start_session(&st, &user, &parts.headers).await?;
    Ok(([(header::SET_COOKIE, cookie)], Json(json!({ "workspace_id": res.workspace_id, "space_id": res.space_id, "user": user }))).into_response())
}

// ---------- Edición colaborativa ----------

/// El navegador manda la cookie también en WebSockets abiertos desde otras webs: solo se aceptan
/// los de la propia Elyptia (mismo host) o sin `Origin` (clientes que no son navegadores).
fn same_origin(headers: &HeaderMap) -> bool {
    let Some(origin) = headers.get(header::ORIGIN).and_then(|v| v.to_str().ok()) else { return true };
    let host = headers.get(header::HOST).and_then(|v| v.to_str().ok()).unwrap_or("");
    let origin_host = origin.split("://").nth(1).unwrap_or("").trim_end_matches('/');
    !host.is_empty() && origin_host.eq_ignore_ascii_case(host)
}

#[derive(Deserialize)]
struct DocWsQuery {
    workspace: Option<i64>,
}

async fn doc_ws(
    State(st): State<AppState>,
    auth: Auth,
    headers: HeaderMap,
    Path(id): Path<i64>,
    Query(q): Query<DocWsQuery>,
    ws: WebSocketUpgrade,
) -> Result<Response, ApiError> {
    if !same_origin(&headers) {
        return Err(Error::Forbidden("origen no permitido".into()).into());
    }
    let requested = q.workspace.or(auth.actor.workspace_id);
    let ws_id = st.db.resolve_workspace(auth.user.id, requested).await?;
    let actor = auth.actor.in_workspace(Some(ws_id));
    let live = st.db.live_doc(&actor, id).await?;
    let db = st.db.clone();
    Ok(ws.on_upgrade(move |socket| collab_ws::session(db, actor, live, socket)))
}

// ---------- Handlers: fase 3 ----------

#[derive(Deserialize)]
struct DocsQuery {
    space_id: Option<i64>,
    q: Option<String>,
}

async fn list_docs(State(st): State<AppState>, auth: Auth, Query(q): Query<DocsQuery>) -> ApiResult<Vec<DocSummary>> {
    Ok(Json(st.db.list_docs(&auth.actor, q.space_id, q.q.as_deref()).await?))
}

async fn create_doc(State(st): State<AppState>, auth: Auth, Json(b): Json<NewDoc>) -> ApiResult<Doc> {
    Ok(Json(st.db.create_doc(&auth.actor, b).await?))
}

/// El doc, con su estado Yjs (`ystate`, base64) y la época de ese estado (`yepoch`): con ellos
/// la interfaz lo puede editar sin conexión y unir los cambios al volver.
async fn get_doc(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Value> {
    use base64::Engine;
    let doc = st.db.get_doc(&auth.actor, id).await?;
    let (state, epoch) = st.db.doc_sync_state(&auth.actor, id).await?;
    let mut v = serde_json::to_value(doc).map_err(|e| Error::Invalid(e.to_string()))?;
    v["ystate"] = json!(base64::engine::general_purpose::STANDARD.encode(state));
    v["yepoch"] = json!(epoch);
    Ok(Json(v))
}

async fn update_doc(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>, Json(b): Json<DocPatch>) -> ApiResult<Doc> {
    Ok(Json(st.db.update_doc(&auth.actor, id, b).await?))
}

async fn delete_doc(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.delete_doc(&auth.actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_sprints(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Vec<Sprint>> {
    Ok(Json(st.db.list_sprints(&auth.actor, id).await?))
}

async fn create_sprint(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>, Json(b): Json<NewSprint>) -> ApiResult<Sprint> {
    Ok(Json(st.db.create_sprint(&auth.actor, id, b).await?))
}

async fn update_sprint(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>, Json(b): Json<SprintPatch>) -> ApiResult<Sprint> {
    Ok(Json(st.db.update_sprint(&auth.actor, id, b).await?))
}

async fn delete_sprint(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.delete_sprint(&auth.actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn sprint_report(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<SprintReport> {
    Ok(Json(st.db.sprint_report(&auth.actor, id).await?))
}

async fn list_automations(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Vec<Automation>> {
    Ok(Json(st.db.list_automations(&auth.actor, id).await?))
}

async fn create_automation(
    State(st): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(b): Json<NewAutomation>,
) -> ApiResult<Automation> {
    Ok(Json(st.db.create_automation(&auth.actor, id, b).await?))
}

async fn update_automation(
    State(st): State<AppState>,
    auth: Auth,
    Path(id): Path<i64>,
    Json(b): Json<AutomationPatch>,
) -> ApiResult<Automation> {
    Ok(Json(st.db.update_automation(&auth.actor, id, b).await?))
}

async fn delete_automation(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.delete_automation(&auth.actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn add_reminder(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>, Json(b): Json<NewReminder>) -> ApiResult<Reminder> {
    Ok(Json(st.db.add_reminder(&auth.actor, id, b).await?))
}

async fn delete_reminder(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.delete_reminder(&auth.actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

/// Los secretos (token de Telegram) no se devuelven completos.
fn masked_settings(mut v: Value) -> Value {
    if let Some(t) = v.get("telegram_token").and_then(Value::as_str).map(str::to_string) {
        let shown: String = t.chars().take(6).collect();
        v["telegram_token"] = json!(format!("{shown}…"));
        v["telegram_token_set"] = json!(true);
    }
    v
}

async fn get_settings(State(st): State<AppState>, auth: Auth) -> ApiResult<Value> {
    Ok(Json(masked_settings(st.db.user_settings(auth.user.id).await?)))
}

async fn update_settings(State(st): State<AppState>, auth: Auth, Json(b): Json<Value>) -> ApiResult<Value> {
    // Solo claves conocidas
    const KEYS: [&str; 5] = ["ntfy_url", "telegram_token", "telegram_chat_id", "browser_notifications", "onboarding_done"];
    let Value::Object(map) = b else {
        return Err(Error::Invalid("los ajustes deben ser un objeto".into()).into());
    };
    if let Some(k) = map.keys().find(|k| !KEYS.contains(&k.as_str())) {
        return Err(Error::Invalid(format!("ajuste desconocido '{k}'")).into());
    }
    Ok(Json(masked_settings(st.db.update_user_settings(auth.user.id, Value::Object(map)).await?)))
}

async fn test_notification(State(st): State<AppState>, auth: Auth) -> ApiResult<Value> {
    let settings = st.db.user_settings(auth.user.id).await?;
    let mut errors = notify::send(settings, "Prueba de Elyptia".into(), "Si lees esto, los recordatorios llegarán aquí.".into(), None).await;
    let pushed = push_to_user(&st, auth.user.id, json!({ "title": "Prueba de Elyptia", "body": "Si lees esto, los recordatorios llegarán a este dispositivo.", "url": "/settings/notifications", "tag": "test" })).await;
    errors.extend(pushed.errors);
    Ok(Json(json!({ "ok": errors.is_empty(), "errors": errors, "push_devices": pushed.sent })))
}

// ---------- Push ----------

struct PushResult {
    sent: usize,
    errors: Vec<String>,
}

/// Envía un aviso a todos los dispositivos suscritos del usuario y olvida los que ya no existen.
async fn push_to_user(state: &AppState, user_id: i64, payload: Value) -> PushResult {
    let mut out = PushResult { sent: 0, errors: Vec::new() };
    let subs = match state.db.push_subscriptions(user_id).await {
        Ok(s) => s,
        Err(e) => {
            out.errors.push(e.to_string());
            return out;
        }
    };
    let subject = state.inner.public_url.clone().filter(|u| u.starts_with("https://")).unwrap_or_else(|| "mailto:elyptia@example.com".into());
    for sub in subs {
        let (vapid, subject, payload) = (state.inner.vapid.clone(), subject.clone(), payload.clone());
        let (endpoint, p256dh, auth) = (sub.endpoint.clone(), sub.p256dh.clone(), sub.auth.clone());
        let result = tokio::task::spawn_blocking(move || push::send(&vapid, &subject, &endpoint, &p256dh, &auth, &payload)).await;
        match result {
            Ok(push::Sent::Ok) => {
                out.sent += 1;
                let _ = state.db.push_delivered(sub.id).await;
            }
            Ok(push::Sent::Gone(why)) => {
                tracing::info!("suscripción push {} olvidada: {why}", sub.id);
                let _ = state.db.drop_push_subscription(sub.id).await;
            }
            Ok(push::Sent::Failed(e)) => {
                tracing::warn!("push a {}: {e}", sub.endpoint);
                out.errors.push(format!("push: {e}"));
            }
            Err(e) => out.errors.push(e.to_string()),
        }
    }
    out
}

async fn push_key(State(st): State<AppState>, _auth: Auth) -> ApiResult<Value> {
    Ok(Json(json!({ "public_key": st.inner.vapid.public_b64() })))
}

async fn list_push(State(st): State<AppState>, auth: Auth) -> ApiResult<Vec<push_store::PushSubscription>> {
    Ok(Json(st.db.push_subscriptions(auth.user.id).await?))
}

async fn add_push(State(st): State<AppState>, auth: Auth, headers: HeaderMap, Json(b): Json<push_store::NewPushSubscription>) -> ApiResult<push_store::PushSubscription> {
    if !push::valid_endpoint(&b.endpoint, st.inner.push_allow_local) {
        return Err(Error::Invalid("dirección de suscripción no válida (debe ser HTTPS)".into()).into());
    }
    Ok(Json(st.db.add_push_subscription(auth.user.id, &b, &user_agent(&headers)).await?))
}

#[derive(Deserialize)]
struct EndpointBody {
    endpoint: String,
}

async fn remove_push(State(st): State<AppState>, auth: Auth, Json(b): Json<EndpointBody>) -> Empty {
    st.db.delete_push_subscription(auth.user.id, &b.endpoint).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn remove_push_by_id(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.delete_push_subscription_by_id(auth.user.id, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_templates(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Vec<Template>> {
    Ok(Json(st.db.list_templates(&auth.actor, id).await?))
}

#[derive(Deserialize)]
struct NameBody {
    name: String,
}

async fn save_task_template(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>, Json(b): Json<NameBody>) -> ApiResult<Template> {
    Ok(Json(st.db.save_task_template(&auth.actor, id, &b.name).await?))
}

async fn save_list_template(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>, Json(b): Json<NameBody>) -> ApiResult<Template> {
    Ok(Json(st.db.save_list_template(&auth.actor, id, &b.name).await?))
}

async fn delete_template(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.delete_template(&auth.actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct ApplyBody {
    list_id: Option<i64>,
    space_id: Option<i64>,
    folder_id: Option<i64>,
    name: Option<String>,
}

async fn apply_template(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>, Json(b): Json<ApplyBody>) -> ApiResult<Value> {
    Ok(Json(
        st.db
            .apply_template(&auth.actor, id, b.list_id, b.space_id, b.folder_id, b.name.as_deref())
            .await?,
    ))
}

async fn list_dashboards(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> ApiResult<Vec<Dashboard>> {
    Ok(Json(st.db.list_dashboards(&auth.actor, id).await?))
}

#[derive(Deserialize)]
struct NewDashboardBody {
    name: String,
    #[serde(default)]
    widgets: Value,
}

async fn create_dashboard(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>, Json(b): Json<NewDashboardBody>) -> ApiResult<Dashboard> {
    Ok(Json(st.db.create_dashboard(&auth.actor, id, &b.name, b.widgets).await?))
}

async fn update_dashboard(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>, Json(b): Json<DashboardPatch>) -> ApiResult<Dashboard> {
    Ok(Json(st.db.update_dashboard(&auth.actor, id, b).await?))
}

async fn delete_dashboard(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>) -> Empty {
    st.db.delete_dashboard(&auth.actor, id).await?;
    Ok(StatusCode::NO_CONTENT)
}

#[derive(Deserialize)]
struct StatsQuery {
    list_id: Option<i64>,
    /// «me», un id o un nombre de usuario.
    assignee: Option<String>,
    tag: Option<String>,
    priority: Option<i64>,
    weeks: Option<i64>,
    days: Option<i64>,
}

async fn space_stats(State(st): State<AppState>, auth: Auth, Path(id): Path<i64>, Query(q): Query<StatsQuery>) -> ApiResult<SpaceStats> {
    let assignee = match q.assignee.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        None => None,
        Some("me") => Some(auth.user.id),
        Some(s) => match s.parse::<i64>() {
            Ok(n) => Some(n),
            Err(_) => Some(st.db.find_user(s).await?.ok_or_else(|| Error::Invalid(format!("no existe el usuario '{s}'")))?.id),
        },
    };
    let filter = StatsFilter { list_id: q.list_id, assignee, tag: q.tag, priority: q.priority, weeks: q.weeks, days: q.days };
    Ok(Json(st.db.space_stats_with(&auth.actor, id, filter).await?))
}

#[cfg(test)]
mod tests {
    #[test]
    fn sello_de_fecha() {
        let s = super::chrono_stamp();
        assert_eq!(s.len(), 15);
        assert!(s.starts_with("20"));
    }
}
