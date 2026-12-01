mod enrichment;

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
use helix_core::config::NotificationSettingsPatch;
use helix_core::db;
use helix_core::notifications;
use helix_core::models::{
    Annotation, Category, CountRow, Dashboard, DayRow, Document, Event, Item, Note, Notification,
    Source, SyncRun, Task, Totals, User,
};
use helix_ingest::manage::{self, SourceError, SourceView};
use helix_ingest::Engine;
use helix_notify::Notifier;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use sqlx::SqlitePool;
use std::convert::Infallible;
use std::sync::{Arc, Mutex};
use tokio::sync::{broadcast, watch};
use tokio_stream::wrappers::BroadcastStream;
use tower_http::trace::TraceLayer;

#[derive(Clone)]
pub struct AppState {
    pub cfg: Arc<Config>,
    pub pool: SqlitePool,
    pub tx: broadcast::Sender<String>,
    pub notifier: Notifier,
    pub engine: Arc<Engine>,
    /// Limits the public `POST /api/notifications/action` route.
    pub action_limiter: Arc<RateLimiter>,
    /// Set to true on shutdown. SSE streams end on it, so graceful shutdown
    /// does not wait for open `/api/stream` connections (they never end).
    pub shutdown: Arc<watch::Sender<bool>>,
    pub enrichment: Arc<enrichment::Enrichment>,
}

impl AppState {
    /// End every open SSE stream. Call it when the shutdown signal arrives,
    /// before (or while) axum's graceful shutdown waits for connections.
    pub fn begin_shutdown(&self) {
        self.shutdown.send_replace(true);
    }
}

/// Small in-memory fixed-window limiter (no extra dependency). It is global,
/// not per IP: behind `tailscale serve` or Caddy every request comes from
/// 127.0.0.1, so a per-IP limit would need trusted proxy headers.
pub struct RateLimiter {
    max: u32,
    window: std::time::Duration,
    state: Mutex<(std::time::Instant, u32)>,
}

impl RateLimiter {
    pub fn new(max: u32, window: std::time::Duration) -> Self {
        Self { max, window, state: Mutex::new((std::time::Instant::now(), 0)) }
    }

    /// Count one request; false once `max` requests were seen in the window.
    pub fn allow(&self) -> bool {
        let Ok(mut s) = self.state.lock() else {
            return false;
        };
        let now = std::time::Instant::now();
        if now.duration_since(s.0) >= self.window {
            *s = (now, 0);
        }
        if s.1 >= self.max {
            return false;
        }
        s.1 += 1;
        true
    }
}

/// Requests per minute accepted on the public action route.
const ACTION_RATE_PER_MINUTE: u32 = 30;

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
    pub fn bad_gateway(msg: impl Into<String>) -> Self {
        Self { status: StatusCode::BAD_GATEWAY, message: msg.into() }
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
        // Token-authenticated like the ICS feed: single-use ntfy buttons.
        .route("/api/notifications/action", post(notification_action))
        .route("/cal/{token}/helix.ics", get(calendar_feed));

    let protected = Router::new()
        .route("/api/me", get(me))
        .route("/api/logout", post(logout))
        .route("/api/config", get(config_info))
        .route("/api/config/ntfy", post(save_ntfy_topic))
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
        .route("/api/sources", get(list_sources).post(create_source))
        .route("/api/sources/folders", get(source_folders))
        .route("/api/sources/{id}", patch(update_source).delete(delete_source))
        .route("/api/sources/{id}/sync", post(sync_source))
        .route("/api/sync", post(sync_all_sources))
        .route("/api/categories", get(list_categories))
        .route("/api/notifications", get(list_notifications))
        .route("/api/notifications/test", post(test_notification))
        .route(
            "/api/notifications/settings",
            get(get_notification_settings).put(put_notification_settings),
        )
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
        "ntfy_configured": state.notifier.ntfy_configured(),
        "sync_interval_minutes": db::effective_sync_interval(&state.pool, &state.cfg.sync).await,
    }))
}

