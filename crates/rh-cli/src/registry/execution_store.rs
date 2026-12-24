use rusqlite::{Connection, OptionalExtension, TransactionBehavior, params};

use super::{
    Execution, ExecutionStatus, Registry,
    schema::{database_error, json_error},
    security::reject_api_keys,
};
use crate::{Error, Result};

impl Registry {
    /// Insert or update one execution and its output paths atomically.
    ///
    /// # Errors
    ///
    /// Returns `API_KEY_FORBIDDEN` if a forbidden credential would be stored,
    /// or a database error if the transaction fails.
    pub fn upsert_execution(&mut self, execution: &Execution) -> Result<()> {
        let stored = serde_json::to_value(execution).map_err(json_error)?;
        reject_api_keys(&stored, &self.forbidden_secrets)?;
        let input_parameters =
            serde_json::to_string(&execution.input_parameters).map_err(json_error)?;
        let transaction = self
            .connection
            .transaction_with_behavior(TransactionBehavior::Immediate)
            .map_err(database_error)?;
        write_execution(&transaction, execution, &input_parameters)?;
        transaction.commit().map_err(database_error)
    }

    /// Atomically check concurrency capacity and reserve an execution slot.
    ///
    /// # Errors
    ///
    /// Returns `APP_INACTIVE`, `CONCURRENCY_LIMIT`, `INVALID_CONCURRENCY`,
    /// `API_KEY_FORBIDDEN`, or a database error.
    pub fn reserve_execution(
        &mut self,
        execution: &Execution,
        max_concurrency_override: Option<u32>,
    ) -> Result<()> {
        let stored = serde_json::to_value(execution).map_err(json_error)?;
        reject_api_keys(&stored, &self.forbidden_secrets)?;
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

    /// Check whether an application has capacity without reserving a slot.
    ///
    /// # Errors
    ///
    /// Returns the same capacity errors as [`Registry::reserve_execution`].
    pub fn ensure_execution_capacity(
        &self,
        app_id: &str,
        max_concurrency_override: Option<u32>,
    ) -> Result<()> {
        check_execution_capacity(&self.connection, app_id, max_concurrency_override)
    }

    /// List all execution records for an application, newest first.
    ///
    /// # Errors
    ///
    /// Returns a database error when the history cannot be read.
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

    /// Find the newest registered execution associated with a remote task ID.
    ///
    /// # Errors
    ///
    /// Returns a database error when the record cannot be read.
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

    /// Load one execution and its output paths by local UUID.
    ///
    /// # Errors
    ///
    /// Returns a database error when the record is malformed or cannot be read.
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
            status: ExecutionStatus::parse(&status)?,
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
                execution.status.as_str(),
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
