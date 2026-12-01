// sqlx::migrate! embeds the files at compile time; without this, an incremental
// build misses a newly added migration.
fn main() {
    println!("cargo:rerun-if-changed=migrations");
}
