use std::{collections::HashMap, path::Path};

use serde::Serialize;
use serde_json::Value;
use uuid::Uuid;

use crate::{Error, Result};

/// Remote provider that owns a registered workflow.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Provider {
    /// RunningHub hosted applications.
    RunningHub,
}

impl Provider {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::RunningHub => "runninghub",
        }
    }
}

/// Kind of registered remote object.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum AppKind {
    /// A RunningHub AI application.
    AiApp,
}

impl AppKind {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::AiApp => "ai_app",
        }
    }
}

/// Lifecycle state persisted for one local execution record.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ExecutionStatus {
    /// The local slot has been reserved but no remote task exists yet.
    Pending,
    /// RunningHub accepted the task, but has not reported it as running.
    Submitted,
    /// RunningHub reports the task as running.
    Running,
    /// The task completed and occupied no more concurrency capacity.
    Succeeded,
    /// The task or a required local step failed.
    Failed,
    /// The remote task was cancelled.
    Cancelled,
}

impl ExecutionStatus {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::Pending => "pending",
            Self::Submitted => "submitted",
            Self::Running => "running",
            Self::Succeeded => "succeeded",
            Self::Failed => "failed",
            Self::Cancelled => "cancelled",
        }
    }

    pub(super) fn parse(value: &str) -> Result<Self> {
        match value {
            "pending" => Ok(Self::Pending),
            "submitted" => Ok(Self::Submitted),
            "running" => Ok(Self::Running),
            "succeeded" => Ok(Self::Succeeded),
            "failed" => Ok(Self::Failed),
            "cancelled" => Ok(Self::Cancelled),
            _ => Err(Error::new("DATABASE_ERROR", "注册库包含未知执行状态")),
        }
    }
}

/// Value and validation rules for one local application parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParameterType {
    /// A file path for caller/application values, or a remote RunningHub file name
    /// for schema defaults.
    File,
    /// Text.
    String,
    /// Signed integer.
    Integer,
    /// Floating-point number.
    Float,
    /// Boolean value.
    Boolean,
    /// Value selected from an optional allow-list.
    Select,
}

impl ParameterType {
    pub(super) fn as_str(self) -> &'static str {
        match self {
            Self::File => "file",
            Self::String => "string",
            Self::Integer => "integer",
            Self::Float => "float",
            Self::Boolean => "boolean",
            Self::Select => "select",
        }
    }

    pub(super) fn parse(value: &str) -> Result<Self> {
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

/// Media category carried by a RunningHub file node.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum MediaKind {
    /// Image input.
    Image,
    /// Video input.
    Video,
    /// Audio input.
    Audio,
    /// Generic file input.
    File,
}

impl MediaKind {
    /// Stable lowercase name used by CLI shortcuts and JSON output.
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Image => "image",
            Self::Video => "video",
            Self::Audio => "audio",
            Self::File => "file",
        }
    }

    pub(super) fn parse(value: &str) -> Result<Self> {
        match value {
            "image" => Ok(Self::Image),
            "video" => Ok(Self::Video),
            "audio" => Ok(Self::Audio),
            "file" => Ok(Self::File),
            _ => Err(Error::new("DATABASE_ERROR", "注册库包含未知媒体类型")),
        }
    }
}

/// Source that supplied the effective value of one resolved parameter.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum ParameterValueSource {
    /// Command-line, JSON, or shortcut override for this execution.
    Override,
    /// Default explicitly configured on the local registered application.
    ApplicationDefault,
    /// Default captured from the remote RunningHub node definition.
    RemoteDefault,
}

/// A local, editable description of one remote RunningHub node field.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct AppParameter {
    /// Friendly name used by `--param`, defaults, and JSON parameters.
    pub name: String,
    /// Remote RunningHub node ID.
    pub node_id: String,
    /// Remote RunningHub field name.
    pub field_name: String,
    /// Validation and submission type.
    pub parameter_type: ParameterType,
    /// Image, video, audio, or generic file category for file parameters.
    pub media_kind: Option<MediaKind>,
    /// Whether callers must provide a value when no default exists.
    pub required: bool,
    /// Application default explicitly configured by the local user.
    pub default_value: Option<Value>,
    /// Schema default captured from the current remote node definition.
    pub remote_default: Option<Value>,
    /// Human-readable node description.
    pub description: String,
    /// Allowed values for select parameters; empty means unrestricted.
    pub allowed_values: Vec<Value>,
    /// False when the remote node disappeared during refresh.
    pub active: bool,
}

