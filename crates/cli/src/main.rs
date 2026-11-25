use anyhow::{Context, Result};
use chrono::Utc;
use clap::{Parser, Subcommand};
use helix_core::config::Config;
use helix_core::db;
use helix_core::models::Source;
use helix_ingest::Engine;
use helix_notify::Notifier;
use std::io::Write;
use std::sync::Arc;
use tokio::sync::broadcast;

#[derive(Parser)]
#[command(name = "helix", version, about = "Helix — hub personnel (Rust)")]
struct Cli {
    #[command(subcommand)]
    cmd: Cmd,
}

#[derive(Subcommand)]
enum Cmd {
    /// Run the web server and the 3-day sync scheduler.
    Serve {
        #[arg(long)]
        bind: Option<String>,
        #[arg(long)]
        port: Option<u16>,
    },
    /// Manage the single local account.
    User {
        #[command(subcommand)]
        cmd: UserCmd,
    },
    /// Manage ingestion sources.
    Source {
        #[command(subcommand)]
        cmd: SourceCmd,
    },
    /// Run a sync now.
    Sync {
        #[arg(long)]
        source: Option<i64>,
        /// Do not send notifications for this run.
        #[arg(long, default_value_t = false)]
        quiet: bool,
    },
    /// Print paths, counts and notification status.
    Doctor,
}

#[derive(Subcommand)]
enum UserCmd {
    Add { username: String },
    List,
}

#[derive(Subcommand)]
enum SourceCmd {
    AddLocal {
        name: String,
        path: String,
        #[arg(long)]
        category: Option<String>,
    },
    AddIcs {
        name: String,
        url: String,
        #[arg(long)]
        category: Option<String>,
    },
    List,
    /// List the source kinds this build supports.
    Kinds,
}

#[tokio::main]
async fn main() -> Result<()> {
    tracing_subscriber::fmt()
        .with_env_filter(
            tracing_subscriber::EnvFilter::try_from_default_env()
                .unwrap_or_else(|_| "helix=info,tower_http=warn".into()),
        )
        .init();

    let cli = Cli::parse();
    match cli.cmd {
        Cmd::Serve { bind, port } => serve(bind, port).await,
        Cmd::User { cmd } => user(cmd).await,
        Cmd::Source { cmd } => source(cmd).await,
        Cmd::Sync { source, quiet } => sync(source, quiet).await,
        Cmd::Doctor => doctor().await,
    }
}

async fn serve(bind: Option<String>, port: Option<u16>) -> Result<()> {
    let mut cfg = Config::load()?;
    if let Some(b) = bind {
        cfg.server.bind = b;
    }
    if let Some(p) = port {
        cfg.server.port = p;
    }
    let addr = cfg.bind_addr();
    let state = helix_server::build_state(cfg.clone()).await?;

    let engine = state.engine.clone();
    let run_on_start = cfg.sync.run_on_start;
    let hours = cfg.sync.interval_hours.max(1);
    tokio::spawn(async move {
        if run_on_start {
            tokio::time::sleep(std::time::Duration::from_secs(10)).await;
            let _ = engine.sync_all().await;
        }
        let mut tick = tokio::time::interval(std::time::Duration::from_secs((hours * 3600) as u64));
        tick.tick().await;
        loop {
            tick.tick().await;
            let _ = engine.sync_all().await;
        }
    });

    let app = helix_server::router(state);
    let listener = tokio::net::TcpListener::bind(&addr)
        .await
        .with_context(|| format!("binding {addr}"))?;
    tracing::info!("helix listening on http://{addr}");
    axum::serve(listener, app)
        .with_graceful_shutdown(shutdown_signal())
        .await?;
    Ok(())
}

async fn shutdown_signal() {
    let ctrl_c = async {
        let _ = tokio::signal::ctrl_c().await;
    };
    #[cfg(unix)]
    let terminate = async {
        if let Ok(mut sig) = tokio::signal::unix::signal(tokio::signal::unix::SignalKind::terminate()) {
            sig.recv().await;
        }
    };
    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();
    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}

async fn user(cmd: UserCmd) -> Result<()> {
    let cfg = Config::load()?;
    let pool = db::connect(&cfg).await?;
    match cmd {
        UserCmd::Add { username } => {
            let password = if let Ok(p) = std::env::var("HELIX_PASSWORD") {
                p
            } else {
                eprint!("Mot de passe pour {username} (visible, ou utilise HELIX_PASSWORD) : ");
                std::io::stderr().flush()?;
                let mut line = String::new();
                std::io::stdin().read_line(&mut line)?;
                line.trim().to_string()
            };
            let user = helix_core::auth::create_user(&pool, &username, &password).await?;
            println!("utilisateur créé : {} (id {})", user.username, user.id);
        }
        UserCmd::List => {
            let rows: Vec<(i64, String, String)> =
                sqlx::query_as("SELECT id, username, created_at FROM users ORDER BY id")
                    .fetch_all(&pool)
                    .await?;
            for (id, name, created) in rows {
                println!("{id:>3}  {name:<20} {created}");
            }
        }
    }
    Ok(())
}

