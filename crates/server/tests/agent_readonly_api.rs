//! Agent token (#6): read-only Bearer access, GET/HEAD only.

use axum::body::Body;
use axum::http::{Request, Response, StatusCode, header};
use helix_core::{auth, config::Config};
use helix_server::{build_state, router};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use tower::ServiceExt;

static NEXT_TEST_DIR: AtomicUsize = AtomicUsize::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let n = NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("helix-agent-api-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).expect("create isolated test directory");
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn send(app: &axum::Router, method: &str, uri: &str, bearer: Option<&str>) -> Response<Body> {
    let mut request = Request::builder().method(method).uri(uri);
    if let Some(token) = bearer {
        request = request.header(header::AUTHORIZATION, format!("Bearer {token}"));
    }
    app.clone()
        .oneshot(request.body(Body::empty()).expect("valid request"))
        .await
        .expect("router response")
}

async fn app_with_user(temp: &TestDir) -> (sqlx::SqlitePool, axum::Router) {
    let mut cfg = Config::default();
    cfg.paths.data_dir = temp.0.join("data");
    cfg.notifications.desktop = false;
    cfg.notifications.ntfy_topic.clear();
    cfg.calendar.token = "test-calendar-token".into();
    let state = build_state(cfg).await.expect("build isolated app state");
    auth::create_user(&state.pool, "test-user", "test-password-123")
        .await
        .expect("create test account");
    let pool = state.pool.clone();
    (pool, router(state))
}

#[tokio::test]
async fn agent_token_reads_but_never_writes() {
    let temp = TestDir::new();
    let (pool, app) = app_with_user(&temp).await;
    let token = auth::create_agent_token(&pool).await.expect("create token");

    // GET and HEAD: allowed.
    assert_eq!(
        send(&app, "GET", "/api/dashboard", Some(&token))
            .await
            .status(),
        StatusCode::OK
    );
    assert_eq!(
        send(&app, "HEAD", "/api/dashboard", Some(&token))
            .await
            .status(),
        StatusCode::OK
    );

    // Any write: 403, even with a valid token.
    let post = send(&app, "POST", "/api/tasks", Some(&token)).await;
    assert_eq!(post.status(), StatusCode::FORBIDDEN);
    assert_eq!(
        send(&app, "DELETE", "/api/sources/1", Some(&token))
            .await
            .status(),
        StatusCode::FORBIDDEN
    );
}

#[tokio::test]
async fn wrong_or_missing_agent_token_is_unauthorized() {
    let temp = TestDir::new();
    let (pool, app) = app_with_user(&temp).await;
    let _token = auth::create_agent_token(&pool).await.expect("create token");

    assert_eq!(
        send(&app, "GET", "/api/dashboard", Some("not-the-token"))
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        send(&app, "GET", "/api/dashboard", None).await.status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn revoked_agent_token_is_unauthorized_and_creating_again_replaces_it() {
    let temp = TestDir::new();
    let (pool, app) = app_with_user(&temp).await;
    let first = auth::create_agent_token(&pool).await.expect("first token");
    let second = auth::create_agent_token(&pool).await.expect("second token");

    // Replacing the token invalidates the first one.
    assert_eq!(
        send(&app, "GET", "/api/dashboard", Some(&first))
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
    assert_eq!(
        send(&app, "GET", "/api/dashboard", Some(&second))
            .await
            .status(),
        StatusCode::OK
    );

    assert_eq!(auth::revoke_agent_tokens(&pool).await.expect("revoke"), 1);
    assert_eq!(
        send(&app, "GET", "/api/dashboard", Some(&second))
            .await
            .status(),
        StatusCode::UNAUTHORIZED
    );
}

#[tokio::test]
async fn token_is_stored_hashed_only() {
    let temp = TestDir::new();
    let (pool, _app) = app_with_user(&temp).await;
    let token = auth::create_agent_token(&pool).await.expect("create token");
    let stored: (String,) = sqlx::query_as("SELECT token_hash FROM agent_tokens")
        .fetch_one(&pool)
        .await
        .expect("one row");
    assert_ne!(stored.0, token);
    assert_eq!(stored.0, auth::token_hash(&token));
}
