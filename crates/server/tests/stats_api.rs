use axum::body::{Body, to_bytes};
use axum::http::{Request, Response, StatusCode, header};
use chrono::{DateTime, Duration, Utc};
use helix_core::{auth, config::Config};
use helix_server::{build_state, router};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use tower::ServiceExt;

static NEXT_TEST_DIR: AtomicUsize = AtomicUsize::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let n = NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("helix-stats-api-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).expect("create isolated test directory");
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn send(app: &axum::Router, uri: &str, cookie: Option<&str>) -> Response<Body> {
    let mut request = Request::builder().method("GET").uri(uri);
    if let Some(cookie) = cookie {
        request = request.header(header::COOKIE, cookie);
    }
    app.clone()
        .oneshot(request.body(Body::empty()).expect("valid request"))
        .await
        .expect("router response")
}

async fn body_json(response: Response<Body>) -> Value {
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("read response body");
    serde_json::from_slice(&bytes).expect("valid JSON response")
}

/// RFC 3339 in the format the database stores.
fn ts(at: DateTime<Utc>) -> String {
    at.format("%Y-%m-%dT%H:%M:%SZ").to_string()
}

async fn logged_in_app(temp: &TestDir) -> (sqlx::SqlitePool, axum::Router, String) {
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
    let app = router(state);

    let login = app
        .clone()
        .oneshot(
            Request::builder()
                .method("POST")
                .uri("/api/login")
                .header(header::CONTENT_TYPE, "application/json")
                .body(Body::from(
                    json!({"username": "test-user", "password": "test-password-123"}).to_string(),
                ))
                .expect("valid login request"),
        )
        .await
        .expect("login response");
    assert_eq!(login.status(), StatusCode::OK);
    let cookie = login
        .headers()
        .get(header::SET_COOKIE)
        .expect("login cookie")
        .to_str()
        .expect("cookie header")
        .split(';')
        .next()
        .expect("cookie pair")
        .to_string();
    (pool, app, cookie)
}

#[tokio::test]
async fn stats_require_a_session() {
    let temp = TestDir::new();
    let (_pool, app, _cookie) = logged_in_app(&temp).await;
    let response = send(&app, "/api/stats", None).await;
    assert_eq!(response.status(), StatusCode::UNAUTHORIZED);
}

#[tokio::test]
async fn empty_database_returns_zeros_and_full_windows() {
    let temp = TestDir::new();
    let (_pool, app, cookie) = logged_in_app(&temp).await;

    let response = send(&app, "/api/stats", Some(&cookie)).await;
    assert_eq!(response.status(), StatusCode::OK);
    let stats = body_json(response).await;

    let done = stats["tasks"]["done_per_week"]
        .as_array()
        .expect("done weeks");
    assert_eq!(done.len(), 8);
    assert!(done.iter().all(|week| week["count"] == 0));
    assert_eq!(stats["tasks"]["open"], 0);
    assert_eq!(stats["tasks"]["overdue"], 0);
    assert!(stats["tasks"]["avg_done_delay_days"].is_null());
    assert_eq!(stats["tasks"]["done_delay_sample"], 0);
    assert!(
        stats["tasks"]["by_category"]
            .as_array()
            .expect("categories")
            .is_empty()
    );

    assert_eq!(
        stats["courses"]["weeks"]
            .as_array()
            .expect("course weeks")
            .len(),
        9
    );
    assert!(
        stats["courses"]["modules"]
            .as_array()
            .expect("modules")
            .is_empty()
    );

    let days = stats["imports"]["days"].as_array().expect("import days");
    assert_eq!(days.len(), 14);
    assert!(
        stats["imports"]["by_source"]
            .as_array()
            .expect("sources")
            .is_empty()
    );
    assert!(
        stats["imports"]["errors"]
            .as_array()
            .expect("errors")
            .is_empty()
    );

    assert_eq!(stats["library"]["documents"], 0);
    assert_eq!(stats["library"]["notes"], 0);
    assert!(stats["timezone"].is_string());
}

#[tokio::test]
async fn stats_aggregate_existing_tables() {
    let temp = TestDir::new();
    let (pool, app, cookie) = logged_in_app(&temp).await;
    let now = Utc::now();

    let source_id = sqlx::query("INSERT INTO sources (kind, name) VALUES ('ics', 'Moodle')")
        .execute(&pool)
        .await
        .expect("insert source")
        .last_insert_rowid();
    // Two recent imports and one older than the 14-day window.
    for (external, created) in [
        ("a", now - Duration::days(1)),
        ("b", now - Duration::days(2)),
        ("c", now - Duration::days(60)),
    ] {
        sqlx::query(
            "INSERT INTO items (source_id, external_id, title, created_at) VALUES (?, ?, 'Élément', ?)",
        )
        .bind(source_id)
        .bind(external)
        .bind(ts(created))
        .execute(&pool)
        .await
        .expect("insert item");
    }

    // Done task, due 4 days ago, finished yesterday: 3 days late.
    sqlx::query(
        "INSERT INTO tasks (title, status, due_at, done_at, category, origin)
         VALUES ('Rapport', 'done', ?, ?, 'Maths', 'manual')",
    )
    .bind(ts(now - Duration::days(4)))
    .bind(ts(now - Duration::days(1)))
    .execute(&pool)
    .await
    .expect("insert done task");
    // Trashed done task: not counted anywhere.
    sqlx::query(
        "INSERT INTO tasks (title, status, due_at, done_at, trashed_at, origin)
         VALUES ('Supprimée', 'done', ?, ?, ?, 'manual')",
    )
    .bind(ts(now - Duration::days(1)))
    .bind(ts(now - Duration::days(1)))
    .bind(ts(now))
    .execute(&pool)
    .await
    .expect("insert trashed task");
    // Open task, overdue, no category.
    sqlx::query(
        "INSERT INTO tasks (title, status, due_at, origin) VALUES ('En retard', 'open', ?, 'manual')",
    )
    .bind(ts(now - Duration::days(2)))
    .execute(&pool)
    .await
    .expect("insert overdue task");

    // A one-off course tomorrow (2 h, no category) and a weekly series (1 h, from a week ago).
    sqlx::query(
        "INSERT INTO events (uid, title, start_at, end_at) VALUES ('one', 'Cours ponctuel', ?, ?)",
    )
    .bind(ts(now + Duration::days(1)))
    .bind(ts(now + Duration::days(1) + Duration::hours(2)))
    .execute(&pool)
    .await
    .expect("insert one-off event");
    sqlx::query(
        "INSERT INTO events (uid, title, start_at, end_at, rrule, category)
         VALUES ('weekly', 'Labo', ?, ?, 'FREQ=WEEKLY', 'Réseaux')",
    )
    .bind(ts(now - Duration::days(7)))
    .bind(ts(now - Duration::days(7) + Duration::hours(1)))
    .execute(&pool)
    .await
    .expect("insert weekly event");

    // A failed sync and one document plus one note.
    sqlx::query(
        "INSERT INTO sync_runs (source_id, started_at, status, error) VALUES (?, ?, 'error', 'Connexion refusée')",
    )
    .bind(source_id)
    .bind(ts(now - Duration::days(1)))
    .execute(&pool)
    .await
    .expect("insert sync run");
    sqlx::query("INSERT INTO documents (title, path, sha256) VALUES ('Sujet', 'sujet.pdf', 'x')")
        .execute(&pool)
        .await
        .expect("insert document");
    sqlx::query("INSERT INTO notes (title, body_md) VALUES ('Idée', 'Texte')")
        .execute(&pool)
        .await
        .expect("insert note");

    let stats = body_json(send(&app, "/api/stats", Some(&cookie)).await).await;

    // Tasks: one done task in the 8 weeks, average delay 3 days, one overdue open task.
    let done_total: i64 = stats["tasks"]["done_per_week"]
        .as_array()
        .expect("done weeks")
        .iter()
        .map(|week| week["count"].as_i64().expect("count"))
        .sum();
    assert_eq!(done_total, 1);
    assert_eq!(stats["tasks"]["open"], 1);
    assert_eq!(stats["tasks"]["overdue"], 1);
    assert_eq!(stats["tasks"]["done_delay_sample"], 1);
    let avg = stats["tasks"]["avg_done_delay_days"]
        .as_f64()
        .expect("average delay");
    assert!((avg - 3.0).abs() < 0.05, "avg was {avg}");
    let categories = stats["tasks"]["by_category"]
        .as_array()
        .expect("categories");
    assert!(
        categories
            .iter()
            .any(|c| c["category"] == "Maths" && c["done"] == 1)
    );
    assert!(
        categories
            .iter()
            .any(|c| c["category"] == "Sans catégorie" && c["open"] == 1)
    );

    // Courses: 2 h one-off plus 6 weekly occurrences of 1 h (7 days ago … 28 days ahead).
    let course_total: f64 = stats["courses"]["weeks"]
        .as_array()
        .expect("course weeks")
        .iter()
        .map(|week| week["hours"].as_f64().expect("hours"))
        .sum();
    assert!(
        (course_total - 8.0).abs() < 1e-9,
        "course total {course_total}"
    );
    let modules = stats["courses"]["modules"].as_array().expect("modules");
    let labo = modules
        .iter()
        .find(|m| m["module"] == "Réseaux")
        .expect("Réseaux module");
    assert!((labo["hours"].as_f64().expect("hours") - 6.0).abs() < 1e-9);
    assert_eq!(labo["weeks"].as_array().expect("weeks").len(), 9);
    let loose = modules
        .iter()
        .find(|m| m["module"] == "Sans module")
        .expect("fallback module");
    assert!((loose["hours"].as_f64().expect("hours") - 2.0).abs() < 1e-9);

    // Imports: the 60-day-old item is outside the window; the sync error is listed.
    let imported: i64 = stats["imports"]["days"]
        .as_array()
        .expect("import days")
        .iter()
        .map(|day| day["count"].as_i64().expect("count"))
        .sum();
    assert_eq!(imported, 2);
    assert_eq!(stats["imports"]["by_source"][0]["source"], "Moodle");
    assert_eq!(stats["imports"]["by_source"][0]["count"], 2);
    let errors = stats["imports"]["errors"].as_array().expect("errors");
    assert_eq!(errors.len(), 1);
    assert_eq!(errors[0]["source"], "Moodle");
    assert_eq!(errors[0]["error"], "Connexion refusée");

    assert_eq!(stats["library"]["documents"], 1);
    assert_eq!(stats["library"]["documents_added"], 1);
    assert_eq!(stats["library"]["notes"], 1);
    assert_eq!(stats["library"]["notes_added"], 1);
}
