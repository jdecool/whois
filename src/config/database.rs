use laravel::config::database::{ConnectionConfig, Database, SqliteOptions};
use laravel::config::{self, Env};

/// A SQLite file in the working directory, unless `DB_CONNECTION` or `DATABASE_URL` say otherwise.
#[config::section]
fn database(env: &Env) -> Database {
    let mut database = Database {
        default: env
            .get("DB_CONNECTION")
            .unwrap_or_else(|| "sqlite".to_owned()),
        ..Database::default()
    };
    database
        .add_connection(
            "sqlite",
            ConnectionConfig::sqlite(
                SqliteOptions::new()
                    .filename("whois.sqlite")
                    .create_if_missing(true),
            ),
        )
        .apply_env(env);
    database
}
