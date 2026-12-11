//! API HTTP de Orbita + interfaz web incrustada en el binario.

use axum::extract::{Path, Query, State};
use axum::http::{header, StatusCode};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use orbita_core::*;
use serde_json::json;

const INDEX_HTML: &str = include_str!("../static/index.html");
const APP_JS: &str = include_str!("../static/app.js");
const STYLES_CSS: &str = include_str!("../static/styles.css");
// Logo sin fondo (transparente) para la interfaz y el favicon.
const MARK_DARK_SVG: &str = include_str!("../../../assets/mark-icon-dark.svg");
const MARK_LIGHT_SVG: &str = include_str!("../../../assets/mark-icon-light.svg");

pub fn router(db: Db) -> Router {
    Router::new()
        .route("/", get(|| asset("text/html; charset=utf-8", INDEX_HTML)))
        .route("/app.js", get(|| asset("text/javascript; charset=utf-8", APP_JS)))
        .route("/styles.css", get(|| asset("text/css; charset=utf-8", STYLES_CSS)))
        .route("/mark-dark.svg", get(|| asset("image/svg+xml", MARK_DARK_SVG)))
        .route("/mark-light.svg", get(|| asset("image/svg+xml", MARK_LIGHT_SVG)))
        .route("/favicon.ico", get(|| asset("image/svg+xml", MARK_DARK_SVG)))
        .route("/api/rev", get(revision))
        .route("/api/tree", get(tree))
        .route("/api/spaces", post(create_space))
        .route("/api/spaces/{id}", patch(update_space).delete(delete_space))
        .route("/api/lists", post(create_list))
        .route("/api/lists/{id}", get(get_list).patch(update_list).delete(delete_list))
        .route("/api/lists/{id}/statuses", get(list_statuses).post(create_status))
        .route("/api/statuses/{id}", patch(update_status).delete(delete_status))
        .route("/api/tasks", get(list_tasks).post(create_task))
        .route("/api/tasks/{id}", get(task_detail).patch(update_task).delete(delete_task))
        .route("/api/tasks/{id}/complete", post(complete_task))
        .route("/api/tasks/{id}/comments", get(list_comments).post(add_comment))
        .with_state(db)
}

/// Sirve la API y la interfaz en el listener dado.
pub async fn serve(db: Db, listener: tokio::net::TcpListener) -> std::io::Result<()> {
    axum::serve(listener, router(db)).await
}

async fn asset(content_type: &'static str, body: &'static str) -> impl IntoResponse {
    (
        [
            (header::CONTENT_TYPE, content_type),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        body,
    )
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
