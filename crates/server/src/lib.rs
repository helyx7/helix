use anyhow::Context;
use axum::body::Body;
use axum::extract::{FromRequestParts, Path, Query, Request, State};
use axum::http::request::Parts;
use axum::http::{header, HeaderMap, StatusCode};
use axum::middleware::{self, Next};
use axum::response::sse::{Event as SseEvent, KeepAlive, Sse};
use axum::response::{IntoResponse, Response};
use axum::routing::{get, patch, post};
use axum::{Json, Router};
use chrono::{DateTime, Duration, Utc};
use futures::StreamExt;
use helix_core::auth;
use helix_core::config::Config;
use helix_core::db;
use helix_core::models::{
    Annotation, Category, CountRow, Dashboard, DayRow, Document, Event, Item, Note, Notification,
    Source, SyncRun, Task, Totals, User,
};
use helix_ingest::Engine;
use helix_notify::{Notice, Notifier};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::SqlitePool;
use std::convert::Infallible;
use std::sync::Arc;
use tokio::sync::broadcast;
use tokio_stream::wrappers::BroadcastStream;
use tower_http::trace::TraceLayer;

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<Config>,
    pub pool: SqlitePool,
    pub tx: broadcast::Sender<String>,
    pub notifier: Notifier,
    pub engine: Arc<Engine>,
}

#[derive(Debug)]
pub struct AppError {
    status: StatusCode,
    message: String,
}

impl AppError {
    pub fn bad(msg: impl Into<String>) -> Self {
        Self { status: StatusCode::BAD_REQUEST, message: msg.into() }
    }
    pub fn unauthorized() -> Self {
        Self { status: StatusCode::UNAUTHORIZED, message: "authentification requise".into() }
    }
    pub fn not_found() -> Self {
        Self { status: StatusCode::NOT_FOUND, message: "introuvable".into() }
    }
    pub fn internal(e: impl std::fmt::Display) -> Self {
        tracing::error!("internal error: {e}");
        Self { status: StatusCode::INTERNAL_SERVER_ERROR, message: "erreur interne".into() }
    }
}

impl IntoResponse for AppError {
    fn into_response(self) -> Response {
        (self.status, Json(json!({ "error": self.message }))).into_response()
    }
}

impl From<sqlx::Error> for AppError {
    fn from(e: sqlx::Error) -> Self {
        Self::internal(e)
    }
}
impl From<anyhow::Error> for AppError {
    fn from(e: anyhow::Error) -> Self {
        Self::internal(e)
    }
}

#[derive(Clone, Debug)]
pub struct CurrentUser(pub User);

impl FromRequestParts<AppState> for CurrentUser {
    type Rejection = AppError;

    async fn from_request_parts(parts: &mut Parts, _state: &AppState) -> Result<Self, Self::Rejection> {
        parts
            .extensions
            .get::<CurrentUser>()
            .cloned()
            .ok_or_else(AppError::unauthorized)
    }
}

fn cookie(headers: &HeaderMap, name: &str) -> Option<String> {
    let raw = headers.get(header::COOKIE)?.to_str().ok()?;
    raw.split(';')
        .filter_map(|part| part.trim().split_once('='))
        .find(|(k, _)| *k == name)
        .map(|(_, v)| v.to_string())
}

fn session_cookie(cfg: &Config, token: &str) -> String {
    let max_age = cfg.server.session_hours * 3600;
    let secure = if cfg.server.secure_cookies { "; Secure" } else { "" };
    format!("helix_session={token}; HttpOnly; SameSite=Lax; Path=/; Max-Age={max_age}{secure}")
}

fn clear_cookie() -> String {
    "helix_session=; HttpOnly; SameSite=Lax; Path=/; Max-Age=0".into()
}

pub fn router(state: AppState) -> Router {
    let public = Router::new()
        .route("/", get(index))
        .route("/healthz", get(healthz))
        .route("/manifest.webmanifest", get(manifest))
        .route("/sw.js", get(service_worker))
        .route("/app.css", get(app_css))
        .route("/app.js", get(app_js))
        .route("/icon-192.png", get(icon_192))
        .route("/icon-512.png", get(icon_512))
        .route("/icon-maskable-512.png", get(icon_maskable))
        .route("/apple-touch-icon.png", get(apple_touch_icon))
        .route("/api/login", post(login))
        .route("/cal/{token}/helix.ics", get(calendar_feed));

    let protected = Router::new()
        .route("/api/me", get(me))
        .route("/api/logout", post(logout))
        .route("/api/config", get(config_info))
        .route("/api/readiness", get(readiness_report))
        .route("/api/dashboard", get(dashboard))
        .route("/api/stats", get(stats))
        .route("/api/items", get(list_items))
        .route("/api/items/{id}", get(get_item).patch(patch_item))
        .route("/api/events", get(list_events))
        .route("/api/tasks", get(list_tasks).post(create_task))
        .route("/api/tasks/{id}", patch(update_task))
        .route("/api/tasks/{id}/action", post(task_action))
        .route("/api/documents", get(list_documents))
        .route("/api/documents/{id}/file", get(document_file))
        .route("/api/notes", get(list_notes).post(create_note))
        .route("/api/notes/{id}", patch(update_note).delete(delete_note))
        .route("/api/sources", get(list_sources))
        .route("/api/sources/{id}/sync", post(sync_source))
        .route("/api/categories", get(list_categories))
        .route("/api/notifications", get(list_notifications))
        .route("/api/notifications/test", post(test_notification))
        .route("/api/settings", get(get_settings).put(put_settings))
        .route("/api/stream", get(stream))
        .layer(middleware::from_fn_with_state(state.clone(), auth_mw));

    public
        .merge(protected)
        .with_state(state)
        .layer(TraceLayer::new_for_http())
}