/// Auto-setup of ntfy: the Settings page calls this to generate a
/// `helix-<hex>` topic when none is configured, then saves it to the config
/// file so the server sends push notifications on the next start.
async fn save_ntfy_topic(
    State(_state): State<AppState>,
    Json(body): Json<Value>,
) -> Result<Json<Value>, AppError> {
    let requested = body
        .get("topic")
        .and_then(Value::as_str)
        .map(str::trim)
        .filter(|topic| !topic.is_empty())
        .map(str::to_owned);

    let path = Config::config_path();
    let mut file_cfg = std::fs::read_to_string(&path)
        .ok()
        .and_then(|text| toml::from_str::<Config>(&text).ok())
        .unwrap_or_default();
    // Keep the existing topic when there is one so re-runs are idempotent;
    // otherwise generate a long, unpredictable one (like `helix connect`).
    let topic = requested.unwrap_or_else(|| {
        let existing = file_cfg.notifications.ntfy_topic.trim().to_owned();
        if existing.is_empty() {
            format!("helix-{}", helix_core::config::random_hex(12))
        } else {
            existing
        }
    });
    file_cfg.notifications.ntfy_topic = topic.clone();
    file_cfg.save(&path).map_err(AppError::internal)?;

    let mut ntfy_url = file_cfg.notifications.ntfy_url.trim().trim_end_matches('/').to_string();
    if ntfy_url.is_empty() {
        ntfy_url = "https://ntfy.sh".into();
        file_cfg.notifications.ntfy_url = ntfy_url.clone();
        file_cfg.save(&path).map_err(AppError::internal)?;
    }
    Ok(Json(json!({
        "topic": topic,
        "ntfy_url": ntfy_url,
        "url": format!("{}/{}", ntfy_url, topic),
        "configured": true,
    })))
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
           (SELECT count(*) FROM tasks WHERE status IN ('open', 'late')
             AND due_at IS NOT NULL AND julianday(due_at) < julianday(?)
             AND (remind_at IS NULL OR julianday(remind_at) <= julianday(?))) AS tasks_overdue",
    )
    .bind(&now)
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
           (SELECT count(*) FROM tasks WHERE status IN ('open', 'late')
             AND due_at IS NOT NULL AND julianday(due_at) < julianday(?)
             AND (remind_at IS NULL OR julianday(remind_at) <= julianday(?))) AS tasks_overdue",
    )
    .bind(&now)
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
    let tasks: Vec<Task> = sqlx::query_as(&format!("{TASK_SELECT} WHERE item_id = ? ORDER BY id"))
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
) -> Result<Json<Vec<Value>>, AppError> {
    let from = q.from.unwrap_or_else(|| (Utc::now() - Duration::days(30)).to_rfc3339());
    let to = q.to.unwrap_or_else(|| (Utc::now() + Duration::days(120)).to_rfc3339());
    let rows: Vec<Event> = sqlx::query_as(
        "SELECT id, item_id, uid, title, start_at, end_at, all_day, location, rrule, category, labels,
         created_at,
         coalesce(description, (SELECT body_md FROM items WHERE items.id = events.item_id)) AS description
         FROM events WHERE start_at >= ? AND start_at <= ? ORDER BY start_at",
    )
    .bind(from)
    .bind(to)
    .fetch_all(&state.pool)
    .await?;
    let library = state.enrichment.library();
    let events = rows
        .into_iter()
        .map(|event| {
            let extra = library.event(&event.title, event.description.as_deref());
            let mut value = serde_json::to_value(&event).unwrap_or_else(|_| json!({}));
            if let Value::Object(map) = &mut value {
                map.insert("note_title".into(), json!(extra.note_title));
                map.insert("note_excerpt".into(), json!(extra.note_excerpt));
                map.insert("module".into(), json!(extra.module));
                map.insert("module_label".into(), json!(extra.module_label));
            }
            value
        })
        .collect();
    Ok(Json(events))
}

#[derive(Deserialize)]
struct TaskListQuery {
    view: Option<String>,
}

/// Task columns with the description fallback: NULL means "not set" (show the
/// linked item's body), '' means "cleared by the user" (show nothing).
/// Explicit list so `description` is not doubled.
const TASK_SELECT: &str = "SELECT id, item_id, title, due_at, remind_at, done_at, priority,
    category, labels, status, created_at, managed_by_source,
    CASE WHEN tasks.description IS NULL
         THEN (SELECT body_md FROM items WHERE items.id = tasks.item_id)
         ELSE NULLIF(tasks.description, '') END AS description
    FROM tasks";

const DESCRIPTION_MAX: usize = 4000;

/// Trims a description; blank means "no description".
fn clean_description(raw: Option<&str>) -> Result<Option<String>, AppError> {
    match raw.map(str::trim).filter(|s| !s.is_empty()) {
        Some(s) if s.chars().count() > DESCRIPTION_MAX => {
            Err(AppError::bad("la description ne peut pas dépasser 4000 caractères"))
        }
        other => Ok(other.map(str::to_string)),
    }
}

