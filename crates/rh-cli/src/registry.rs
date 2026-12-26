//! Local SQLite registry for RunningHub application configuration and executions.
//!
//! The registry owns explicit schema migrations, application lifecycle and
//! parameter defaults, execution concurrency/history, and credential guards.

mod execution_store;
mod model;
mod schema;
mod security;

pub use crate::config::DEFAULT_DATABASE_PATH;
pub use model::{
    App, AppKind, AppParameter, Execution, ExecutionStatus, MediaKind, ParameterType,
    ParameterValueSource, Provider, ResolvedParameter,
};
pub use schema::{DATABASE_PATH_ENV, configured_database_path};

use model::validate_parameter;
use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};
use serde_json::Value;
use std::path::{Path, PathBuf};

use crate::{Error, Result};
use schema::{database_error, json_error};
use security::reject_api_keys;

/// A connection to the local application registry.
pub struct Registry {
    connection: Connection,
    path: PathBuf,
    forbidden_secrets: Vec<String>,
}

impl Registry {
    /// Open or create the registry, enable WAL/foreign keys, and run migrations.
    ///
    /// # Errors
    ///
    /// Returns an I/O or database error when the directory, connection, PRAGMAs,
    /// or schema migration cannot be completed.
    pub fn open(path: impl AsRef<Path>) -> Result<Self> {
        let path = std::path::absolute(path.as_ref())?;
        let connection = schema::open(&path)?;
        Ok(Self {
            connection,
            path,
            forbidden_secrets: Vec::new(),
        })
    }

    /// Return the absolute path of the opened SQLite database.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Prevent a credential from being persisted in subsequent registry writes.
    ///
    /// The check covers both API-key-shaped field names and credential values
    /// anywhere in serialized application or execution data.
    pub fn forbid_secret(&mut self, secret: &str) {
        if !secret.is_empty() && !self.forbidden_secrets.iter().any(|item| item == secret) {
            self.forbidden_secrets.push(secret.to_owned());
        }
    }

    /// Set one or more application default parameter values.
    ///
    /// # Errors
    ///
    /// Returns `APP_NOT_FOUND`, `UNKNOWN_PARAMETER`, a parameter validation
    /// error, `API_KEY_FORBIDDEN`, or a database error.
    pub fn set_defaults(&mut self, app_id: &str, values: &[(String, Value)]) -> Result<App> {
        let mut app = self
            .app(app_id)?
            .ok_or_else(|| Error::new("APP_NOT_FOUND", "未找到已注册应用"))?;
        app.set_defaults(values)?;
        self.upsert_app(&app)?;
        Ok(app)
    }

    /// Update a parameter's required flag and select choices.
    ///
    /// # Errors
    ///
    /// Returns `UNKNOWN_PARAMETER`, `INVALID_PARAMETER`, or a database error when
    /// the parameter cannot be updated.
    pub fn configure_parameter(
        &mut self,
        app_id: &str,
        name: &str,
        required: Option<bool>,
        allowed_values: Option<Vec<Value>>,
    ) -> Result<App> {
        let mut app = self
            .app(app_id)?
            .ok_or_else(|| Error::new("APP_NOT_FOUND", "未找到已注册应用"))?;
        let parameter = app
            .parameters
            .iter_mut()
            .find(|parameter| parameter.name == name)
            .ok_or_else(|| Error::new("UNKNOWN_PARAMETER", format!("未知参数：{name}")))?;
        if let Some(required) = required {
            parameter.required = required;
        }
        if let Some(allowed_values) = allowed_values {
            if parameter.parameter_type != ParameterType::Select && !allowed_values.is_empty() {
                return Err(Error::new(
                    "INVALID_PARAMETER",
                    format!("只有 select 参数可以设置可选值：{name}"),
                ));
            }
            parameter.allowed_values = allowed_values;
        }
        if let Some(default_value) = &parameter.default_value {
            validate_parameter(parameter, default_value, true).map_err(|_| {
                Error::new(
                    "INVALID_PARAMETER",
                    format!("参数 {name} 的默认值不在允许的可选值中"),
                )
            })?;
        }
        self.upsert_app(&app)?;
        Ok(app)
    }