async fn auth_mw(State(state): State<AppState>, mut req: Request, next: Next) -> Result<Response, AppError> {
    let token = cookie(req.headers(), "helix_session");
    let user = match token {
        Some(t) => auth::user_for_session(&state.pool, &t).await?,
        None => None,
    };
    let Some(user) = user else {
        return Err(AppError::unauthorized());
    };
    req.extensions_mut().insert(CurrentUser(user));
    Ok(next.run(req).await)
}

async fn healthz() -> Json<Value> {
    Json(json!({ "ok": true, "service": "helix" }))
}

async fn index() -> Response {
    (
        [(header::CONTENT_TYPE, "text/html; charset=utf-8")],
        include_str!("dashboard.html"),
    )
        .into_response()
}

async fn manifest() -> Response {
    (
        [
            (header::CONTENT_TYPE, "application/manifest+json"),
            (header::CACHE_CONTROL, "public, max-age=3600"),
        ],
        include_str!("../assets/manifest.webmanifest"),
    )
        .into_response()
}

async fn service_worker() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        include_str!("../assets/sw.js"),
    )
        .into_response()
}

async fn app_css() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/css; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        include_str!("../assets/dashboard.css"),
    )
        .into_response()
}

async fn app_js() -> Response {
    (
        [
            (header::CONTENT_TYPE, "text/javascript; charset=utf-8"),
            (header::CACHE_CONTROL, "no-cache"),
        ],
        include_str!("../assets/dashboard.js"),
    )
        .into_response()
}

fn png(bytes: &'static [u8]) -> Response {
    (
        [
            (header::CONTENT_TYPE, "image/png"),
            (header::CACHE_CONTROL, "public, max-age=604800"),
        ],
        bytes,
    )
        .into_response()
}

async fn icon_192() -> Response {
    png(include_bytes!("../assets/icon-192.png"))
}

async fn icon_512() -> Response {
    png(include_bytes!("../assets/icon-512.png"))
}

async fn icon_maskable() -> Response {
    png(include_bytes!("../assets/icon-maskable-512.png"))
}

async fn apple_touch_icon() -> Response {
    png(include_bytes!("../assets/apple-touch-icon.png"))
}

#[derive(Deserialize)]
struct LoginReq {
    username: String,
    password: String,
}

async fn login(State(state): State<AppState>, Json(req): Json<LoginReq>) -> Result<Response, AppError> {
    let user = auth::find_user(&state.pool, &req.username)
        .await?
        .ok_or_else(|| AppError::bad("identifiants invalides"))?;
    if !auth::verify_password(&user.password_hash, &req.password) {
        return Err(AppError::bad("identifiants invalides"));
    }
    let token = auth::create_session(&state.pool, user.id, state.cfg.server.session_hours).await?;
    let mut user = user;
    user.password_hash.clear();
    Ok((
        [(header::SET_COOKIE, session_cookie(&state.cfg, &token))],
        Json(json!({ "user": user.username })),
    )
        .into_response())
}

async fn logout(State(state): State<AppState>, headers: HeaderMap) -> Response {
    if let Some(token) = cookie(&headers, "helix_session") {
        let _ = auth::delete_session(&state.pool, &token).await;
    }
    (
        [(header::SET_COOKIE, clear_cookie())],
        Json(json!({ "ok": true })),
    )
        .into_response()
}

async fn me(CurrentUser(user): CurrentUser) -> Json<Value> {
    Json(json!({ "id": user.id, "username": user.username }))
}

async fn config_info(State(state): State<AppState>) -> Json<Value> {    Json(json!({
        "base_url": state.cfg.server.base_url,
        "calendar_url": format!("{}/cal/{}/helix.ics", state.cfg.server.base_url.trim_end_matches('/'), state.cfg.calendar.token),
        "timezone": state.cfg.calendar.timezone,
        "ntfy_configured": !state.cfg.notifications.ntfy_topic.is_empty(),
        "sync_interval_hours": state.cfg.sync.interval_hours,
    }))
}

