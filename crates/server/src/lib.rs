//! API HTTP de Orbita + interfaz web incrustada en el binario.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode, Uri};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use orbita_core::*;
use rust_embed::RustEmbed;
use serde_json::json;

/// Prefijo de la API. Los cambios incompatibles irán a `/api/v2`.
pub const API_PREFIX: &str = "/api/v1";

/// Interfaz compilada (`web/dist`), copiada a OUT_DIR por `build.rs`.
#[derive(RustEmbed)]
#[folder = "$OUT_DIR/web"]
struct Web;

pub fn router(db: Db) -> Router {
    Router::new()
        .nest(API_PREFIX, api_v1())
        .fallback(web)
        .with_state(db)
}

fn api_v1() -> Router<Db> {
    Router::new()
        .route("/rev", get(revision))
        .route("/tree", get(tree))
        .route("/spaces", post(create_space))
        .route("/spaces/{id}", patch(update_space).delete(delete_space))
        .route("/lists", post(create_list))
        .route("/lists/{id}", get(get_list).patch(update_list).delete(delete_list))
        .route("/lists/{id}/statuses", get(list_statuses).post(create_status))
        .route("/statuses/{id}", patch(update_status).delete(delete_status))
        .route("/tasks", get(list_tasks).post(create_task))
        .route("/tasks/{id}", get(task_detail).patch(update_task).delete(delete_task))
        .route("/tasks/{id}/complete", post(complete_task))
        .route("/tasks/{id}/comments", get(list_comments).post(add_comment))
        .fallback(api_not_found)
}

/// Sirve la API y la interfaz en el listener dado.
pub async fn serve(db: Db, listener: tokio::net::TcpListener) -> std::io::Result<()> {
    axum::serve(listener, router(db)).await
}

async fn api_not_found() -> Response {
    (StatusCode::NOT_FOUND, Json(json!({ "error": "ruta de la API no encontrada" }))).into_response()
}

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

// ---------- Handlers ----------

async fn revision(State(db): State<Db>) -> ApiResult<serde_json::Value> {
    Ok(Json(json!({ "rev": db.revision().await? })))
}

async fn tree(State(db): State<Db>) -> ApiResult<Vec<SpaceTree>> {
    Ok(Json(db.tree().await?))
}

async fn create_space(State(db): State<Db>, Json(b): Json<NewSpace>) -> ApiResult<Space> {
    Ok(Json(db.create_space(b).await?))
}

async fn update_space(
    State(db): State<Db>,
    Path(id): Path<i64>,
    Json(b): Json<SpacePatch>,
) -> ApiResult<Space> {
    Ok(Json(db.update_space(id, b).await?))
}

async fn delete_space(State(db): State<Db>, Path(id): Path<i64>) -> Empty {
    db.delete_space(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn create_list(State(db): State<Db>, Json(b): Json<NewList>) -> ApiResult<ListTree> {
    Ok(Json(db.create_list(b).await?))
}

async fn get_list(State(db): State<Db>, Path(id): Path<i64>) -> ApiResult<List> {
    Ok(Json(db.get_list(id).await?))
}

async fn update_list(
    State(db): State<Db>,
    Path(id): Path<i64>,
    Json(b): Json<ListPatch>,
) -> ApiResult<List> {
    Ok(Json(db.update_list(id, b).await?))
}

async fn delete_list(State(db): State<Db>, Path(id): Path<i64>) -> Empty {
    db.delete_list(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_statuses(State(db): State<Db>, Path(id): Path<i64>) -> ApiResult<Vec<Status>> {
    Ok(Json(db.statuses(id).await?))
}

async fn create_status(
    State(db): State<Db>,
    Path(id): Path<i64>,
    Json(b): Json<NewStatus>,
) -> ApiResult<Status> {
    Ok(Json(db.create_status(id, b).await?))
}

async fn update_status(
    State(db): State<Db>,
    Path(id): Path<i64>,
    Json(b): Json<StatusPatch>,
) -> ApiResult<Status> {
    Ok(Json(db.update_status(id, b).await?))
}

async fn delete_status(State(db): State<Db>, Path(id): Path<i64>) -> Empty {
    db.delete_status(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_tasks(State(db): State<Db>, Query(f): Query<TaskFilter>) -> ApiResult<Vec<Task>> {
    Ok(Json(db.list_tasks(f).await?))
}

async fn create_task(State(db): State<Db>, Json(b): Json<NewTask>) -> ApiResult<Task> {
    Ok(Json(db.create_task(b).await?))
}

async fn task_detail(State(db): State<Db>, Path(id): Path<i64>) -> ApiResult<TaskDetail> {
    Ok(Json(db.task_detail(id).await?))
}

async fn update_task(
    State(db): State<Db>,
    Path(id): Path<i64>,
    Json(b): Json<TaskPatch>,
) -> ApiResult<Task> {
    Ok(Json(db.update_task(id, b).await?))
}

async fn complete_task(State(db): State<Db>, Path(id): Path<i64>) -> ApiResult<Task> {
    Ok(Json(db.complete_task(id).await?))
}

async fn delete_task(State(db): State<Db>, Path(id): Path<i64>) -> Empty {
    db.delete_task(id).await?;
    Ok(StatusCode::NO_CONTENT)
}

async fn list_comments(State(db): State<Db>, Path(id): Path<i64>) -> ApiResult<Vec<Comment>> {
    Ok(Json(db.comments(id).await?))
}

async fn add_comment(
    State(db): State<Db>,
    Path(id): Path<i64>,
    Json(b): Json<NewComment>,
) -> ApiResult<Comment> {
    Ok(Json(db.add_comment(id, b).await?))
}