async fn source(cmd: SourceCmd) -> Result<()> {
    let cfg = Config::load()?;
    let pool = db::connect(&cfg).await?;
    match cmd {
        SourceCmd::AddLocal { name, path, category } => {
            let config = serde_json::json!({ "path": path, "category": category }).to_string();
            sqlx::query("INSERT INTO sources (kind, name, config) VALUES ('local', ?, ?)")
                .bind(&name)
                .bind(config)
                .execute(&pool)
                .await?;
            println!("source locale ajoutée : {name}");
        }
        SourceCmd::AddIcs { name, url, category } => {
            let config = serde_json::json!({ "url": url, "category": category }).to_string();
            sqlx::query("INSERT INTO sources (kind, name, config) VALUES ('ics', ?, ?)")
                .bind(&name)
                .bind(config)
                .execute(&pool)
                .await?;
            println!("source ICS ajoutée : {name}");
        }
        SourceCmd::List => {
            let rows: Vec<Source> = sqlx::query_as("SELECT * FROM sources ORDER BY id")
                .fetch_all(&pool)
                .await?;
            if rows.is_empty() {
                println!("aucune source");
            }
            for s in rows {
                println!(
                    "{:>3}  {:<10} {:<24} enabled={} last={} {}",
                    s.id,
                    s.kind,
                    s.name,
                    s.enabled,
                    s.last_status.as_deref().unwrap_or("-"),
                    s.last_sync_at.as_deref().unwrap_or("jamais")
                );
            }
        }
        SourceCmd::Kinds => {
            for (kind, description) in helix_ingest::KINDS {
                println!("{kind:<10} {description}");
            }
        }
    }
    Ok(())
}

async fn sync(source: Option<i64>, quiet: bool) -> Result<()> {
    let cfg = Arc::new(Config::load()?);
    let pool = db::connect(&cfg).await?;
    let (tx, _) = broadcast::channel(16);
    let notifier = Notifier::new(cfg.notifications.clone());
    let engine = Engine::new(cfg.clone(), pool.clone(), notifier, tx);

    let outcomes = if let Some(id) = source {
        let s: Source = sqlx::query_as("SELECT * FROM sources WHERE id = ?")
            .bind(id)
            .fetch_optional(&pool)
            .await?
            .with_context(|| format!("source {id} introuvable"))?;
        vec![(s.name.clone(), engine.sync_source(&s).await)]
    } else {
        engine.sync_all().await
    };

    for (name, o) in outcomes {
        if quiet {
            println!("{name}: +{} ~{} ={} !{}", o.new, o.updated, o.skipped, o.failed);
        } else {
            println!(
                "{name}: nouveaux={} mis à jour={} inchangés={} échecs={}{}",
                o.new,
                o.updated,
                o.skipped,
                o.failed,
                o.error.map(|e| format!(" erreur={e}")).unwrap_or_default()
            );
        }
    }
    Ok(())
}

async fn doctor() -> Result<()> {
    let cfg = Config::load()?;
    println!("config      : {}", Config::config_path().display());
    println!("data dir    : {}", cfg.paths.data_dir.display());
    println!("database    : {}", cfg.db_path().display());
    println!("bind        : {}", cfg.bind_addr());
    println!("base url    : {}", cfg.server.base_url);
    println!("timezone    : {}", cfg.calendar.timezone);
    println!("sync        : every {} h", cfg.sync.interval_hours);
    println!(
        "calendar    : {}/cal/{}/helix.ics",
        cfg.server.base_url.trim_end_matches('/'),
        cfg.calendar.token
    );
    println!(
        "ntfy        : {}",
        if cfg.notifications.ntfy_topic.is_empty() {
            "not configured".to_string()
        } else {
            format!("{}/{}", cfg.notifications.ntfy_url, cfg.notifications.ntfy_topic)
        }
    );

    let pool = db::connect(&cfg).await?;
    let users = helix_core::auth::user_count(&pool).await?;
    let items: (i64,) = sqlx::query_as("SELECT count(*) FROM items").fetch_one(&pool).await?;
    let events: (i64,) = sqlx::query_as("SELECT count(*) FROM events").fetch_one(&pool).await?;
    let docs: (i64,) = sqlx::query_as("SELECT count(*) FROM documents").fetch_one(&pool).await?;
    let sources: (i64,) = sqlx::query_as("SELECT count(*) FROM sources").fetch_one(&pool).await?;
    println!(
        "users={users} items={} events={} documents={} sources={} (now {})",
        items.0,
        events.0,
        docs.0,
        sources.0,
        Utc::now().format("%Y-%m-%d %H:%M UTC")
    );
    Ok(())
}
