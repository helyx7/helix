use axum::body::{Body, to_bytes};
use axum::http::{Request, Response, header};
use helvyx_core::{auth, config::Config};
use helvyx_server::{build_state, router};
use serde_json::{Value, json};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use tower::ServiceExt;

static NEXT: AtomicUsize = AtomicUsize::new(0);

struct TestDir(PathBuf);

impl TestDir {
    fn new() -> Self {
        let n = NEXT.fetch_add(1, Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("helvyx-notes-links-{}-{n}", std::process::id()));
        std::fs::create_dir_all(&path).unwrap();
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
    let mut req = Request::builder()
        .method(method)
        .uri(uri)
        .header(header::CONTENT_TYPE, "application/json");
    if let Some(c) = cookie {
        req = req.header(header::COOKIE, c);
    }
    let bytes = body.map(|v| v.to_string()).unwrap_or_default();
    app.clone()
        .oneshot(req.body(Body::from(bytes)).unwrap())
        .await
        .unwrap()
}

async fn json_of(r: Response<Body>) -> Value {
    serde_json::from_slice(&to_bytes(r.into_body(), usize::MAX).await.unwrap()).unwrap()
}

/// Logged-in app with no notes; returns the router and the session cookie.
async fn setup(temp: &TestDir) -> (axum::Router, String) {
    let mut cfg = Config::default();
    cfg.paths.data_dir = temp.0.join("data");
    cfg.notifications.desktop = false;
    cfg.notifications.ntfy_topic.clear();
    cfg.calendar.token = "test-calendar-token".into();
    let state = build_state(cfg).await.unwrap();
    auth::create_user(&state.pool, "u", "test-password-123")
        .await
        .unwrap();
    let app = router(state);
    let login = send(
        &app,
        "POST",
        "/api/login",
        None,
        Some(json!({"username":"u","password":"test-password-123"})),
    )
    .await;
    let cookie = login.headers()[header::SET_COOKIE]
        .to_str()
        .unwrap()
        .split(';')
        .next()
        .unwrap()
        .to_string();
    (app, cookie)
}

async fn note(app: &axum::Router, cookie: &str, title: &str, body: &str) -> i64 {
    let r = send(
        app,
        "POST",
        "/api/notes",
        Some(cookie),
        Some(json!({"title": title, "body_md": body})),
    )
    .await;
    json_of(r).await["id"].as_i64().unwrap()
}

async fn backlink_titles(app: &axum::Router, cookie: &str, id: i64) -> Vec<String> {
    let r = send(
        app,
        "GET",
        &format!("/api/notes/{id}/backlinks"),
        Some(cookie),
        None,
    )
    .await;
    let mut titles: Vec<String> = json_of(r).await["notes"]
        .as_array()
        .unwrap()
        .iter()
        .map(|n| n["title"].as_str().unwrap().to_string())
        .collect();
    titles.sort();
    titles
}

#[tokio::test]
async fn backlinks_return_only_real_links_to_the_note() {
    let temp = TestDir::new();
    let (app, cookie) = setup(&temp).await;
    let target = note(&app, &cookie, "Cours Physique", "Le cours.").await;
    note(&app, &cookie, "Lien direct", "Voir [[Cours Physique]].").await;
    note(&app, &cookie, "Alias", "Voir [[cours physique|le cours]].").await;
    note(
        &app,
        &cookie,
        "Titre",
        "Chapitre : [[Cours Physique#Chapitre 2]].",
    )
    .await;
    // Shares the words but is another note: must not be returned.
    note(
        &app,
        &cookie,
        "Autre cours",
        "[[Cours Physique avancé]] et [[Cours Chimie]].",
    )
    .await;
    // Mentions the name without a link: must not be returned.
    note(&app, &cookie, "Sans lien", "cours physique, sans crochets.").await;

    assert_eq!(
        backlink_titles(&app, &cookie, target).await,
        vec!["Alias", "Lien direct", "Titre"]
    );
}

#[tokio::test]
async fn wildcards_in_the_title_match_literally() {
    let temp = TestDir::new();
    let (app, cookie) = setup(&temp).await;
    let target = note(&app, &cookie, "a_b", "").await;
    note(&app, &cookie, "Vrai lien", "[[a_b]]").await;
    // With an unescaped "_" the pattern would also match "axb": it must not.
    note(&app, &cookie, "Faux lien", "[[axb]]").await;

    assert_eq!(
        backlink_titles(&app, &cookie, target).await,
        vec!["Vrai lien"]
    );
}

#[tokio::test]
async fn resolve_finds_notes_by_name_and_caps_long_names() {
    let temp = TestDir::new();
    let (app, cookie) = setup(&temp).await;
    let id = note(&app, &cookie, "Cours Physique", "").await;

    let r = send(
        &app,
        "GET",
        "/api/links/resolve?name=COURS%20PHYSIQUE",
        Some(&cookie),
        None,
    )
    .await;
    assert_eq!(json_of(r).await["match"]["id"], id);

    let r = send(
        &app,
        "GET",
        "/api/links/resolve?name=inconnu",
        Some(&cookie),
        None,
    )
    .await;
    assert!(json_of(r).await["match"].is_null());

    let long = "x".repeat(300);
    let r = send(
        &app,
        "GET",
        &format!("/api/links/resolve?name={long}"),
        Some(&cookie),
        None,
    )
    .await;
    assert!(json_of(r).await["match"].is_null());
}
