use std::path::Path;

use laravel::Application;
use laravel::foundation::ApplicationBuilder;

/// The application that `#[laravel::test]` gives each test.
pub fn create() -> Application {
    configure().create()
}

/// The application with a migrated database whose writes each test rolls back.
pub fn configure() -> ApplicationBuilder {
    // In memory, each test migrates a database of its own: numbered file copies are shared between
    // tests, and a test could reuse one before the previous test's rollback released it.
    with_database_url("sqlite::memory:").refresh_database()
}

/// The application with its database in the SQLite file at `path`, whatever `.env` says.
pub fn with_database(path: &Path) -> ApplicationBuilder {
    with_database_url(&format!("sqlite://{}?mode=rwc", path.display()))
}

fn with_database_url(url: &str) -> ApplicationBuilder {
    crate::configure()
        .for_testing(env!("CARGO_MANIFEST_DIR"))
        .with_env("APP_URL", "http://127.0.0.1:8000")
        .with_env("CACHE_STORE", "memory")
        .with_env("DATABASE_URL", url)
}
