use axum::body::{to_bytes, Body};
use axum::http::{header, Request, Response, StatusCode};
use helix_core::{auth, config::Config};
use helix_server::{build_state, router, AppState};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use tower::ServiceExt;

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("helix-event-source-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn call(app: &axum::Router, cookie: &str, method: &str, uri: &str, body: Option<Value>) -> (StatusCode, Value) {
    let req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json")
        .header(header::COOKIE, cookie)
        .body(Body::from(body.map(|v| v.to_string()).unwrap_or_default()))
        .unwrap();
    let r: Response<Body> = app.clone().oneshot(req).await.unwrap();
    let status = r.status();
    let bytes = to_bytes(r.into_body(), usize::MAX).await.unwrap();
    (status, serde_json::from_slice(&bytes).unwrap_or(Value::Null))
}

#[tokio::test]
async fn events_say_which_source_they_come_from() {
    let temp = TestDir::new();
    let mut cfg = Config::default();
    cfg.paths.data_dir = temp.0.join("data");
    cfg.notifications.desktop = false;
    cfg.notifications.ntfy_topic.clear();
    let state: AppState = build_state(cfg).await.unwrap();
    auth::create_user(&state.pool, "u", "test-password-123").await.unwrap();
    let app = router(state.clone());
    let login = Request::builder()
        .method("POST")
        .uri("/api/login")
        .header(header::CONTENT_TYPE, "application/json")
        .body(Body::from(json!({"username":"u","password":"test-password-123"}).to_string()))
        .unwrap();
    let r = app.clone().oneshot(login).await.unwrap();
    let cookie = r.headers()[header::SET_COOKIE].to_str().unwrap().split(';').next().unwrap().to_string();

    // A synced event (item of source "Moodle") and a manual one.
    sqlx::query("INSERT INTO sources (id, kind, name, config, color) VALUES (1, 'ics', 'Moodle', '{}', '205')").execute(&state.pool).await.unwrap();
    sqlx::query("INSERT INTO items (id, source_id, external_id, kind, title) VALUES (1, 1, 'cours-1', 'event', 'Cours')")
        .execute(&state.pool)
        .await
        .unwrap();
    sqlx::query("INSERT INTO events (id, item_id, uid, title, start_at, end_at) VALUES (1, 1, 'cours-1', 'Cours', '2099-01-05T08:00:00Z', '2099-01-05T10:00:00Z')")
        .execute(&state.pool)
        .await
        .unwrap();
    let (status, manual) = call(&app, &cookie, "POST", "/api/events", Some(json!({"title":"Perso","start_at":"2099-01-06T10:00:00Z"}))).await;
    assert_eq!(status, StatusCode::CREATED, "{manual}");
    let manual_id = manual["id"].as_i64().unwrap();

    let (_, list) = call(&app, &cookie, "GET", "/api/events?from=2099-01-01&to=2099-02-01", None).await;
    let synced = list.as_array().unwrap().iter().find(|e| e["id"] == 1).unwrap();
    assert_eq!(synced["source_id"], 1);
    assert_eq!(synced["source_name"], "Moodle");
    assert_eq!(synced["source_color"], 205);
    let manual = list.as_array().unwrap().iter().find(|e| e["id"] == manual_id).unwrap();
    assert!(manual["source_id"].is_null() && manual["source_name"].is_null(), "{manual}");
    assert!(manual["source_color"].is_null(), "{manual}");

    let (_, one) = call(&app, &cookie, "GET", "/api/events/1", None).await;
    assert_eq!(one["source_name"], "Moodle");
    let (_, one) = call(&app, &cookie, "GET", &format!("/api/events/{manual_id}"), None).await;
    assert!(one["source_id"].is_null(), "{one}");
}