/// A locally registered RunningHub application and its node parameters.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct App {
    /// Stable local UUID.
    pub id: String,
    /// Unique case-insensitive local application name.
    pub name: String,
    /// Remote provider.
    pub provider: Provider,
    /// Registered object kind.
    pub kind: AppKind,
    /// Numeric RunningHub application ID.
    pub remote_id: String,
    /// Source detail or API URL.
    pub source_url: String,
    /// User-facing local description.
    pub description: String,
    /// Whether the application can be executed.
    pub active: bool,
    /// Maximum number of non-terminal local executions by default.
    pub max_concurrency: u32,
    /// Node definitions and local defaults.
    pub parameters: Vec<AppParameter>,
}

/// One active parameter after defaults and per-run overrides have been merged.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct ResolvedParameter {
    /// Parameter definition retained in the registry.
    pub parameter: AppParameter,
    /// Validated value ready to be submitted.
    pub value: Value,
    /// Layer that supplied the effective value.
    pub source: ParameterValueSource,
}

impl App {
    /// Create an active application with the default concurrency limit.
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

    /// Resolve active parameters with per-run, application, then remote defaults.
    ///
    /// Caller and application-default file values must exist locally. Remote
    /// defaults remain RunningHub file names and are passed through unchanged.
    ///
    /// # Errors
    ///
    /// Returns a validation error for missing required values, unknown or inactive
    /// parameters, invalid types, invalid select choices, or missing local files.
    pub fn resolve_parameters(
        &self,
        overrides: &[(String, Value)],
    ) -> Result<Vec<ResolvedParameter>> {
        let mut override_values = HashMap::new();
        for (name, value) in overrides {
            let parameter = self
                .parameters
                .iter()
                .find(|parameter| parameter.name == *name)
                .ok_or_else(|| Error::new("UNKNOWN_PARAMETER", format!("未知参数：{name}")))?;
            if !parameter.active {
                return Err(Error::new(
                    "INACTIVE_PARAMETER",
                    format!("参数已从远端删除并禁用：{name}"),
                ));
            }
            validate_parameter(parameter, value, true)?;
            override_values.insert(name.clone(), value.clone());
        }

        let mut resolved = Vec::new();
        for parameter in self.parameters.iter().filter(|parameter| parameter.active) {
            let (value, source) = if let Some(value) = override_values.get(&parameter.name).cloned()
            {
                (value, ParameterValueSource::Override)
            } else if let Some(value) = &parameter.default_value {
                validate_parameter(parameter, value, true)?;
                (value.clone(), ParameterValueSource::ApplicationDefault)
            } else if let Some(value) = &parameter.remote_default {
                validate_parameter(parameter, value, false)?;
                (value.clone(), ParameterValueSource::RemoteDefault)
            } else {
                if parameter.required {
                    return Err(Error::new(
                        "MISSING_PARAMETER",
                        format!("缺少必填参数：{}", parameter.name),
                    ));
                }
                continue;
            };
            resolved.push(ResolvedParameter {
                parameter: parameter.clone(),
                value,
                source,
            });
        }
        Ok(resolved)
    }

    pub(super) fn set_defaults(&mut self, values: &[(String, Value)]) -> Result<()> {
        for (name, value) in values {
            let parameter = self
                .parameters
                .iter_mut()
                .find(|parameter| parameter.name == *name)
                .ok_or_else(|| Error::new("UNKNOWN_PARAMETER", format!("未知参数：{name}")))?;
            if value.is_null() {
                parameter.default_value = None;
            } else {
                validate_parameter(parameter, value, true)?;
                parameter.default_value = Some(value.clone());
            }
        }
        Ok(())
    }
}