    /// Soft-delete or restore an application without removing its configuration.
    ///
    /// # Errors
    ///
    /// Returns `APP_NOT_FOUND`, `API_KEY_FORBIDDEN`, or a database error.
    pub fn set_app_active(&mut self, app_id: &str, active: bool) -> Result<App> {
        let mut app = self
            .app(app_id)?
            .ok_or_else(|| Error::new("APP_NOT_FOUND", "未找到已注册应用"))?;
        app.active = active;
        self.upsert_app(&app)?;
        Ok(app)
    }

    /// Persist the maximum number of concurrent non-terminal executions.
    ///
    /// # Errors
    ///
    /// Returns `INVALID_CONCURRENCY` for zero, `APP_NOT_FOUND`, or a database error.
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

    /// Insert or update an application and all of its parameters atomically.
    ///
    /// # Errors
    ///
    /// Returns `API_KEY_FORBIDDEN` if a credential would be stored, a JSON/database
    /// error if serialization or persistence fails.
    pub fn upsert_app(&mut self, app: &App) -> Result<()> {
        let stored = serde_json::to_value(app).map_err(json_error)?;
        reject_api_keys(&stored, &self.forbidden_secrets)?;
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
            let remote_default = parameter
                .remote_default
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
                        media_kind, required, default_value, remote_default, description,
                        allowed_values, active
                    ) VALUES (
                        ?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10, ?11, ?12, ?13
                    )
                    "#,
                    params![
                        app.id,
                        ordinal,
                        parameter.name,
                        parameter.node_id,
                        parameter.field_name,
                        parameter.parameter_type.as_str(),
                        parameter.media_kind.map(|kind| kind.as_str()),
                        parameter.required,
                        default_value,
                        remote_default,
                        parameter.description,
                        allowed_values,
                        parameter.active,
                    ],
                )
                .map_err(database_error)?;
        }
        transaction.commit().map_err(database_error)
    }

    /// Import a new application or replace matching remote/local metadata in place.
    ///
    /// # Errors
    ///
    /// Returns `APP_CONFLICT` if the remote ID and local name belong to different
    /// applications, `API_KEY_FORBIDDEN`, or a database error.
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

    /// List registered applications ordered by local name.
    ///
    /// # Errors
    ///
    /// Returns a database error when records cannot be read.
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

    /// Find an application by its case-insensitive local name.
    ///
    /// # Errors
    ///
    /// Returns a database error when the registry cannot be read.
    pub fn app_by_name(&self, name: &str) -> Result<Option<App>> {
        self.app_by("name", name)
    }

    /// Find an application by its remote RunningHub ID.
    ///
    /// # Errors
    ///
    /// Returns a database error when the registry cannot be read.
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

    /// Load an application and ordered parameters by local UUID.
    ///
    /// # Errors
    ///
    /// Returns a database error when a record is malformed or cannot be read.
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
                SELECT name, node_id, field_name, parameter_type, media_kind,
                       required, default_value, remote_default, description,
                       allowed_values, active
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
                    row.get::<_, Option<String>>(4)?,
                    row.get::<_, bool>(5)?,
                    row.get::<_, Option<String>>(6)?,
                    row.get::<_, Option<String>>(7)?,
                    row.get::<_, String>(8)?,
                    row.get::<_, String>(9)?,
                    row.get::<_, bool>(10)?,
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
                    media_kind,
                    required,
                    default_value,
                    remote_default,
                    description,
                    allowed_values,
                    active,
                )| {
                    Ok(AppParameter {
                        name,
                        node_id,
                        field_name,
                        parameter_type: ParameterType::parse(&parameter_type)?,
                        media_kind: media_kind.as_deref().map(MediaKind::parse).transpose()?,
                        required,
                        default_value: default_value
                            .map(|value| serde_json::from_str(&value))
                            .transpose()
                            .map_err(json_error)?,
                        remote_default: remote_default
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

    /// Find one registered application by local UUID, local name, or remote ID.
    ///
    /// # Errors
    ///
    /// Returns `APP_NOT_FOUND` when no selector matches, or a database error
    /// when the registry cannot be read.
    pub fn find_app(&self, selector: &str) -> Result<App> {
        self.app(selector)?
            .or(self.app_by_name(selector)?)
            .or(self.app_by_remote_id(selector)?)
            .ok_or_else(|| Error::new("APP_NOT_FOUND", format!("未找到已注册应用：{selector}")))
    }
}