async fn readiness_report(
    State(state): State<AppState>,
) -> Result<Json<helix_core::readiness::Readiness>, AppError> {
    Ok(Json(
        helix_core::readiness::check(&state.cfg, &state.pool).await,
    ))
}

async fn dashboard(State(state): State<AppState>) -> Result<Json<Dashboard>, AppError> {
    let now = Utc::now().to_rfc3339();
    let totals: Totals = sqlx::query_as(
        "SELECT
           (SELECT count(*) FROM items) AS items,
           (SELECT count(*) FROM items WHERE status = 'new') AS unread,
           (SELECT count(*) FROM documents) AS documents,
           (SELECT count(*) FROM notes) AS notes,
           (SELECT count(*) FROM events WHERE start_at >= ?) AS events_upcoming,
           (SELECT count(*) FROM tasks WHERE status IN ('open', 'late')) AS tasks_open,
           (SELECT count(*) FROM tasks WHERE status IN ('open', 'late') AND due_at IS NOT NULL AND julianday(due_at) < julianday(?)) AS tasks_overdue",
    )
    .bind(&now)
    .bind(&now)
    .fetch_one(&state.pool)
    .await?;

    let by_category: Vec<CountRow> = sqlx::query_as(
        "SELECT coalesce(category, 'À trier') AS key, count(*) AS count
         FROM items GROUP BY 1 ORDER BY count DESC",
    )
    .fetch_all(&state.pool)
    .await?;

    let by_source: Vec<CountRow> = sqlx::query_as(
        "SELECT s.name AS key, count(i.id) AS count
         FROM sources s LEFT JOIN items i ON i.source_id = s.id
         GROUP BY s.id ORDER BY count DESC",
    )
    .fetch_all(&state.pool)
    .await?;

    let by_kind: Vec<CountRow> = sqlx::query_as(
        "SELECT kind AS key, count(*) AS count FROM items GROUP BY kind ORDER BY count DESC",
    )
    .fetch_all(&state.pool)
    .await?;

    let since = (Utc::now() - Duration::days(30)).to_rfc3339();
    let per_day: Vec<DayRow> = sqlx::query_as(
        "SELECT substr(created_at, 1, 10) AS day, count(*) AS count
         FROM items WHERE created_at >= ? GROUP BY 1 ORDER BY 1",
    )
    .bind(since)
    .fetch_all(&state.pool)
    .await?;

    let upcoming: Vec<Item> = sqlx::query_as(
        "SELECT * FROM items WHERE due_at IS NOT NULL AND due_at >= ? AND status != 'done'
         ORDER BY due_at LIMIT 8",
    )
    .bind(&now)
    .fetch_all(&state.pool)
    .await?;

    let overdue: Vec<Item> = sqlx::query_as(
        "SELECT * FROM items WHERE due_at IS NOT NULL AND due_at < ? AND status != 'done'
         ORDER BY due_at LIMIT 8",
    )
    .bind(&now)
    .fetch_all(&state.pool)
    .await?;

    let recent: Vec<Item> = sqlx::query_as("SELECT * FROM items ORDER BY fetched_at DESC LIMIT 10")
        .fetch_all(&state.pool)
        .await?;

    let last_runs: Vec<SyncRun> =
        sqlx::query_as("SELECT * FROM sync_runs ORDER BY id DESC LIMIT 5")
            .fetch_all(&state.pool)
            .await?;

    Ok(Json(Dashboard {
        totals,
        by_category,
        by_source,
        by_kind,
        per_day,
        upcoming,
        overdue,
        recent,
        last_runs,
    }))
}

#[derive(Deserialize)]
struct StatsQuery {
    days: Option<i64>,
}

#[derive(Serialize)]
struct Stats {
    days: i64,
    totals: Totals,
    by_category: Vec<CountRow>,
    by_source: Vec<CountRow>,
    by_kind: Vec<CountRow>,
    per_day: Vec<DayRow>,
    top_authors: Vec<CountRow>,
}