async fn list_tasks(
    State(state): State<AppState>,
    Query(q): Query<TaskListQuery>,
) -> Result<Json<Vec<Task>>, AppError> {
    let filter = match q.view.as_deref().unwrap_or("active") {
        "active" => {
            "status IN ('open', 'late') AND (remind_at IS NULL OR julianday(remind_at) <= julianday('now'))"
        }
        "review" => {
            "status = 'open' AND due_at IS NOT NULL AND julianday(due_at) < julianday('now')
             AND (remind_at IS NULL OR julianday(remind_at) <= julianday('now'))"
        }
        "late" => {
            "status = 'late' AND (remind_at IS NULL OR julianday(remind_at) <= julianday('now'))"
        }
        "reminders" => {
            "status IN ('open', 'late') AND remind_at IS NOT NULL AND julianday(remind_at) > julianday('now')"
        }
        "done" => "status = 'done'",
        "dismissed" => "status = 'dismissed'",
        "history" => "status IN ('done', 'dismissed')",
        "all" => "1 = 1",
        _ => return Err(AppError::bad("filtre de tâches invalide")),
    };
    // A due date that has passed moves the task out of the "À décider" queue:
    // overdue tasks become "late" ("En retard · conservées") so the review
    // view stays clear while the task stays visible and remindable.
    sqlx::query(
        "UPDATE tasks SET status = 'late'
         WHERE status = 'open' AND due_at IS NOT NULL
           AND julianday(due_at) < julianday('now')",
    )
    .execute(&state.pool)
    .await?;
    let sql = format!(
        "{TASK_SELECT} WHERE {filter}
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
    description: Option<String>,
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
    let description = clean_description(req.description.as_deref())?;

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
         (item_id, title, due_at, priority, category, description, status, managed_by_source)
         VALUES (?, ?, ?, ?, ?, ?, 'open', 0)",
    )
    .bind(req.item_id)
    .bind(title)
    .bind(due_at)
    .bind(priority)
    .bind(category)
    .bind(description)
    .execute(&state.pool)
    .await?
    .last_insert_rowid();

    let task: Task = sqlx::query_as(&format!("{TASK_SELECT} WHERE id = ?"))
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
    // Plain Option<Option<_>> reads `null` as "absent"; this keeps it as "clear".
    #[serde(default, deserialize_with = "double_option")]
    description: Option<Option<String>>,
}

fn double_option<'de, D>(d: D) -> Result<Option<Option<String>>, D::Error>
where
    D: serde::Deserializer<'de>,
{
    Option::<String>::deserialize(d).map(Some)
}

async fn update_task(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(p): Json<TaskPatch>,
) -> Result<Json<Task>, AppError> {
    let current: Task = sqlx::query_as(&format!("{TASK_SELECT} WHERE id = ?"))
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
    // A description edit alone keeps the task managed by its source.
    let description_changed = p.description.is_some();
    // An explicit clear (null or blank) is stored as '' so the item body does not come back.
    let description = match p.description {
        Some(raw) => Some(clean_description(raw.as_deref())?.unwrap_or_default()),
        None => None,
    };
    let user_edited = title.is_some()
        || due_changed
        || category_changed
        || p.priority.is_some();

    sqlx::query(
        "UPDATE tasks SET
           title = coalesce(?, title),
           due_at = CASE WHEN ? THEN ? ELSE due_at END,
           category = CASE WHEN ? THEN ? ELSE category END,
           description = CASE WHEN ? THEN ? ELSE description END,
           priority = coalesce(?, priority),
           status = CASE WHEN ? THEN 'open' ELSE status END,
           done_at = CASE WHEN ? THEN NULL ELSE done_at END,
           remind_at = CASE WHEN ? THEN NULL ELSE remind_at END,
           managed_by_source = CASE WHEN ? THEN 0 ELSE managed_by_source END
         WHERE id = ?",
    )
    .bind(title)
    .bind(due_changed)
    .bind(due_at)
    .bind(category_changed)
    .bind(category)
    .bind(description_changed)
    .bind(description)
    .bind(p.priority)
    .bind(due_changed)
    .bind(due_changed)
    .bind(due_changed)
    .bind(user_edited)
    .bind(id)
    .execute(&state.pool)
    .await?;
    if due_changed {
        cancel_pending_task_reminders(&state.pool, id).await?;
    }

    let task: Task = sqlx::query_as(&format!("{TASK_SELECT} WHERE id = ?"))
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
    remind_at: Option<String>,
}

async fn task_action(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    Json(req): Json<TaskActionRequest>,
) -> Result<Json<Task>, AppError> {
    let current: Task = sqlx::query_as(&format!("{TASK_SELECT} WHERE id = ?"))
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
                sqlx::query("UPDATE tasks SET status = 'late', remind_at = NULL WHERE id = ?")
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
                 remind_at = NULL, managed_by_source = 0 WHERE id = ?",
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
                sqlx::query("UPDATE tasks SET status = 'dismissed', remind_at = NULL WHERE id = ?")
                    .bind(id)
                    .execute(&state.pool)
                    .await?;
                cancel_pending_task_reminders(&state.pool, id).await?;
            }
        }
        "snooze" => {
            require_active_task(&current)?;
            let raw = req
                .remind_at
                .as_deref()
                .ok_or_else(|| AppError::bad("choisis quand te le rappeler"))?;
            let remind_at = parse_task_due(raw)?;
            let remind = DateTime::parse_from_rfc3339(&remind_at)
                .map_err(|_| AppError::bad("date de rappel invalide"))?
                .with_timezone(&Utc);
            if remind <= Utc::now() {
                return Err(AppError::bad("le rappel doit être dans le futur"));
            }
            let next_status = if current.status == "open"
                && task_is_overdue(current.due_at.as_deref())
            {
                "late"
            } else {
                current.status.as_str()
            };
            sqlx::query("UPDATE tasks SET status = ?, remind_at = ? WHERE id = ?")
                .bind(next_status)
                .bind(remind_at)
                .bind(id)
                .execute(&state.pool)
                .await?;
            cancel_pending_task_reminders(&state.pool, id).await?;
        }
        "cancel_reminder" => {
            require_active_task(&current)?;
            sqlx::query("UPDATE tasks SET remind_at = NULL WHERE id = ?")
                .bind(id)
                .execute(&state.pool)
                .await?;
            cancel_pending_task_reminders(&state.pool, id).await?;
        }
        _ => return Err(AppError::bad("action de tâche invalide")),
    }

    let task: Task = sqlx::query_as(&format!("{TASK_SELECT} WHERE id = ?"))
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

