use crate::{Error, Result};
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde::Serialize;
use serde_json::Value;
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use uuid::Uuid;

pub const DEFAULT_DATABASE_PATH: &str = ".rh/rh.sqlite3";
pub const DATABASE_PATH_ENV: &str = "RH_DATABASE_PATH";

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
];

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    RunningHub,
}

impl Provider {
    fn as_str(self) -> &'static str {
        match self {
            Self::RunningHub => "runninghub",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AppKind {
    AiApp,
}

impl AppKind {
    fn as_str(self) -> &'static str {
        match self {
            Self::AiApp => "ai_app",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParameterType {
    File,
    String,
    Integer,
    Float,
    Boolean,
    Select,
}

impl ParameterType {
    fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::String => "string",
            Self::Integer => "integer",
            Self::Float => "float",
            Self::Boolean => "boolean",
            Self::Select => "select",
        }
    }

    fn parse(value: &str) -> Result<Self> {
        match value {
            "file" => Ok(Self::File),
            "string" => Ok(Self::String),
            "integer" => Ok(Self::Integer),
            "float" => Ok(Self::Float),
            "boolean" => Ok(Self::Boolean),
            "select" => Ok(Self::Select),
            _ => Err(Error::new("DATABASE_ERROR", "注册库包含未知参数类型")),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppParameter {
    pub name: String,
    pub node_id: String,
    pub field_name: String,
    pub parameter_type: ParameterType,
    pub required: bool,
    pub default_value: Option<Value>,
    pub description: String,
    pub allowed_values: Vec<Value>,
    pub active: bool,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct App {
    pub id: String,
    pub name: String,
    pub provider: Provider,
    pub kind: AppKind,
    pub remote_id: String,
    pub source_url: String,
    pub description: String,
    pub active: bool,
    pub max_concurrency: u32,
    pub parameters: Vec<AppParameter>,
}

impl App {
    pub fn new(name: impl Into<String>, remote_id: impl Into<String>) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            name: name.into(),
            provider: Provider::RunningHub,
            kind: AppKind::AiApp,
            remote_id: remote_id.into(),
            source_url: String::new(),
            description: String::new(),
            active: true,
            max_concurrency: 1,
            parameters: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Execution {
    pub id: String,
    pub app_id: String,
    pub task_id: Option<String>,
    pub status: String,
    pub input_parameters: Value,
    pub outputs: Vec<String>,
    pub cost: Option<String>,
    pub duration_ms: Option<i64>,
    pub error: Option<String>,
    pub started_at: Option<i64>,
    pub finished_at: Option<i64>,
}

impl Execution {
    pub fn new(app_id: impl Into<String>, input_parameters: Value) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            app_id: app_id.into(),
            task_id: None,
            status: "pending".into(),
            input_parameters,
            outputs: Vec::new(),
            cost: None,
            duration_ms: None,
            error: None,
            started_at: None,
            finished_at: None,
        }
    }
}

pub struct Registry {
    connection: Connection,
    path: PathBuf,
}

impl Registry {
    pub fn resolve_parameters(
        &self,
        app: &App,
        overrides: &[(String, Value)],
    ) -> Result<Vec<(AppParameter, Value)>> {
        let mut values = std::collections::HashMap::new();
        for parameter in app.parameters.iter().filter(|p| p.active) {
            if let Some(value) = &parameter.default_value {
                values.insert(parameter.name.clone(), value.clone());
            }
        }
        for (name, value) in overrides {
            values.insert(name.clone(), value.clone());
        }
        let mut resolved = Vec::new();
        for parameter in app.parameters.iter().filter(|p| p.active) {
            let value = values.get(&parameter.name).cloned();
            let Some(value) = value else {
                if parameter.required {
                    return Err(Error::new(
                        "MISSING_PARAMETER",
                        format!("缺少必填参数：{}", parameter.name),
                    ));
                }
                continue;
            };
            validate_parameter(parameter, &value)?;
            resolved.push((parameter.clone(), value));
        }
        for (name, _) in overrides {
            match app
                .parameters
                .iter()
                .find(|parameter| parameter.name == *name)
            {
                None => {
                    return Err(Error::new("UNKNOWN_PARAMETER", format!("未知参数：{name}")));
                }
                Some(parameter) if !parameter.active => {
                    return Err(Error::new(
                        "INACTIVE_PARAMETER",
                        format!("参数已从远端删除并禁用：{name}"),
                    ));
                }
                Some(_) => {}
            }
        }
        Ok(resolved)
    }

    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = std::path::absolute(path.as_ref())?;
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
        Ok(Self { connection, path })
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    pub fn set_defaults(&mut self, app_id: &str, values: &[(String, Value)]) -> Result<App> {
        let mut app = self
            .app(app_id)?
            .ok_or_else(|| Error::new("APP_NOT_FOUND", "未找到已注册应用"))?;
        for (name, value) in values {
            let parameter = app
                .parameters
                .iter_mut()
                .find(|p| p.name == *name)
                .ok_or_else(|| Error::new("UNKNOWN_PARAMETER", format!("未知参数：{name}")))?;
            validate_parameter(parameter, value)?;
            parameter.default_value = Some(value.clone());
        }
        self.upsert_app(&app)?;
        Ok(app)
    }

    pub fn set_app_active(&mut self, app_id: &str, active: bool) -> Result<App> {
        let mut app = self
            .app(app_id)?
            .ok_or_else(|| Error::new("APP_NOT_FOUND", "未找到已注册应用"))?;
        app.active = active;
        self.upsert_app(&app)?;
        Ok(app)
    }

    pub fn set_max_concurrency(&mut self, app_id: &str, max_concurrency: u32) -> Result<App> {
        if max_concurrency == 0 {
            return Err(Error::new("INVALID_CONCURRENCY", "应用并发上限必须大于 0"));
        }
        let mut app = self
            .app(app_id)?
            .ok_or_else(|| Error::new("APP_NOT_FOUND", "未找到已注册应用"))?;
        app.max_concurrency = max_concurrency;
        self.upsert_app(&app)?;
        Ok(app)
    }

    pub fn upsert_app(&mut self, app: &App) -> Result<()> {
        for parameter in &app.parameters {
            if let Some(value) = &parameter.default_value {
                reject_api_keys(value)?;
            }
            for value in &parameter.allowed_values {
                reject_api_keys(value)?;
            }
        }
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(database_error)?;
        transaction
            .execute(
                r#"
                INSERT INTO apps (
                    id, name, provider, kind, remote_id, source_url, description,
                    active, max_concurrency
                ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9)
                ON CONFLICT (id) DO UPDATE SET
                    name = excluded.name,
                    provider = excluded.provider,
                    kind = excluded.kind,
                    remote_id = excluded.remote_id,
                    source_url = excluded.source_url,
                    description = excluded.description,
                    active = excluded.active,
                    max_concurrency = excluded.max_concurrency,
                    updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
                "#,
                params![
                    app.id,
                    app.name,
                    app.provider.as_str(),
                    app.kind.as_str(),
                    app.remote_id,
                    app.source_url,
                    app.description,
                    app.active,
                    app.max_concurrency,
                ],
            )
            .map_err(database_error)?;
        transaction
            .execute("DELETE FROM app_parameters WHERE app_id = ?1", [&app.id])
            .map_err(database_error)?;
        for (ordinal, parameter) in app.parameters.iter().enumerate() {
            let default_value = parameter
                .default_value
                .as_ref()
                .map(serde_json::to_string)
                .transpose()
                .map_err(json_error)?;
            let allowed_values =
                serde_json::to_string(&parameter.allowed_values).map_err(json_error)?;
            transaction
                .execute(
                    r#"
                    INSERT INTO app_parameters (
                        app_id, ordinal, name, node_id, field_name, parameter_type,
                        required, default_value, description, allowed_values, active
                    ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11)
                    "#,
                    params![
                        app.id,
                        ordinal,
                        parameter.name,
                        parameter.node_id,
                        parameter.field_name,
                        parameter.parameter_type.as_str(),
                        parameter.required,
                        default_value,
                        parameter.description,
                        allowed_values,
                        parameter.active,
                    ],
                )
                .map_err(database_error)?;
        }
        transaction.commit().map_err(database_error)
    }

    pub fn import_app(&mut self, mut app: App) -> Result<(App, bool)> {
        let by_remote = self.app_by_remote_id(&app.remote_id)?;
        let by_name = self.app_by_name(&app.name)?;
        let existing = match (by_remote, by_name) {
            (Some(remote), Some(name)) if remote.id != name.id => {
                return Err(Error::new(
                    "APP_CONFLICT",
                    "应用名称与远程应用 ID 分别属于两个已注册应用",
                ));
            }
            (Some(app), _) | (_, Some(app)) => Some(app),
            (None, None) => None,
        };
        let created = existing.is_none();
        if let Some(existing) = existing {
            app.id = existing.id;
            app.active = existing.active;
            app.max_concurrency = existing.max_concurrency;
        }
        self.upsert_app(&app)?;
        Ok((app, created))
    }

    pub fn list_apps(&self) -> Result<Vec<App>> {
        let mut statement = self
            .connection
            .prepare("SELECT id FROM apps ORDER BY name COLLATE NOCASE, id")
            .map_err(database_error)?;
        let ids = statement
            .query_map([], |row| row.get::<_, String>(0))
            .map_err(database_error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(database_error)?;
        ids.into_iter()
            .map(|id| {
                self.app(&id)?
                    .ok_or_else(|| Error::new("DATABASE_ERROR", "注册库中的应用记录丢失"))
            })
            .collect()
    }

    pub fn app_by_name(&self, name: &str) -> Result<Option<App>> {
        self.app_by("name", name)
    }

    pub fn app_by_remote_id(&self, remote_id: &str) -> Result<Option<App>> {
        self.app_by("remote_id", remote_id)
    }

    fn app_by(&self, column: &str, value: &str) -> Result<Option<App>> {
        let sql = format!("SELECT id FROM apps WHERE {column} = ?1");
        let id = self
            .connection
            .query_row(&sql, [value], |row| row.get::<_, String>(0))
            .optional()
            .map_err(database_error)?;
        id.map(|id| {
            self.app(&id)?
                .ok_or_else(|| Error::new("DATABASE_ERROR", "注册库中的应用记录丢失"))
        })
        .transpose()
    }

    pub fn app(&self, id: &str) -> Result<Option<App>> {
        let row = self
            .connection
            .query_row(
                r#"
                SELECT id, name, provider, kind, remote_id, source_url, description,
                       active, max_concurrency
                FROM apps WHERE id = ?1
                "#,
                [id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, String>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, String>(5)?,
                        row.get::<_, String>(6)?,
                        row.get::<_, bool>(7)?,
                        row.get::<_, u32>(8)?,
                    ))
                },
            )
            .optional()
            .map_err(database_error)?;
        let Some((
            id,
            name,
            provider,
            kind,
            remote_id,
            source_url,
            description,
            active,
            max_concurrency,
        )) = row
        else {
            return Ok(None);
        };
        if provider != Provider::RunningHub.as_str() || kind != AppKind::AiApp.as_str() {
            return Err(Error::new("DATABASE_ERROR", "注册库包含未知应用类型"));
        }

        let mut statement = self
            .connection
            .prepare(
                r#"
                SELECT name, node_id, field_name, parameter_type, required,
                       default_value, description, allowed_values, active
                FROM app_parameters WHERE app_id = ?1 ORDER BY ordinal
                "#,
            )
            .map_err(database_error)?;
        let parameters = statement
            .query_map([&id], |row| {
                Ok((
                    row.get::<_, String>(0)?,
                    row.get::<_, String>(1)?,
                    row.get::<_, String>(2)?,
                    row.get::<_, String>(3)?,
                    row.get::<_, bool>(4)?,
                    row.get::<_, Option<String>>(5)?,
                    row.get::<_, String>(6)?,
                    row.get::<_, String>(7)?,
                    row.get::<_, bool>(8)?,
                ))
            })
            .map_err(database_error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(database_error)?;
        let parameters = parameters
            .into_iter()
            .map(
                |(
                    name,
                    node_id,
                    field_name,
                    parameter_type,
                    required,
                    default_value,
                    description,
                    allowed_values,
                    active,
                )| {
                    Ok(AppParameter {
                        name,
                        node_id,
                        field_name,
                        parameter_type: ParameterType::parse(&parameter_type)?,
                        required,
                        default_value: default_value
                            .map(|value| serde_json::from_str(&value))
                            .transpose()
                            .map_err(json_error)?,
                        description,
                        allowed_values: serde_json::from_str(&allowed_values)
                            .map_err(json_error)?,
                        active,
                    })
                },
            )
            .collect::<Result<Vec<_>>>()?;

        Ok(Some(App {
            id,
            name,
            provider: Provider::RunningHub,
            kind: AppKind::AiApp,
            remote_id,
            source_url,
            description,
            active,
            max_concurrency,
            parameters,
        }))
    }

    pub fn upsert_execution(&mut self, execution: &Execution) -> Result<()> {
        reject_api_keys(&execution.input_parameters)?;
        let input_parameters =
            serde_json::to_string(&execution.input_parameters).map_err(json_error)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(database_error)?;
        write_execution(&transaction, execution, &input_parameters)?;
        transaction.commit().map_err(database_error)
    }

    pub fn reserve_execution(
        &mut self,
        execution: &Execution,
        max_concurrency_override: Option<u32>,
    ) -> Result<()> {
        reject_api_keys(&execution.input_parameters)?;
        let input_parameters =
            serde_json::to_string(&execution.input_parameters).map_err(json_error)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(database_error)?;
        check_execution_capacity(&transaction, &execution.app_id, max_concurrency_override)?;
        write_execution(&transaction, execution, &input_parameters)?;
        transaction.commit().map_err(database_error)
    }

    pub fn ensure_execution_capacity(
        &self,
        app_id: &str,
        max_concurrency_override: Option<u32>,
    ) -> Result<()> {
        check_execution_capacity(&self.connection, app_id, max_concurrency_override)
    }

    pub fn list_executions(&self, app_id: &str) -> Result<Vec<Execution>> {
        let mut statement = self
            .connection
            .prepare(
                "SELECT id FROM executions WHERE app_id = ?1 ORDER BY created_at DESC, rowid DESC",
            )
            .map_err(database_error)?;
        let ids = statement
            .query_map([app_id], |row| row.get::<_, String>(0))
            .map_err(database_error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(database_error)?;
        ids.into_iter()
            .map(|id| {
                self.execution(&id)?
                    .ok_or_else(|| Error::new("DATABASE_ERROR", "注册库中的执行记录丢失"))
            })
            .collect()
    }

    pub fn execution_by_task_id(&self, task_id: &str) -> Result<Option<Execution>> {
        let id = self
            .connection
            .query_row(
                r#"
                SELECT id FROM executions
                WHERE task_id = ?1
                ORDER BY created_at DESC, rowid DESC
                LIMIT 1
                "#,
                [task_id],
                |row| row.get::<_, String>(0),
            )
            .optional()
            .map_err(database_error)?;
        id.map(|id| {
            self.execution(&id)?
                .ok_or_else(|| Error::new("DATABASE_ERROR", "注册库中的执行记录丢失"))
        })
        .transpose()
    }

    pub fn execution(&self, id: &str) -> Result<Option<Execution>> {
        let row = self
            .connection
            .query_row(
                r#"
                SELECT id, app_id, task_id, status, input_parameters, cost, duration_ms,
                       error, started_at, finished_at
                FROM executions WHERE id = ?1
                "#,
                [id],
                |row| {
                    Ok((
                        row.get::<_, String>(0)?,
                        row.get::<_, String>(1)?,
                        row.get::<_, Option<String>>(2)?,
                        row.get::<_, String>(3)?,
                        row.get::<_, String>(4)?,
                        row.get::<_, Option<String>>(5)?,
                        row.get::<_, Option<i64>>(6)?,
                        row.get::<_, Option<String>>(7)?,
                        row.get::<_, Option<i64>>(8)?,
                        row.get::<_, Option<i64>>(9)?,
                    ))
                },
            )
            .optional()
            .map_err(database_error)?;
        let Some((
            id,
            app_id,
            task_id,
            status,
            input_parameters,
            cost,
            duration_ms,
            error,
            started_at,
            finished_at,
        )) = row
        else {
            return Ok(None);
        };
        let input_parameters = serde_json::from_str(&input_parameters).map_err(json_error)?;
        let mut statement = self
            .connection
            .prepare("SELECT path FROM execution_outputs WHERE execution_id = ?1 ORDER BY ordinal")
            .map_err(database_error)?;
        let outputs = statement
            .query_map([&id], |row| row.get::<_, String>(0))
            .map_err(database_error)?
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(database_error)?;

        Ok(Some(Execution {
            id,
            app_id,
            task_id,
            status,
            input_parameters,
            outputs,
            cost,
            duration_ms,
            error,
            started_at,
            finished_at,
        }))
    }
}

fn check_execution_capacity(
    connection: &Connection,
    app_id: &str,
    max_concurrency_override: Option<u32>,
) -> Result<()> {
    if max_concurrency_override == Some(0) {
        return Err(Error::new("INVALID_CONCURRENCY", "应用并发上限必须大于 0"));
    }
    let app = connection
        .query_row(
            "SELECT active, max_concurrency FROM apps WHERE id = ?1",
            [app_id],
            |row| Ok((row.get::<_, bool>(0)?, row.get::<_, u32>(1)?)),
        )
        .optional()
        .map_err(database_error)?
        .ok_or_else(|| Error::new("APP_NOT_FOUND", "未找到已注册应用"))?;
    if !app.0 {
        return Err(Error::new(
            "APP_INACTIVE",
            "应用已软删除，请先执行 registry restore",
        ));
    }
    let limit = max_concurrency_override.unwrap_or(app.1);
    let running = connection
        .query_row(
            r#"
            SELECT COUNT(*) FROM executions
            WHERE app_id = ?1 AND status IN ('pending', 'submitted', 'running')
            "#,
            [app_id],
            |row| row.get::<_, i64>(0),
        )
        .map_err(database_error)?;
    if running >= i64::from(limit) {
        let mut error = Error::new(
            "CONCURRENCY_LIMIT",
            format!("应用已有 {running} 个运行中任务，达到并发上限 {limit}"),
        );
        error.detail = serde_json::json!({
            "app_id": app_id,
            "running": running,
            "limit": limit,
        });
        return Err(error);
    }
    Ok(())
}

fn write_execution(
    transaction: &rusqlite::Transaction<'_>,
    execution: &Execution,
    input_parameters: &str,
) -> Result<()> {
    transaction
        .execute(
            r#"
            INSERT INTO executions (
                id, app_id, task_id, status, input_parameters, cost, duration_ms,
                error, started_at, finished_at
            ) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
            ON CONFLICT (id) DO UPDATE SET
                app_id = excluded.app_id,
                task_id = excluded.task_id,
                status = excluded.status,
                input_parameters = excluded.input_parameters,
                cost = excluded.cost,
                duration_ms = excluded.duration_ms,
                error = excluded.error,
                started_at = excluded.started_at,
                finished_at = excluded.finished_at,
                updated_at = strftime('%Y-%m-%dT%H:%M:%fZ', 'now')
            "#,
            params![
                execution.id,
                execution.app_id,
                execution.task_id,
                execution.status,
                input_parameters,
                execution.cost,
                execution.duration_ms,
                execution.error,
                execution.started_at,
                execution.finished_at,
            ],
        )
        .map_err(database_error)?;
    transaction
        .execute(
            "DELETE FROM execution_outputs WHERE execution_id = ?1",
            [&execution.id],
        )
        .map_err(database_error)?;
    for (ordinal, path) in execution.outputs.iter().enumerate() {
        transaction
            .execute(
                "INSERT INTO execution_outputs (execution_id, ordinal, path) VALUES (?1, ?2, ?3)",
                params![execution.id, ordinal, path],
            )
            .map_err(database_error)?;
    }
    Ok(())
}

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

fn validate_parameter(parameter: &AppParameter, value: &Value) -> Result<()> {
    let invalid = || {
        Error::new(
            "INVALID_PARAMETER",
            format!("参数 {} 的值无效", parameter.name),
        )
    };
    match parameter.parameter_type {
        ParameterType::File => {
            let path = value.as_str().ok_or_else(invalid)?;
            if !Path::new(path).is_file() {
                return Err(Error::new("FILE_NOT_FOUND", format!("文件不存在：{path}")));
            }
        }
        ParameterType::String => {
            if !value.is_string() {
                return Err(invalid());
            }
        }
        ParameterType::Integer => {
            if value.as_i64().is_none() {
                return Err(invalid());
            }
        }
        ParameterType::Float => {
            if value.as_f64().is_none() {
                return Err(invalid());
            }
        }
        ParameterType::Boolean => {
            if !value.is_boolean() {
                return Err(invalid());
            }
        }
        ParameterType::Select => {
            if !parameter.allowed_values.is_empty()
                && !parameter
                    .allowed_values
                    .iter()
                    .any(|allowed| allowed == value)
            {
                return Err(invalid());
            }
        }
    }
    Ok(())
}

fn database_error(error: rusqlite::Error) -> Error {
    Error::new("DATABASE_ERROR", error.to_string())
}

fn json_error(error: serde_json::Error) -> Error {
    Error::new("DATABASE_ERROR", error.to_string())
}

fn reject_api_keys(value: &Value) -> Result<()> {
    match value {
        Value::Array(values) => {
            for value in values {
                reject_api_keys(value)?;
            }
        }
        Value::Object(entries) => {
            for (key, value) in entries {
                let normalized = key
                    .chars()
                    .filter(|character| character.is_ascii_alphanumeric())
                    .flat_map(char::to_lowercase)
                    .collect::<String>();
                if normalized.ends_with("apikey") {
                    return Err(Error::new("API_KEY_FORBIDDEN", "API Key 不会写入注册库"));
                }
                reject_api_keys(value)?;
            }
        }
        _ => {}
    }
    Ok(())
}
