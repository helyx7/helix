use axum::body::{to_bytes, Body};
use axum::http::{header, Request, Response, StatusCode};
use helix_core::{auth, config::Config};
use helix_server::{build_state, router};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use tower::ServiceExt;

static NEXT_TEST_DIR: AtomicUsize = AtomicUsize::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let n = NEXT_TEST_DIR.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!(
            "helix-task-lifecycle-{}-{n}",
            std::process::id()
        ));
        std::fs::create_dir_all(&path).expect("create isolated test directory");
        Self(path)
    }
}

impl Drop for TestDir {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

async fn send(
    app: &axum::Router,
    method: &str,
    uri: &str,
    cookie: Option<&str>,
    body: Option<Value>,
) -> Response<Body> {
    let mut request = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(cookie) = cookie {
        request = request.header(header::COOKIE, cookie);
    }
    let bytes = body.map(|value| value.to_string()).unwrap_or_default();
    app.clone()
        .oneshot(request.body(Body::from(bytes)).expect("valid request"))
        .await
        .expect("router response")
}

async fn body_json(response: Response<Body>) -> Value {
    let bytes = to_bytes(response.into_body(), usize::MAX)
        .await
        .expect("read response body");
    serde_json::from_slice(&bytes).expect("valid JSON response")
}

#[tokio::test]
async fn overdue_tasks_are_auto_late_and_leave_the_review_queue() {
    let temp = TestDir::new();
    let mut cfg = Config::default();
    cfg.paths.data_dir = temp.0.join("data");
    cfg.notifications.desktop = false;
    cfg.notifications.ntfy_topic.clear();
    cfg.calendar.token = "test-calendar-token".into();

    let state = build_state(cfg).await.expect("build isolated app state");
    auth::create_user(&state.pool, "test-user", "test-password-123")
        .await
        .expect("create test account");
    let app = router(state);

    let login = send(
        &app,
        "POST",
        "/api/login",
        None,
        Some(json!({
            "username": "test-user",
            "password": "test-password-123"
        })),
    )
    .await;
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

    let create = send(
        &app,
        "POST",
        "/api/tasks",
        Some(&cookie),
        Some(json!({
            "title": "Rendre le dossier",
            "due_at": "2020-01-10T16:00:00Z",
            "category": "École",
            "priority": 2
        })),
    )
    .await;
    assert_eq!(create.status(), StatusCode::CREATED);
    let created = body_json(create).await;
    let task_id = created["id"].as_i64().expect("created task id");
    assert_eq!(created["status"], "open");

    let review = body_json(
        send(&app, "GET", "/api/tasks?view=review", Some(&cookie), None).await,
    )
    .await;
    assert!(review.as_array().expect("review queue").is_empty());

    let late = body_json(
        send(&app, "GET", "/api/tasks?view=late", Some(&cookie), None).await,
    )
    .await;
    let late_task = late
        .as_array()
        .expect("late list")
        .iter()
        .find(|task| task["id"] == task_id)
        .expect("overdue task moved to late");
    assert_eq!(late_task["title"], "Rendre le dossier");
    assert_eq!(late_task["status"], "late");

    let kept = send(
        &app,
        "POST",
        &format!("/api/tasks/{task_id}/action"),
        Some(&cookie),
        Some(json!({ "action": "keep_overdue" })),
    )
    .await;
    assert_eq!(kept.status(), StatusCode::OK);
    assert_eq!(body_json(kept).await["status"], "late");

    let review = body_json(
        send(&app, "GET", "/api/tasks?view=review", Some(&cookie), None).await,
    )
    .await;
    assert!(review.as_array().expect("review queue").is_empty());

    let active = body_json(
        send(&app, "GET", "/api/tasks?view=active", Some(&cookie), None).await,
    )
    .await;
    assert_eq!(active.as_array().expect("active tasks").len(), 1);
    assert_eq!(active[0]["status"], "late");

    let reminded = send(
        &app,
        "POST",
        &format!("/api/tasks/{task_id}/action"),
        Some(&cookie),
        Some(json!({
            "action": "snooze",
            "remind_at": "2099-03-11T09:00:00Z"
        })),
    )
    .await;
    assert_eq!(reminded.status(), StatusCode::OK);
    let reminded = body_json(reminded).await;
    assert_eq!(reminded["status"], "late");
    assert_eq!(reminded["remind_at"], "2099-03-11T09:00:00Z");

    let review = body_json(
        send(&app, "GET", "/api/tasks?view=review", Some(&cookie), None).await,
    )
    .await;
    assert!(review.as_array().expect("review queue").is_empty());
    let reminders = body_json(
        send(&app, "GET", "/api/tasks?view=reminders", Some(&cookie), None).await,
    )
    .await;
    assert_eq!(reminders.as_array().expect("scheduled reminders").len(), 1);
    let active = body_json(
        send(&app, "GET", "/api/tasks?view=active", Some(&cookie), None).await,
    )
    .await;
    assert!(active.as_array().expect("active tasks").is_empty());

    let rescheduled = send(
        &app,
        "POST",
        &format!("/api/tasks/{task_id}/action"),
        Some(&cookie),
        Some(json!({
            "action": "reschedule",
            "due_at": "2099-03-12T15:30:00Z"
        })),
    )
    .await;
    assert_eq!(rescheduled.status(), StatusCode::OK);
    let rescheduled = body_json(rescheduled).await;
    assert_eq!(rescheduled["status"], "open");
    assert_eq!(rescheduled["due_at"], "2099-03-12T15:30:00Z");
    assert!(rescheduled["remind_at"].is_null());

    let completed = send(
        &app,
        "POST",
        &format!("/api/tasks/{task_id}/action"),
        Some(&cookie),
        Some(json!({ "action": "complete" })),
    )
    .await;
    assert_eq!(completed.status(), StatusCode::OK);
    assert_eq!(body_json(completed).await["status"], "done");

    let another = body_json(
        send(
            &app,
            "POST",
            "/api/tasks",
            Some(&cookie),
            Some(json!({ "title": "Appeler l'école" })),
        )
        .await,
    )
    .await;
    let another_id = another["id"].as_i64().expect("second task id");
    let invalid_keep = send(
        &app,
        "POST",
        &format!("/api/tasks/{another_id}/action"),
        Some(&cookie),
        Some(json!({ "action": "keep_overdue" })),
    )
    .await;
    assert_eq!(invalid_keep.status(), StatusCode::BAD_REQUEST);

    let dismissed = send(
        &app,
        "POST",
        &format!("/api/tasks/{another_id}/action"),
        Some(&cookie),
        Some(json!({ "action": "dismiss" })),
    )
    .await;
    assert_eq!(dismissed.status(), StatusCode::OK);
    assert_eq!(body_json(dismissed).await["status"], "dismissed");

    let active = body_json(
        send(&app, "GET", "/api/tasks?view=active", Some(&cookie), None).await,
    )
    .await;
    assert!(active.as_array().expect("active tasks").is_empty());

    let removed = body_json(
        send(&app, "GET", "/api/tasks?view=dismissed", Some(&cookie), None).await,
    )
    .await;
    assert_eq!(removed.as_array().expect("dismissed tasks").len(), 1);
    assert_eq!(removed[0]["id"], another_id);
}
