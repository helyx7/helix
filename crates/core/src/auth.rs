use anyhow::{Result, anyhow};
use argon2::Argon2;
use argon2::password_hash::rand_core::OsRng;
use argon2::password_hash::{PasswordHash, PasswordHasher, PasswordVerifier, SaltString};
use sha2::{Digest, Sha256};
use sqlx::SqlitePool;

use crate::models::User;

pub fn hash_password(password: &str) -> Result<String> {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default()
        .hash_password(password.as_bytes(), &salt)
        .map(|h| h.to_string())
        .map_err(|e| anyhow!("hashing password: {e}"))
}

pub fn verify_password(hash: &str, password: &str) -> bool {
    let Ok(parsed) = PasswordHash::new(hash) else {
        return false;
    };
    Argon2::default()
        .verify_password(password.as_bytes(), &parsed)
        .is_ok()
}

pub fn new_token() -> String {
    crate::config::random_hex(32)
}

pub fn token_hash(token: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(token.as_bytes());
    hex::encode(hasher.finalize())
}

pub async fn create_user(pool: &SqlitePool, username: &str, password: &str) -> Result<User> {
    if password.chars().count() < 8 {
        return Err(anyhow!("le mot de passe doit faire au moins 8 caractères"));
    }
    let hash = hash_password(password)?;
    let id = sqlx::query(
        "INSERT INTO users (username, password_hash, created_at)
         VALUES (?, ?, strftime('%Y-%m-%dT%H:%M:%SZ','now'))",
    )
    .bind(username)
    .bind(hash)
    .execute(pool)
    .await?
    .last_insert_rowid();

    get_user(pool, id)
        .await?
        .ok_or_else(|| anyhow!("user vanished"))
}

pub async fn get_user(pool: &SqlitePool, id: i64) -> Result<Option<User>> {
    Ok(
        sqlx::query_as::<_, User>("SELECT * FROM users WHERE id = ?")
            .bind(id)
            .fetch_optional(pool)
            .await?,
    )
}

pub async fn find_user(pool: &SqlitePool, username: &str) -> Result<Option<User>> {
    Ok(
        sqlx::query_as::<_, User>("SELECT * FROM users WHERE username = ?")
            .bind(username)
            .fetch_optional(pool)
            .await?,
    )
}

pub async fn create_session(pool: &SqlitePool, user_id: i64, hours: i64) -> Result<String> {
    let token = new_token();
    let hash = token_hash(&token);
    sqlx::query(
        "INSERT INTO sessions (token_hash, user_id, created_at, expires_at)
         VALUES (?, ?, strftime('%Y-%m-%dT%H:%M:%SZ','now'),
                 strftime('%Y-%m-%dT%H:%M:%SZ','now', ?))",
    )
    .bind(hash)
    .bind(user_id)
    .bind(format!("+{hours} hours"))
    .execute(pool)
    .await?;
    Ok(token)
}

pub async fn user_for_session(pool: &SqlitePool, token: &str) -> Result<Option<User>> {
    let hash = token_hash(token);
    let row = sqlx::query_as::<_, User>(
        "SELECT u.* FROM users u
         JOIN sessions s ON s.user_id = u.id
         WHERE s.token_hash = ? AND s.expires_at > strftime('%Y-%m-%dT%H:%M:%SZ','now')",
    )
    .bind(hash)
    .fetch_optional(pool)
    .await?;
    Ok(row)
}

pub async fn delete_session(pool: &SqlitePool, token: &str) -> Result<()> {
    sqlx::query("DELETE FROM sessions WHERE token_hash = ?")
        .bind(token_hash(token))
        .execute(pool)
        .await?;
    Ok(())
}

/// Create the agent token (read-only, GET/HEAD only). Replaces any previous one.
pub async fn create_agent_token(pool: &SqlitePool) -> Result<String> {
    let token = new_token();
    let mut tx = pool.begin().await?;
    sqlx::query("DELETE FROM agent_tokens")
        .execute(&mut *tx)
        .await?;
    sqlx::query("INSERT INTO agent_tokens (token_hash) VALUES (?)")
        .bind(token_hash(&token))
        .execute(&mut *tx)
        .await?;
    tx.commit().await?;
    Ok(token)
}

pub async fn revoke_agent_tokens(pool: &SqlitePool) -> Result<u64> {
    Ok(sqlx::query("DELETE FROM agent_tokens")
        .execute(pool)
        .await?
        .rows_affected())
}

pub async fn agent_token_valid(pool: &SqlitePool, token: &str) -> Result<bool> {
    let row: Option<(i64,)> = sqlx::query_as("SELECT 1 FROM agent_tokens WHERE token_hash = ?")
        .bind(token_hash(token))
        .fetch_optional(pool)
        .await?;
    Ok(row.is_some())
}

/// The single local account. Agent requests act as it, read-only.
pub async fn sole_user(pool: &SqlitePool) -> Result<Option<User>> {
    Ok(
        sqlx::query_as::<_, User>("SELECT * FROM users ORDER BY id LIMIT 1")
            .fetch_optional(pool)
            .await?,
    )
}

pub async fn purge_expired_sessions(pool: &SqlitePool) -> Result<u64> {
    let r = sqlx::query(
        "DELETE FROM sessions WHERE expires_at <= strftime('%Y-%m-%dT%H:%M:%SZ','now')",
    )
    .execute(pool)
    .await?;
    Ok(r.rows_affected())
}

pub async fn user_count(pool: &SqlitePool) -> Result<i64> {
    let row: (i64,) = sqlx::query_as("SELECT count(*) FROM users")
        .fetch_one(pool)
        .await?;
    Ok(row.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn create_user_stores_an_argon2id_hash_never_the_password() {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        let password = "correct-horse-battery";
        let user = create_user(&pool, "admin", password).await.unwrap();
        let (stored,): (String,) = sqlx::query_as("SELECT password_hash FROM users WHERE id = ?")
            .bind(user.id)
            .fetch_one(&pool)
            .await
            .unwrap();
        assert!(stored.starts_with("$argon2id$"), "stored: {stored}");
        assert!(!stored.contains(password), "plain password in users row");
        assert!(verify_password(&stored, password));
        assert!(!verify_password(&stored, "wrong-password"));
    }

    async fn memory_pool() -> SqlitePool {
        let pool = sqlx::sqlite::SqlitePoolOptions::new()
            .max_connections(1)
            .connect("sqlite::memory:")
            .await
            .unwrap();
        sqlx::migrate!("./migrations").run(&pool).await.unwrap();
        pool
    }

    #[tokio::test]
    async fn password_length_counts_characters_not_bytes() {
        let pool = memory_pool().await;
        // 8 accented letters: 16 bytes, 8 characters: accepted.
        create_user(&pool, "ok", "éèàçùöüä").await.unwrap();
        // 7 accented letters: 14 bytes, 7 characters: refused.
        let err = create_user(&pool, "short", "éèàçùöü").await.unwrap_err();
        assert!(err.to_string().contains("8 caractères"), "{err}");
    }
}
