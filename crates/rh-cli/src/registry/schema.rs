use std::{
    env, fs,
    path::{Path, PathBuf},
};

use rusqlite::{Connection, TransactionBehavior, params};

use crate::{Error, Result};

const MIGRATIONS: &[(i64, &str, &str)] = &[
    (
        1,
        "app_registry",
        r#"
        CREATE TABLE apps (
            id TEXT PRIMARY KEY NOT NULL,
            name TEXT NOT NULL COLLATE NOCASE UNIQUE,
            provider TEXT NOT NULL CHECK (provider IN ('runninghub')),
            kind TEXT NOT NULL CHECK (kind IN ('ai_app')),
            remote_id TEXT NOT NULL CHECK (length(trim(remote_id)) > 0),
            source_url TEXT NOT NULL DEFAULT '',
            description TEXT NOT NULL DEFAULT '',
            active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
            max_concurrency INTEGER NOT NULL DEFAULT 1 CHECK (max_concurrency > 0),
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            UNIQUE (provider, remote_id)
        );

        CREATE TABLE app_parameters (
            app_id TEXT NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
            ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
            name TEXT NOT NULL COLLATE NOCASE CHECK (length(trim(name)) > 0),
            node_id TEXT NOT NULL CHECK (length(trim(node_id)) > 0),
            field_name TEXT NOT NULL CHECK (length(trim(field_name)) > 0),
            parameter_type TEXT NOT NULL CHECK (
                parameter_type IN ('file', 'string', 'integer', 'float', 'boolean', 'select')
            ),
            required INTEGER NOT NULL CHECK (required IN (0, 1)),
            default_value TEXT CHECK (default_value IS NULL OR json_valid(default_value)),
            description TEXT NOT NULL DEFAULT '',
            allowed_values TEXT NOT NULL DEFAULT '[]' CHECK (
                json_valid(allowed_values) AND json_type(allowed_values) = 'array'
            ),
            active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
            PRIMARY KEY (app_id, ordinal),
            UNIQUE (app_id, name),
            UNIQUE (app_id, node_id, field_name)
        );
        "#,
    ),
    (
        2,
        "executions",
        r#"
        CREATE TABLE executions (
            id TEXT PRIMARY KEY NOT NULL,
            app_id TEXT NOT NULL REFERENCES apps(id) ON DELETE RESTRICT,
            task_id TEXT,
            status TEXT NOT NULL CHECK (length(trim(status)) > 0),
            input_parameters TEXT NOT NULL CHECK (
                json_valid(input_parameters) AND json_type(input_parameters) = 'object'
            ),
            cost TEXT,
            duration_ms INTEGER CHECK (duration_ms IS NULL OR duration_ms >= 0),
            error TEXT,
            started_at INTEGER,
            finished_at INTEGER,
            created_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now')),
            updated_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
        );

        CREATE INDEX executions_by_app ON executions(app_id);

        CREATE TABLE execution_outputs (
            execution_id TEXT NOT NULL REFERENCES executions(id) ON DELETE CASCADE,
            ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
            path TEXT NOT NULL CHECK (length(trim(path)) > 0),
            PRIMARY KEY (execution_id, ordinal)
        );
        "#,
    ),
    (
        3,
        "parameter_provenance",
        r#"
        ALTER TABLE app_parameters ADD COLUMN remote_default TEXT CHECK (
            remote_default IS NULL OR json_valid(remote_default)
        );
        ALTER TABLE app_parameters ADD COLUMN media_kind TEXT CHECK (
            media_kind IS NULL OR media_kind IN ('image', 'video', 'audio', 'file')
        );

        UPDATE app_parameters
        SET media_kind = CASE
            WHEN lower(field_name) LIKE '%video%' THEN 'video'
            WHEN lower(field_name) LIKE '%image%' THEN 'image'
            WHEN lower(field_name) LIKE '%audio%' THEN 'audio'
            ELSE 'file'
        END
        WHERE parameter_type = 'file';

        UPDATE app_parameters
        SET remote_default = default_value,
            default_value = NULL
        WHERE parameter_type = 'file'
          AND default_value IS NOT NULL
          AND json_type(default_value) = 'text'
          AND instr(json_extract(default_value, '$'), '/') = 0
          AND instr(json_extract(default_value, '$'), '\') = 0
          AND instr(json_extract(default_value, '$'), ':') = 0
          AND substr(json_extract(default_value, '$'), 1, 1) NOT IN ('.', '~');
        "#,
    ),
];

/// Default SQLite path relative to the current project directory.
pub const DEFAULT_DATABASE_PATH: &str = ".rh/rh.sqlite3";

/// Environment variable that overrides the local registry path.
pub const DATABASE_PATH_ENV: &str = "RH_DATABASE_PATH";

pub(super) fn open(path: &Path) -> Result<Connection> {
    let path = std::path::absolute(path)?;
    if let Some(parent) = path
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
    {
        fs::create_dir_all(parent)?;
    }
    let mut connection = Connection::open(&path).map_err(database_error)?;
    connection
        .busy_timeout(std::time::Duration::from_secs(5))
        .map_err(database_error)?;
    connection
        .query_row("PRAGMA journal_mode = WAL", [], |_| Ok(()))
        .map_err(database_error)?;
    connection
        .pragma_update(None, "foreign_keys", true)
        .map_err(database_error)?;
    migrate(&mut connection)?;
    Ok(connection)
}

/// Resolve the registry path from CLI override, environment, or project default.
///
/// # Errors
///
/// Returns an I/O error when the current directory cannot be read or the
/// resolved absolute path is invalid.
pub fn configured_database_path(explicit: Option<&Path>) -> Result<PathBuf> {
    resolve_database_path(
        explicit,
        env::var_os(DATABASE_PATH_ENV)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
            .as_deref(),
        &env::current_dir()?,
    )
}

fn resolve_database_path(
    explicit: Option<&Path>,
    environment: Option<&Path>,
    current_dir: &Path,
) -> Result<PathBuf> {
    let configured = explicit
        .or(environment)
        .unwrap_or_else(|| Path::new(DEFAULT_DATABASE_PATH));
    let path = if configured.is_absolute() {
        configured.to_owned()
    } else {
        current_dir.join(configured)
    };
    Ok(std::path::absolute(path)?)
}

fn migrate(connection: &mut Connection) -> Result<()> {
    connection
        .execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS schema_migrations (
                version INTEGER PRIMARY KEY NOT NULL,
                name TEXT NOT NULL UNIQUE,
                applied_at TEXT NOT NULL DEFAULT (strftime('%Y-%m-%dT%H:%M:%fZ', 'now'))
            );
            "#,
        )
        .map_err(database_error)?;
    let transaction = connection
        .transaction_with_behavior(TransactionBehavior::Immediate)
        .map_err(database_error)?;
    let applied = {
        let mut statement = transaction
            .prepare("SELECT version FROM schema_migrations ORDER BY version")
            .map_err(database_error)?;
        statement
            .query_map([], |row| row.get::<_, i64>(0))
            .map_err(database_error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(database_error)?
    };
    let latest = MIGRATIONS.last().map_or(0, |(version, _, _)| *version);
    if applied.iter().any(|version| *version > latest) {
        return Err(Error::new(
            "DATABASE_ERROR",
            "注册库版本高于当前程序支持版本",
        ));
    }
    for (version, name, sql) in MIGRATIONS {
        if applied.contains(version) {
            continue;
        }
        transaction.execute_batch(sql).map_err(database_error)?;
        transaction
            .execute(
                "INSERT INTO schema_migrations (version, name) VALUES (?1, ?2)",
                params![version, name],
            )
            .map_err(database_error)?;
    }
    transaction.commit().map_err(database_error)
}

pub(super) fn database_error(error: rusqlite::Error) -> Error {
    Error::new("DATABASE_ERROR", error.to_string())
}

pub(super) fn json_error(error: serde_json::Error) -> Error {
    Error::new("DATABASE_ERROR", error.to_string())
}