/// A persisted execution of a registered application.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Execution {
    /// Stable local execution UUID.
    pub id: String,
    /// Registered application UUID.
    pub app_id: String,
    /// RunningHub task ID once submission succeeds.
    pub task_id: Option<String>,
    /// Typed lifecycle state.
    pub status: ExecutionStatus,
    /// Snapshot of raw inputs, final submitted nodes, and remote app identity.
    pub input_parameters: Value,
    /// Canonical local output paths.
    pub outputs: Vec<String>,
    /// RunningHub-reported consumption or cost.
    pub cost: Option<String>,
    /// Remote-reported or locally measured duration in milliseconds.
    pub duration_ms: Option<i64>,
    /// Final failure or cancellation message.
    pub error: Option<String>,
    /// Local execution start time in Unix milliseconds.
    pub started_at: Option<i64>,
    /// Local completion time in Unix milliseconds.
    pub finished_at: Option<i64>,
}

impl Execution {
    /// Create a pending execution for an application.
    pub fn new(app_id: impl Into<String>, input_parameters: Value) -> Self {
        Self {
            id: Uuid::new_v4().to_string(),
            app_id: app_id.into(),
            task_id: None,
            status: ExecutionStatus::Pending,
            input_parameters,
            outputs: Vec::new(),
            cost: None,
            duration_ms: None,
            error: None,
            started_at: None,
            finished_at: None,
        }
    }

    /// Mark an execution as submitted with its remote task ID.
    pub fn mark_submitted(&mut self, task_id: impl Into<String>) {
        self.task_id = Some(task_id.into());
        self.status = ExecutionStatus::Submitted;
    }

    /// Mark an existing execution as queued on RunningHub.
    pub fn mark_queued(&mut self) {
        self.status = ExecutionStatus::Submitted;
    }

    /// Mark an execution as actively running on RunningHub.
    pub fn mark_running(&mut self) {
        self.status = ExecutionStatus::Running;
        self.error = None;
    }

    /// Mark an execution as failed and finalize its elapsed time.
    pub fn mark_failed(&mut self, message: impl Into<String>, finished_at: i64) {
        self.status = ExecutionStatus::Failed;
        self.error = Some(message.into());
        self.finish_timing(finished_at);
    }

    /// Mark an execution as cancelled and finalize its elapsed time.
    pub fn mark_cancelled(&mut self, message: impl Into<String>, finished_at: i64) {
        self.status = ExecutionStatus::Cancelled;
        self.error = Some(message.into());
        self.finish_timing(finished_at);
    }

    /// Mark an execution as succeeded and finalize its elapsed time.
    pub fn mark_succeeded(&mut self, outputs: Vec<String>, finished_at: i64) {
        self.status = ExecutionStatus::Succeeded;
        self.outputs = outputs;
        self.error = None;
        self.finish_timing(finished_at);
    }

    /// Copy output paths, cost, and duration from a completed task response.
    pub fn mark_succeeded_from_result(&mut self, result: &Value, finished_at: i64) {
        let outputs = result["files"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
            .map(str::to_owned)
            .collect();
        self.status = ExecutionStatus::Succeeded;
        self.outputs = outputs;
        self.cost = result["cost"].as_str().map(str::to_owned);
        self.duration_ms = result["duration"].as_i64().map(|seconds| seconds * 1000);
        self.error = None;
        self.finish_timing(finished_at);
    }

    /// Report whether this execution can no longer occupy a concurrency slot.
    pub fn is_terminal(&self) -> bool {
        matches!(
            self.status,
            ExecutionStatus::Succeeded | ExecutionStatus::Failed | ExecutionStatus::Cancelled
        )
    }

    fn finish_timing(&mut self, finished_at: i64) {
        self.finished_at = Some(finished_at);
        if self.duration_ms.is_none() {
            self.duration_ms = self
                .started_at
                .map(|started_at| (finished_at - started_at).max(0));
        }
    }
}

pub(super) fn validate_parameter(
    parameter: &AppParameter,
    value: &Value,
    require_local_file: bool,
) -> Result<()> {
    let invalid = || {
        Error::new(
            "INVALID_PARAMETER",
            format!("参数 {} 的值无效", parameter.name),
        )
    };
    match parameter.parameter_type {
        ParameterType::File => {
            let path = value.as_str().ok_or_else(invalid)?;
            if path.trim().is_empty() || (require_local_file && !Path::new(path).is_file()) {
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