async fn stats(State(state): State<AppState>, Query(q): Query<StatsQuery>) -> Result<Json<Stats>, AppError> {
    let days = q.days.unwrap_or(30).clamp(1, 365);
    let now = Utc::now().to_rfc3339();
    let since = (Utc::now() - Duration::days(days)).to_rfc3339();
    let totals: Totals = sqlx::query_as(
        "SELECT
           (SELECT count(*) FROM items) AS items,
           (SELECT count(*) FROM items WHERE status = 'new') AS unread,
           (SELECT count(*) FROM documents) AS documents,
           (SELECT count(*) FROM notes) AS notes,
           (SELECT count(*) FROM events WHERE start_at >= ?) AS events_upcoming,
           (SELECT count(*) FROM tasks WHERE status IN ('open', 'late')) AS tasks_open,
           (SELECT count(*) FROM tasks WHERE status IN ('open', 'late') AND due_at IS NOT NULL AND julianday(due_at) < julianday(?)) AS tasks_overdue",
    )
    .bind(&now)
    .bind(&now)
    .fetch_one(&state.pool)
    .await?;

    let by_category: Vec<CountRow> = sqlx::query_as(
        "SELECT coalesce(category, 'À trier') AS key, count(*) AS count
         FROM items WHERE created_at >= ? GROUP BY 1 ORDER BY count DESC",
    )
    .bind(&since)
    .fetch_all(&state.pool)
    .await?;

    let by_source: Vec<CountRow> = sqlx::query_as(
        "SELECT s.name AS key, count(i.id) AS count FROM sources s
         LEFT JOIN items i ON i.source_id = s.id AND i.created_at >= ?
         GROUP BY s.id ORDER BY count DESC",
    )
    .bind(&since)
    .fetch_all(&state.pool)
    .await?;

    let by_kind: Vec<CountRow> = sqlx::query_as(
        "SELECT kind AS key, count(*) AS count FROM items WHERE created_at >= ?
         GROUP BY kind ORDER BY count DESC",
    )
    .bind(&since)
    .fetch_all(&state.pool)
    .await?;

    let per_day: Vec<DayRow> = sqlx::query_as(
        "SELECT substr(created_at, 1, 10) AS day, count(*) AS count FROM items
         WHERE created_at >= ? GROUP BY 1 ORDER BY 1",
    )
    .bind(&since)
    .fetch_all(&state.pool)
    .await?;

    let top_authors: Vec<CountRow> = sqlx::query_as(
        "SELECT coalesce(author, 'inconnu') AS key, count(*) AS count FROM items
         WHERE created_at >= ? GROUP BY 1 ORDER BY count DESC LIMIT 10",
    )
    .bind(&since)
    .fetch_all(&state.pool)
    .await?;

    Ok(Json(Stats { days, totals, by_category, by_source, by_kind, per_day, top_authors }))
}

#[derive(Deserialize)]
struct ItemQuery {
    q: Option<String>,
    category: Option<String>,
    kind: Option<String>,
    status: Option<String>,
    limit: Option<i64>,
    offset: Option<i64>,
}