async fn list_documents(State(state): State<AppState>) -> Result<Json<Vec<Value>>, AppError> {
    let rows: Vec<Document> =
        sqlx::query_as("SELECT * FROM documents ORDER BY created_at DESC LIMIT 300")
            .fetch_all(&state.pool)
            .await?;
    let library = state.enrichment.library();
    let documents = rows
        .into_iter()
        .map(|document| {
            let extra = library.document(&document.title, document.mime.as_deref());
            let mut value = serde_json::to_value(&document).unwrap_or_else(|_| json!({}));
            if let Value::Object(map) = &mut value {
                map.insert("description".into(), json!(extra.description));
                map.insert("module".into(), json!(extra.module));
                map.insert("module_label".into(), json!(extra.module_label));
                map.insert("related".into(), json!(extra.related));
            }
            value
        })
        .collect();
    Ok(Json(documents))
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

impl From<SourceError> for AppError {
    fn from(e: SourceError) -> Self {
        match e {
            SourceError::Invalid(m) => AppError::bad(m),
            SourceError::Duplicate(id) => AppError {
                status: StatusCode::CONFLICT,
                message: if id > 0 {
                    format!("cette source existe déjà (#{id})")
                } else {
                    "cette source existe déjà".into()
                },
            },
            SourceError::NotFound => AppError::not_found(),
            SourceError::Internal(e) => AppError::internal(e),
        }
    }
}

/// Longest time a web request waits for a sync before answering "running".
const SYNC_WAIT: std::time::Duration = std::time::Duration::from_secs(90);

fn outcome_json(o: &helix_ingest::SyncOutcome) -> Value {
    json!({
        "status": if o.error.is_some() { "error" } else { "ok" },
        "new": o.new,
        "updated": o.updated,
        "skipped": o.skipped,
        "failed": o.failed,
        "error": o.error.as_deref().map(helix_ingest::manage::mask_urls),
    })
}

fn sync_busy() -> AppError {
    AppError { status: StatusCode::CONFLICT, message: "une synchronisation est déjà en cours".into() }
}

/// Sync the given sources in a background task (so it finishes even if the
/// client goes away) and wait up to [`SYNC_WAIT`] for the summary.
async fn run_sync(state: &AppState, sources: Vec<Source>) -> Result<Option<Vec<(i64, String, Value)>>, AppError> {
    // Shared with the scheduler's sync_all: a web sync never overlaps it.
    let guard = state.engine.try_lock_sync().ok_or_else(sync_busy)?;
    let engine = state.engine.clone();
    let tx = state.tx.clone();
    let task = tokio::spawn(async move {
        let mut out = Vec::new();
        for source in sources {
            let outcome = engine.sync_source_locked(&guard, &source).await;
            out.push((source.id, source.name.clone(), outcome_json(&outcome)));
        }
        let _ = tx.send("refresh".into());
        out
    });
    match tokio::time::timeout(SYNC_WAIT, task).await {
        Ok(Ok(out)) => Ok(Some(out)),
        Ok(Err(e)) => Err(AppError::internal(e)),
        Err(_) => Ok(None),
    }
}

fn running_json() -> Value {
    json!({ "status": "running", "new": 0, "updated": 0, "skipped": 0, "failed": 0, "error": null })
}

async fn list_sources(State(state): State<AppState>) -> Result<Json<Vec<SourceView>>, AppError> {
    Ok(Json(manage::list_views(&state.pool).await?))
}

async fn source_folders(State(state): State<AppState>) -> Json<Value> {
    let roots = &state.cfg.sources.local_roots;
    Json(json!({
        "configured": !roots.is_empty(),
        "folders": manage::folder_choices(roots),
    }))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct CreateSourceReq {
    kind: String,
    name: String,
    #[serde(default)]
    url: Option<String>,
    #[serde(default)]
    path: Option<String>,
    #[serde(default)]
    category: Option<String>,
    /// Run a first sync right away (default true).
    #[serde(default)]
    sync: Option<bool>,
}

async fn create_source(
    State(state): State<AppState>,
    body: Result<Json<CreateSourceReq>, axum::extract::rejection::JsonRejection>,
) -> Result<(StatusCode, Json<Value>), AppError> {
    let Json(req) = body.map_err(|_| AppError::bad("requête invalide"))?;
    let id = match req.kind.as_str() {
        "ics" => {
            let url = req.url.as_deref().unwrap_or_default();
            manage::add_ics(
                &state.pool,
                &req.name,
                url,
                req.category.as_deref(),
                state.cfg.sources.allow_private_ics,
            )
            .await?
        }
        "local" => {
            let path = req.path.as_deref().unwrap_or_default();
            manage::add_local(
                &state.pool,
                &req.name,
                path,
                req.category.as_deref(),
                Some(&state.cfg.sources.local_roots),
            )
            .await?
        }
        _ => return Err(AppError::bad("type de source inconnu (ics ou local)")),
    };
    // Never log the URL: only id and kind.
    tracing::info!("source #{id} ({}) added from the web UI", req.kind);
    let _ = state.tx.send("refresh".into());

    let mut sync = Value::Null;
    if req.sync.unwrap_or(true) {
        let source: Source = sqlx::query_as("SELECT * FROM sources WHERE id = ?")
            .bind(id)
            .fetch_one(&state.pool)
            .await?;
        sync = match run_sync(&state, vec![source]).await {
            Ok(Some(mut out)) => out.pop().map(|r| r.2).unwrap_or(Value::Null),
            Ok(None) => running_json(),
            // Another sync is running: the source is saved, it will be
            // picked up by the next one. Any other failure is a real error.
            Err(e) if e.status == StatusCode::CONFLICT => json!({ "status": "queued" }),
            // The source is saved: report the failed first sync, don't 500.
            Err(e) => {
                tracing::error!("first sync of source #{id} failed: {}", e.message);
                json!({
                    "status": "error", "new": 0, "updated": 0, "skipped": 0, "failed": 0,
                    "error": "erreur interne pendant la première synchronisation",
                })
            }
        };
    }
    let view = manage::view(&state.pool, id).await?;
    Ok((StatusCode::CREATED, Json(json!({ "source": view, "sync": sync }))))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct UpdateSourceReq {
    #[serde(default)]
    name: Option<String>,
    /// `null` clears the category; absent leaves it unchanged.
    #[serde(default, with = "double_option")]
    category: Option<Option<String>>,
    #[serde(default)]
    enabled: Option<bool>,
}

mod double_option {
    use serde::{Deserialize, Deserializer};
    pub fn deserialize<'de, D: Deserializer<'de>>(d: D) -> Result<Option<Option<String>>, D::Error> {
        Ok(Some(Option::deserialize(d)?))
    }
}

async fn update_source(
    State(state): State<AppState>,
    Path(id): Path<i64>,
    body: Result<Json<UpdateSourceReq>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<SourceView>, AppError> {
    let Json(req) = body.map_err(|_| AppError::bad("requête invalide"))?;
    manage::update(
        &state.pool,
        id,
        req.name.as_deref(),
        req.category.as_ref().map(|c| c.as_deref()),
        req.enabled,
    )
    .await?;
    let _ = state.tx.send("refresh".into());
    Ok(Json(manage::view(&state.pool, id).await?))
}

async fn delete_source(State(state): State<AppState>, Path(id): Path<i64>) -> Result<Json<Value>, AppError> {
    let (name, items) = manage::remove(&state.pool, id).await?;
    tracing::info!("source #{id} removed from the web UI ({items} items)");
    let _ = state.tx.send("refresh".into());
    Ok(Json(json!({ "ok": true, "id": id, "name": name, "items_removed": items })))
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
    let sync = match run_sync(&state, vec![source]).await? {
        Some(mut out) => out.pop().map(|r| r.2).unwrap_or(Value::Null),
        None => running_json(),
    };
    Ok(Json(json!({ "source": manage::view(&state.pool, id).await?, "sync": sync })))
}

async fn sync_all_sources(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let sources: Vec<Source> = sqlx::query_as("SELECT * FROM sources WHERE enabled = 1 ORDER BY id")
        .fetch_all(&state.pool)
        .await?;
    let count = sources.len();
    let Some(out) = run_sync(&state, sources).await? else {
        return Ok(Json(json!({ "status": "running", "sources": count, "results": [] })));
    };
    let mut totals = json!({ "new": 0, "updated": 0, "skipped": 0, "failed": 0, "errors": 0 });
    for (_, _, r) in &out {
        for k in ["new", "updated", "skipped", "failed"] {
            totals[k] = json!(totals[k].as_i64().unwrap_or(0) + r[k].as_i64().unwrap_or(0));
        }
        if r["status"] == "error" {
            totals["errors"] = json!(totals["errors"].as_i64().unwrap_or(0) + 1);
        }
    }
    let results: Vec<Value> = out
        .into_iter()
        .map(|(id, name, sync)| json!({ "source_id": id, "name": name, "sync": sync }))
        .collect();
    Ok(Json(json!({ "status": "done", "sources": count, "results": results, "totals": totals })))
}

async fn list_categories(State(state): State<AppState>) -> Result<Json<Vec<Category>>, AppError> {
    let rows: Vec<Category> = sqlx::query_as("SELECT * FROM categories ORDER BY sort, name")
        .fetch_all(&state.pool)
        .await?;
    Ok(Json(rows))
}

#[derive(Deserialize)]
struct NotificationsQuery {
    limit: Option<i64>,
    status: Option<String>,
}

fn notification_json(n: Notification) -> Value {
    let tags: Vec<&str> = n
        .tags
        .as_deref()
        .unwrap_or("")
        .split(',')
        .map(str::trim)
        .filter(|t| !t.is_empty())
        .collect();
    json!({
        "id": n.id,
        "kind": n.kind,
        "task_id": n.task_id,
        "item_id": n.item_id,
        "title": n.title,
        "body": n.body,
        "priority": n.priority,
        "tags": tags,
        "click": n.click,
        "channel": n.channel,
        "status": n.status,
        "error": n.error,
        "attempts": n.attempts,
        "scheduled_at": n.scheduled_at,
        "sent_at": n.sent_at,
        "created_at": n.created_at,
    })
}

async fn list_notifications(
    State(state): State<AppState>,
    Query(q): Query<NotificationsQuery>,
) -> Result<Json<Vec<Value>>, AppError> {
    let limit = q.limit.unwrap_or(50).clamp(1, 200);
    let status = q.status.as_deref().unwrap_or("all");
    if !matches!(status, "all" | "pending" | "sending" | "sent" | "failed" | "skipped") {
        return Err(AppError::bad("statut inconnu (all, pending, sent, failed, skipped)"));
    }
    let rows: Vec<Notification> = sqlx::query_as(
        "SELECT * FROM notifications WHERE (? = 'all' OR status = ?)
         ORDER BY COALESCE(sent_at, created_at) DESC, id DESC LIMIT ?",
    )
    .bind(status)
    .bind(status)
    .bind(limit)
    .fetch_all(&state.pool)
    .await?;
    Ok(Json(rows.into_iter().map(notification_json).collect()))
}

async fn test_notification(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    let notice = helix_ingest::test_notice(&state.cfg.server.base_url);
    match helix_ingest::send_now(&state.pool, &state.notifier, "test", &notice).await {
        Ok((id, delivery)) => {
            let _ = state.tx.send("refresh".into());
            Ok(Json(json!({ "ok": true, "id": id, "channels": delivery.channels })))
        }
        Err(e) => {
            let _ = state.tx.send("refresh".into());
            tracing::warn!("test notification failed: {e}");
            Err(AppError::bad_gateway(format!("échec de l'envoi : {e}")))
        }
    }
}

async fn notification_settings_json(state: &AppState) -> Result<Value, AppError> {
    let (pending,): (i64,) =
        sqlx::query_as("SELECT count(*) FROM notifications WHERE status = 'pending'")
            .fetch_one(&state.pool)
            .await?;
    let (last_sent,): (Option<String>,) =
        sqlx::query_as("SELECT max(sent_at) FROM notifications WHERE status = 'sent'")
            .fetch_one(&state.pool)
            .await?;
    let cfg = state.notifier.config();
    Ok(json!({
        "settings": state.notifier.settings(),
        "status": {
            "ntfy_configured": state.notifier.ntfy_configured(),
            "ntfy_url": cfg.ntfy_url.trim_end_matches('/'),
            "ntfy_token_set": state.notifier.ntfy_token_set(),
            "timezone": state.notifier.timezone().name(),
            "quiet_now": state.notifier.quiet(),
            "pending": pending,
            "last_sent_at": last_sent,
        }
    }))
}

async fn get_notification_settings(State(state): State<AppState>) -> Result<Json<Value>, AppError> {
    Ok(Json(notification_settings_json(&state).await?))
}

async fn put_notification_settings(
    State(state): State<AppState>,
    body: Result<Json<NotificationSettingsPatch>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, AppError> {
    let Json(patch) = body.map_err(|_| AppError::bad("réglages invalides"))?;
    let next = state.notifier.settings().patched(patch).map_err(AppError::bad)?;
    notifications::save_settings(&state.pool, &next).await?;
    state.notifier.apply_settings(&next);
    let _ = state.tx.send("refresh".into());
    Ok(Json(notification_settings_json(&state).await?))
}

#[derive(Deserialize)]
struct ActionRequest {
    token: String,
}

/// Next due date for "Reporter d'un jour": one day later, keeping the time
/// of day, and always in the future.
///
/// "One day" is a calendar day in the notifier timezone, not 24 h: across a
/// DST change the local wall time (e.g. 09:00) stays the same.
fn postponed_due(due: Option<&str>, now: DateTime<Utc>, tz: chrono_tz::Tz) -> DateTime<Utc> {
    let base = due
        .and_then(|d| DateTime::parse_from_rfc3339(d).ok())
        .map(|d| d.with_timezone(&Utc))
        .unwrap_or(now);
    let mut next = add_local_day(base, tz);
    while next <= now {
        next = add_local_day(next, tz);
    }
    next
}

/// Same local time on the next day. A time that does not exist (spring DST
/// gap) moves one hour later; 24 h is the last-resort fallback.
fn add_local_day(at: DateTime<Utc>, tz: chrono_tz::Tz) -> DateTime<Utc> {
    let local = at.with_timezone(&tz).naive_local() + Duration::days(1);
    helix_notify::local_to_utc(tz, local)
        .or_else(|| helix_notify::local_to_utc(tz, local + Duration::hours(1)))
        .unwrap_or(at + Duration::days(1))
}

async fn notification_action(
    State(state): State<AppState>,
    body: Result<Json<ActionRequest>, axum::extract::rejection::JsonRejection>,
) -> Result<Json<Value>, AppError> {
    // Public route: limit token guessing before touching the database.
    if !state.action_limiter.allow() {
        return Err(AppError {
            status: StatusCode::TOO_MANY_REQUESTS,
            message: "trop de requêtes : réessaie dans une minute".into(),
        });
    }
    let Json(req) = body.map_err(|_| AppError::bad("requête invalide"))?;
    let Some((task_id, action)) = notifications::redeem_action_token(&state.pool, &req.token).await? else {
        return Err(AppError {
            status: StatusCode::FORBIDDEN,
            message: "lien expiré ou déjà utilisé : ouvre Helix".into(),
        });
    };
    let task: Option<Task> = sqlx::query_as(&format!("{TASK_SELECT} WHERE id = ?"))
        .bind(task_id)
        .fetch_optional(&state.pool)
        .await?;
    let Some(task) = task else {
        return Err(AppError::not_found());
    };
    require_active_task(&task)?;
    let message = match action.as_str() {
        notifications::ACTION_COMPLETE => {
            sqlx::query(
                "UPDATE tasks SET status = 'done',
                 done_at = strftime('%Y-%m-%dT%H:%M:%SZ','now') WHERE id = ?",
            )
            .bind(task_id)
            .execute(&state.pool)
            .await?;
            format!("Terminé : {}", task.title)
        }
        notifications::ACTION_POSTPONE => {
            let next = postponed_due(task.due_at.as_deref(), Utc::now(), state.notifier.timezone());
            sqlx::query(
                "UPDATE tasks SET due_at = ?, status = 'open', done_at = NULL,
                 managed_by_source = 0 WHERE id = ?",
            )
            .bind(next.to_rfc3339_opts(chrono::SecondsFormat::Secs, true))
            .bind(task_id)
            .execute(&state.pool)
            .await?;
            // The user just acted on this task: don't push "Demain : …" a
            // minute later. Burn the reminder key for the new date, if any.
            let tz = state.notifier.timezone();
            let days = (next.with_timezone(&tz).date_naive() - Utc::now().with_timezone(&tz).date_naive())
                .num_days();
            sqlx::query(
                "INSERT OR IGNORE INTO notifications (task_id, kind, title, status, dedupe_key)
                 VALUES (?, 'reminder', ?, 'skipped', ?)",
            )
            .bind(task_id)
            .bind(format!("Reporté : {}", task.title))
            .bind(format!("task:{task_id}:{}:{days}", next.date_naive()))
            .execute(&state.pool)
            .await?;
            format!("Reporté d'un jour : {}", task.title)
        }
        _ => return Err(AppError::bad("action inconnue")),
    };
    cancel_pending_task_reminders(&state.pool, task_id).await?;
    tracing::info!("notification action {action} on task {task_id}");
    let _ = state.tx.send("refresh".into());
    Ok(Json(json!({ "ok": true, "task_id": task_id, "message": message })))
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
    // Validate every key before writing any of them.
    let mut writes = Vec::with_capacity(body.len());
    for (k, v) in body {
        let v = if k == "sync_interval_minutes" {
            let minutes = v
                .as_i64()
                .ok_or_else(|| AppError::bad("la fréquence de synchro doit être un nombre entier de minutes"))?;
            json!(helix_core::config::clamp_sync_interval(minutes))
        } else {
            v
        };
        writes.push((k, serde_json::to_string(&v).unwrap_or_else(|_| "null".into())));
    }
    for (k, text) in writes {
        db::set_setting(&state.pool, &k, &text).await?;
    }
    Ok(Json(json!({ "ok": true })))
}

async fn stream(
    State(state): State<AppState>,
) -> Sse<impl futures::Stream<Item = Result<SseEvent, Infallible>>> {
    let rx = state.tx.subscribe();
    // Ends the stream on shutdown (also when it already started).
    let mut stop = state.shutdown.subscribe();
    let stopped = async move {
        let _ = stop.wait_for(|down| *down).await;
    };
    let stream = BroadcastStream::new(rx)
        .filter_map(|msg| async move {
            match msg {
                Ok(m) => Some(Ok(SseEvent::default().event("refresh").data(m))),
                Err(_) => None,
            }
        })
        .take_until(stopped);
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
    // Crash recovery: a push claimed before a crash/restart is marked failed,
    // never re-sent automatically (it may already be on the phone).
    match notifications::fail_interrupted_sends(&pool).await {
        Ok(0) => {}
        Ok(n) => tracing::warn!("{n} notification(s) interrompue(s) marquée(s) en échec"),
        Err(e) => tracing::warn!("notification crash recovery failed: {e}"),
    }
    let (tx, _) = broadcast::channel(128);
    let notifier = Notifier::from_config(&cfg);
    // Runtime settings saved from the UI override config.toml defaults.
    match notifications::load_settings(&pool, &cfg.notifications).await {
        Ok(settings) => notifier.apply_settings(&settings),
        Err(e) => tracing::warn!("loading notification settings failed: {e}"),
    }
    let engine = Arc::new(Engine::new(
        cfg.clone(),
        pool.clone(),
        notifier.clone(),
        tx.clone(),
    ));
    let action_limiter =
        Arc::new(RateLimiter::new(ACTION_RATE_PER_MINUTE, std::time::Duration::from_secs(60)));
    let (shutdown, _) = watch::channel(false);
    let enrichment = Arc::new(enrichment::Enrichment::new(&cfg));
    Ok(AppState { cfg, pool, tx, notifier, engine, action_limiter, shutdown: Arc::new(shutdown), enrichment })
}

#[allow(dead_code)]
async fn annotations_for(pool: &SqlitePool, doc: i64) -> Result<Vec<Annotation>, sqlx::Error> {
    sqlx::query_as("SELECT * FROM annotations WHERE document_id = ? ORDER BY page, id")
        .bind(doc)
        .fetch_all(pool)
        .await
}

#[cfg(test)]
mod tests {
    use super::*;

    fn utc(s: &str) -> DateTime<Utc> {
        DateTime::parse_from_rfc3339(s).unwrap().with_timezone(&Utc)
    }

    #[test]
    fn postpone_keeps_time_and_lands_in_future() {
        let now = utc("2026-11-29T10:00:00Z");
        let tz = chrono_tz::UTC;
        let soon = postponed_due(Some("2026-11-29T14:00:00Z"), now, tz);
        assert_eq!(soon.to_rfc3339(), "2026-11-30T14:00:00+00:00");
        let late = postponed_due(Some("2026-11-25T08:00:00Z"), now, tz);
        assert_eq!(late.to_rfc3339(), "2026-11-30T08:00:00+00:00");
        let none = postponed_due(None, now, tz);
        assert_eq!(none.to_rfc3339(), "2026-11-30T10:00:00+00:00");
    }

    #[test]
    fn postpone_keeps_local_wall_time_across_dst() {
        let tz = chrono_tz::Europe::Zurich;
        // Spring: 2026-03-28 09:00 CET (08:00Z) -> 2026-03-29 09:00 CEST (07:00Z).
        let spring = postponed_due(Some("2026-03-28T08:00:00Z"), utc("2026-03-28T06:00:00Z"), tz);
        assert_eq!(spring, utc("2026-03-29T07:00:00Z"));
        // Autumn: 2026-10-24 09:00 CEST (07:00Z) -> 2026-10-25 09:00 CET (08:00Z).
        let autumn = postponed_due(Some("2026-10-24T07:00:00Z"), utc("2026-10-24T06:00:00Z"), tz);
        assert_eq!(autumn, utc("2026-10-25T08:00:00Z"));
        // 02:30 on 2026-03-29 does not exist in Zurich: moved to 03:30 CEST.
        let gap = postponed_due(Some("2026-03-28T01:30:00Z"), utc("2026-03-28T00:00:00Z"), tz);
        assert_eq!(gap, utc("2026-03-29T01:30:00Z"));
    }

    #[test]
    fn rate_limiter_blocks_after_max_in_window() {
        let limiter = RateLimiter::new(3, std::time::Duration::from_secs(60));
        assert!(limiter.allow() && limiter.allow() && limiter.allow());
        assert!(!limiter.allow());
        let short = RateLimiter::new(1, std::time::Duration::from_millis(1));
        assert!(short.allow());
        std::thread::sleep(std::time::Duration::from_millis(5));
        assert!(short.allow());
    }
}