async fn list_items(
    State(state): State<AppState>,
    Query(q): Query<ItemQuery>,
) -> Result<Json<Vec<Item>>, AppError> {
    let limit = q.limit.unwrap_or(50).clamp(1, 500);
    let offset = q.offset.unwrap_or(0).max(0);
    let search = q.q.as_ref().map(|s| format!("\"{}\"", s.replace('"', "\"\"")));
    let rows: Vec<Item> = sqlx::query_as(
        "SELECT * FROM items i
         WHERE (? IS NULL OR i.category = ?)
           AND (? IS NULL OR i.kind = ?)
           AND (? IS NULL OR i.status = ?)
           AND (? IS NULL OR i.id IN (SELECT rowid FROM items_fts WHERE items_fts MATCH ?))
         ORDER BY i.fetched_at DESC LIMIT ? OFFSET ?",
    )
    .bind(&q.category)
    .bind(&q.category)
    .bind(&q.kind)
    .bind(&q.kind)
    .bind(&q.status)
    .bind(&q.status)
    .bind(&search)
    .bind(&search)
    .bind(limit)
    .bind(offset)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

async fn get_item(State(state): State<AppState>, Path(id): Path<i64>) -> Result<Json<Value>, AppError> {
    let item: Item = sqlx::query_as("SELECT * FROM items WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(AppError::not_found)?;
    let documents: Vec<Document> =
        sqlx::query_as("SELECT * FROM documents WHERE item_id = ? ORDER BY id")
            .bind(id)
            .fetch_all(&state.pool)
            .await?;
    let notes: Vec<Note> = sqlx::query_as("SELECT * FROM notes WHERE item_id = ? ORDER BY id DESC")
        .bind(id)
        .fetch_all(&state.pool)
        .await?;
    let events: Vec<Event> = sqlx::query_as("SELECT * FROM events WHERE item_id = ? ORDER BY start_at")
        .bind(id)
        .fetch_all(&state.pool)
        .await?;
    let tasks: Vec<Task> = sqlx::query_as("SELECT * FROM tasks WHERE item_id = ? ORDER BY id")
        .bind(id)
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(json!({
        "item": item, "documents": documents, "notes": notes, "events": events, "tasks": tasks
    })))
}

#[derive(Deserialize)]
struct ItemPatch {
    status: Option<String>,
    priority: Option<i64>,
    category: Option<String>,
}

async fn patch_item(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(p): Json<ItemPatch>,
) -> Result<Json<Value>, AppError> {
    sqlx::query(
        "UPDATE items SET status = coalesce(?, status), priority = coalesce(?, priority),
         category = coalesce(?, category), updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now')
         WHERE id = ?",
    )
    .bind(&p.status)
    .bind(p.priority)
    .bind(&p.category)
    .bind(id)
    .execute(&state.pool)
    .await?;
    let _ = state.tx.send("refresh".into());
    Ok(Json(json!({ "ok": true })))
}

#[derive(Deserialize)]
struct RangeQuery {
    from: Option<String>,
    to: Option<String>,
}

async fn list_events(
    State(state): State<AppState>,
    Query(q): Query<RangeQuery>,
) -> Result<Json<Vec<Event>>, AppError> {
    let from = q.from.unwrap_or_else(|| (Utc::now() - Duration::days(30)).to_rfc3339());
    let to = q.to.unwrap_or_else(|| (Utc::now() + Duration::days(120)).to_rfc3339());
    let rows: Vec<Event> = sqlx::query_as(
        "SELECT * FROM events WHERE start_at >= ? AND start_at <= ? ORDER BY start_at",
    )
    .bind(from)
    .bind(to)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct TaskListQuery {
    view: Option<String>,
}

async fn list_tasks(
    State(state): State<AppState>,
    Query(q): Query<TaskListQuery>,
) -> Result<Json<Vec<Task>>, AppError> {
    let filter = match q.view.as_deref().unwrap_or("active") {
        "active" => "status IN ('open', 'late')",
        "review" => {
            "status = 'open' AND due_at IS NOT NULL AND julianday(due_at) < julianday('now')"
        }
        "late" => "status = 'late'",
        "done" => "status = 'done'",
        "dismissed" => "status = 'dismissed'",
        "history" => "status IN ('done', 'dismissed')",
        "all" => "1 = 1",
        _ => return Err(AppError::bad("filtre de tâches invalide")),
    };
    let sql = format!(
        "SELECT * FROM tasks WHERE {filter}
         ORDER BY CASE WHEN due_at IS NULL THEN 1 ELSE 0 END, julianday(due_at), id
         LIMIT 300"
    );
    let rows: Vec<Task> = sqlx::query_as(&sql).fetch_all(&state.pool).await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct TaskCreate {
    title: String,
    due_at: Option<String>,
    item_id: Option<i64>,
    category: Option<String>,
    priority: Option<i64>,
}

async fn create_task(
    State(state): State<AppState>,
    Json(req): Json<TaskCreate>,
) -> Result<Response, AppError> {
    let title = req.title.trim();
    if title.is_empty() || title.chars().count() > 240 {
        return Err(AppError::bad("le titre doit contenir de 1 à 240 caractères"));
    }
    let priority = req.priority.unwrap_or(0);
    if !(0..=5).contains(&priority) {
        return Err(AppError::bad("la priorité doit être comprise entre 0 et 5"));
    }
    let due_at = req.due_at.as_deref().map(parse_task_due).transpose()?;
    let category = req.category.as_deref().map(str::trim).filter(|s| !s.is_empty());

    if let Some(item_id) = req.item_id {
        let exists: Option<(i64,)> =
            sqlx::query_as("SELECT id FROM items WHERE id = ?")
                .bind(item_id)
                .fetch_optional(&state.pool)
                .await?;
        if exists.is_none() {
            return Err(AppError::not_found());
        }
        let existing: Option<(i64,)> =
            sqlx::query_as("SELECT id FROM tasks WHERE item_id = ? LIMIT 1")
                .bind(item_id)
                .fetch_optional(&state.pool)
                .await?;
        if existing.is_some() {
            return Err(AppError::bad("cet élément possède déjà une tâche"));
        }
    }

    let id = sqlx::query(
        "INSERT INTO tasks
         (item_id, title, due_at, priority, category, status, managed_by_source)
         VALUES (?, ?, ?, ?, ?, 'open', 0)",
    )
    .bind(req.item_id)
    .bind(title)
    .bind(due_at)
    .bind(priority)
    .bind(category)
    .execute(&state.pool)
    .await?
    .last_insert_rowid();

    let task: Task = sqlx::query_as("SELECT * FROM tasks WHERE id = ?")
        .bind(id)
        .fetch_one(&state.pool)
        .await?;
    let _ = state.tx.send("refresh".into());
    Ok((StatusCode::CREATED, Json(task)).into_response())
}

#[derive(Deserialize)]
struct TaskPatch {
    title: Option<String>,
    due_at: Option<Option<String>>,
    category: Option<Option<String>>,
    priority: Option<i64>,
}

async fn update_task(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(p): Json<TaskPatch>,
) -> Result<Json<Task>, AppError> {
    let current: Task = sqlx::query_as("SELECT * FROM tasks WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(AppError::not_found)?;
    if !matches!(current.status.as_str(), "open" | "late") {
        return Err(AppError::bad("seules les tâches actives peuvent être modifiées"));
    }

    let title = p.title.map(|value| {
        let value = value.trim().to_string();
        value
    });
    if title.as_ref().is_some_and(|s| s.is_empty() || s.chars().count() > 240) {
        return Err(AppError::bad("le titre doit contenir de 1 à 240 caractères"));
    }
    if p.priority.is_some_and(|n| !(0..=5).contains(&n)) {
        return Err(AppError::bad("la priorité doit être comprise entre 0 et 5"));
    }
    let due_changed = p.due_at.is_some();
    let due_at = p
        .due_at
        .flatten()
        .as_deref()
        .map(parse_task_due)
        .transpose()?;
    let category_changed = p.category.is_some();
    let category = p.category.flatten();
    let user_edited = title.is_some()
        || due_changed
        || category_changed
        || p.priority.is_some();

    sqlx::query(
        "UPDATE tasks SET
           title = coalesce(?, title),
           due_at = CASE WHEN ? THEN ? ELSE due_at END,
           category = CASE WHEN ? THEN ? ELSE category END,
           priority = coalesce(?, priority),
           status = CASE WHEN ? THEN 'open' ELSE status END,
           done_at = CASE WHEN ? THEN NULL ELSE done_at END,
           managed_by_source = CASE WHEN ? THEN 0 ELSE managed_by_source END
         WHERE id = ?",
    )
    .bind(title)
    .bind(due_changed)
    .bind(due_at)
    .bind(category_changed)
    .bind(category)
    .bind(p.priority)
    .bind(due_changed)
    .bind(due_changed)
    .bind(user_edited)
    .bind(id)
    .execute(&state.pool)
    .await?;
    if due_changed {
        cancel_pending_task_reminders(&state.pool, id).await?;
    }

    let task: Task = sqlx::query_as("SELECT * FROM tasks WHERE id = ?")
        .bind(id)
        .fetch_one(&state.pool)
        .await?;
    let _ = state.tx.send("refresh".into());
    Ok(Json(task))
}

#[derive(Deserialize)]
struct TaskActionRequest {
    action: String,
    due_at: Option<String>,
}

async fn task_action(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<TaskActionRequest>,
) -> Result<Json<Task>, AppError> {
    let current: Task = sqlx::query_as("SELECT * FROM tasks WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(AppError::not_found)?;

    match req.action.as_str() {
        "complete" => {
            if current.status != "done" {
                require_active_task(&current)?;
                sqlx::query(
                    "UPDATE tasks SET status = 'done',
                     done_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
                )
                .bind(id)
                .execute(&state.pool)
                .await?;
                cancel_pending_task_reminders(&state.pool, id).await?;
            }
        }
        "keep_overdue" => {
            if current.status != "late" {
                require_active_task(&current)?;
                if !task_is_overdue(current.due_at.as_deref()) {
                    return Err(AppError::bad("cette tâche n'est pas encore en retard"));
                }
                sqlx::query("UPDATE tasks SET status = 'late' WHERE id = ?")
                    .bind(id)
                    .execute(&state.pool)
                    .await?;
                cancel_pending_task_reminders(&state.pool, id).await?;
            }
        }
        "reschedule" => {
            require_active_task(&current)?;
            let raw = req
                .due_at
                .as_deref()
                .ok_or_else(|| AppError::bad("choisis une nouvelle échéance"))?;
            let due_at = parse_task_due(raw)?;
            let due = DateTime::parse_from_rfc3339(&due_at)
                .map_err(|_| AppError::bad("date invalide"))?
                .with_timezone(&Utc);
            if due <= Utc::now() {
                return Err(AppError::bad("la nouvelle échéance doit être dans le futur"));
            }
            sqlx::query(
                "UPDATE tasks SET due_at = ?, status = 'open', done_at = NULL,
                 managed_by_source = 0 WHERE id = ?",
            )
            .bind(due_at)
            .bind(id)
            .execute(&state.pool)
            .await?;
            cancel_pending_task_reminders(&state.pool, id).await?;
        }
        "dismiss" => {
            if current.status != "dismissed" {
                require_active_task(&current)?;
                sqlx::query("UPDATE tasks SET status = 'dismissed' WHERE id = ?")
                    .bind(id)
                    .execute(&state.pool)
                    .await?;
                cancel_pending_task_reminders(&state.pool, id).await?;
            }
        }
        _ => return Err(AppError::bad("action de tâche invalide")),
    }

    let task: Task = sqlx::query_as("SELECT * FROM tasks WHERE id = ?")
        .bind(id)
        .fetch_one(&state.pool)
        .await?;
    let _ = state.tx.send("refresh".into());
    Ok(Json(task))
}

fn require_active_task(task: &Task) -> Result<(), AppError> {
    if matches!(task.status.as_str(), "open" | "late") {
        Ok(())
    } else {
        Err(AppError::bad("cette tâche n'est plus active"))
    }
}

fn parse_task_due(raw: &str) -> Result<String, AppError> {
    let date = DateTime::parse_from_rfc3339(raw)
        .map_err(|_| AppError::bad("date invalide : utilise une date ISO avec fuseau"))?;
    Ok(date
        .with_timezone(&Utc)
        .to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
}

fn task_is_overdue(due_at: Option<&str>) -> bool {
    due_at
        .and_then(|value| DateTime::parse_from_rfc3339(value).ok())
        .is_some_and(|due| due.with_timezone(&Utc) < Utc::now())
}

async fn cancel_pending_task_reminders(
    pool: &SqlitePool,
    task_id: i64,
) -> Result<(), sqlx::Error> {
    sqlx::query(
        "DELETE FROM notifications WHERE status = 'pending' AND dedupe_key LIKE ?",
    )
    .bind(format!("task:{task_id}:%"))
    .execute(pool)
    .await?;
    Ok(())
}

async fn list_documents(State(state): State<AppState>) -> Result<Json<Vec<Document>>, AppError> {
    let rows: Vec<Document> =
        sqlx::query_as("SELECT * FROM documents ORDER BY created_at DESC LIMIT 300")
            .fetch_all(&state.pool)
            .await?;
    Ok(Json(rows))
}

async fn document_file(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Response, AppError> {
    let doc: Document = sqlx::query_as("SELECT * FROM documents WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(AppError::not_found)?;
    let path = state.cfg.paths.data_dir.join(&doc.path);
    let bytes = tokio::fs::read(&path)
        .await
        .with_context(|| format!("reading {}", path.display()))
        .map_err(AppError::internal)?;
    let mime = doc.mime.unwrap_or_else(|| "application/octet-stream".into());
    Response::builder()
        .header(header::CONTENT_TYPE, mime)
        .header(
            header::CONTENT_DISPOSITION,
            format!("inline; filename=\"{}\"", doc.title.replace('"', "")),
        )
        .body(Body::from(bytes))
        .map_err(AppError::internal)
}

async fn list_notes(State(state): State<AppState>) -> Result<Json<Vec<Note>>, AppError> {
    let rows: Vec<Note> = sqlx::query_as("SELECT * FROM notes ORDER BY updated_at DESC LIMIT 300")
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct NoteReq {
    title: String,
    #[serde(default)]
    body_md: String,
    item_id: Option<i64>,
    document_id: Option<i64>,
}

async fn create_note(
    State(state): State<AppState>,
    Json(req): Json<NoteReq>,
) -> Result<Json<Note>, AppError> {
    let id = sqlx::query(
        "INSERT INTO notes (item_id, document_id, title, body_md) VALUES (?, ?, ?, ?)",
    )
    .bind(req.item_id)
    .bind(req.document_id)
    .bind(&req.title)
    .bind(&req.body_md)
    .execute(&state.pool)
    .await?
    .last_insert_rowid();
    let note: Note = sqlx::query_as("SELECT * FROM notes WHERE id = ?")
        .bind(id)
        .fetch_one(&state.pool)
        .await?;
    let _ = state.tx.send("refresh".into());
    Ok(Json(note))
}

#[derive(Deserialize)]
struct NotePatch {
    title: Option<String>,
    body_md: Option<String>,
}

async fn update_note(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(p): Json<NotePatch>,
) -> Result<Json<Note>, AppError> {
    sqlx::query(
        "UPDATE notes SET title = coalesce(?, title), body_md = coalesce(?, body_md),
         updated_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
    )
    .bind(&p.title)
    .bind(&p.body_md)
    .bind(id)
    .execute(&state.pool)
    .await?;
    let note: Note = sqlx::query_as("SELECT * FROM notes WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(AppError::not_found)?;
    let _ = state.tx.send("refresh".into());
    Ok(Json(note))
}

async fn delete_note(State(state): State<AppState>, Path(id): Path<i64>) -> Result<Json<Value>, AppError> {
    sqlx::query("DELETE FROM notes WHERE id = ?")
        .bind(id)
        .execute(&state.pool)
        .await?;
    let _ = state.tx.send("refresh".into());
    Ok(Json(json!({ "ok": true })))
}

async fn list_sources(State(state): State<AppState>) -> Result<Json<Vec<Source>>, AppError> {
    let rows: Vec<Source> = sqlx::query_as("SELECT * FROM sources ORDER BY id")
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(rows))
}

async fn sync_source(
    State(state): State<AppState>,
    Path(id): Path<i64>,
) -> Result<Json<Value>, AppError> {
    let source: Source = sqlx::query_as("SELECT * FROM sources WHERE id = ?")
        .bind(id)
        .fetch_optional(&state.pool)
        .await?
        .ok_or_else(AppError::not_found)?;
    let engine = state.engine.clone();
    tokio::spawn(async move {
        let _ = engine.sync_source(&source).await;
    });
    Ok(Json(json!({ "status": "started" })))
}

async fn list_categories(State(state): State<AppState>) -> Result<Json<Vec<Category>>, AppError> {
    let rows: Vec<Category> = sqlx::query_as("SELECT * FROM categories ORDER BY sort, name")
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(rows))
}

async fn list_notifications(State(state): State<AppState>) -> Result<Json<Vec<Notification>>, AppError> {
    let rows: Vec<Notification> =
        sqlx::query_as("SELECT * FROM notifications ORDER BY id DESC LIMIT 100")
            .fetch_all(&state.pool)
            .await?;
    Ok(Json(rows))
}

async fn test_notification(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let notice = Notice::new("Helix", "Test de notification")
        .priority(3)
        .tag("white_check_mark");
    state.notifier.send(&notice).await.map_err(AppError::internal)?;
    Ok(Json(json!({ "ok": true })))
}

async fn get_settings(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let rows: Vec<(String, String)> = sqlx::query_as("SELECT key, value FROM settings")
        .fetch_all(&state.pool)
        .await?;
    let mut map = serde_json::Map::new();
    for (k, v) in rows {
        let parsed: Value = serde_json::from_str(&v).unwrap_or(Value::String(v));
        map.insert(k, parsed);
    }
    Ok(Json(Value::Object(map)))
}

async fn put_settings(
    State(state): State<AppState>,
    Json(body): Json<serde_json::Map<String, Value>>,
) -> Result<Json<Value>, AppError> {
    for (k, v) in body {
        let text = serde_json::to_string(&v).unwrap_or_else(|_| "null".into());
        db::set_setting(&state.pool, &k, &text).await?;
    }
    Ok(Json(json!({ "ok": true })))
}

async fn stream(
    State(state): State<AppState>,
) -> Sse<impl futures::Stream<Item = Result<SseEvent, Infallible>>> {
    let rx = state.tx.subscribe();
    let stream = BroadcastStream::new(rx).filter_map(|msg| async move {
        match msg {
            Ok(m) => Some(Ok(SseEvent::default().event("refresh").data(m))),
            Err(_) => None,
        }
    });
    Sse::new(stream).keep_alive(KeepAlive::default())
}

async fn calendar_feed(
    State(state): State<AppState>,
    Path(token): Path<String>,
) -> Result<Response, AppError> {
    if token != state.cfg.calendar.token {
        return Err(AppError::not_found());
    }
    let rows: Vec<Event> = sqlx::query_as("SELECT * FROM events ORDER BY start_at")
        .fetch_all(&state.pool)
        .await?;
    let mut events = Vec::new();
    for e in rows {
        let Ok(start) = DateTime::parse_from_rfc3339(&e.start_at) else {
            continue;
        };
        let end = e
            .end_at
            .as_deref()
            .and_then(|s| DateTime::parse_from_rfc3339(s).ok());
        events.push(helix_core::ics::IcsEvent {
            uid: e.uid,
            title: e.title,
            description: None,
            location: e.location,
            start: start.with_timezone(&Utc),
            end: end.map(|d| d.with_timezone(&Utc)),
            all_day: e.all_day != 0,
            rrule: e.rrule,
        });
    }
    let body = helix_core::ics::calendar("Helix", &events);
    Ok((
        [(header::CONTENT_TYPE, "text/calendar; charset=utf-8")],
        body,
    )
        .into_response())
}

pub async fn build_state(cfg: Config) -> anyhow::Result<AppState> {
    let cfg = Arc::new(cfg);
    let pool = db::connect(&cfg).await?;
    let (tx, _) = broadcast::channel(128);
    let notifier = Notifier::new(cfg.notifications.clone());
    let engine = Arc::new(Engine::new(
        cfg.clone(),
        pool.clone(),
        notifier.clone(),
        tx.clone(),
    ));
    Ok(AppState { cfg, pool, tx, notifier, engine })
}

#[allow(dead_code)]
async fn annotations_for(pool: &SqlitePool, doc: i64) -> Result<Vec<Annotation>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM annotations WHERE document_id = ? ORDER BY page, id")
        .bind(doc)
        .fetch_all(pool)
        .await
}
