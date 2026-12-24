//! Import and refresh RunningHub AI application definitions.

use std::collections::{HashMap, HashSet};

use serde::Serialize;
use serde_json::Value;

use crate::{
    Error, Result,
    api::Client,
    registry::{App, AppParameter, MediaKind, ParameterType, Registry},
};

#[cfg(test)]
#[path = "app_import_tests.rs"]
mod tests;

/// Parsed remote application identity and editable node definitions.
pub struct AppDefinition {
    /// Remote application name when RunningHub provides one.
    pub name: Option<String>,
    /// Remote node definitions returned by RunningHub.
    pub nodes: Vec<Value>,
}

/// Counts describing how a refresh reconciled local and remote parameters.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct RefreshSummary {
    /// New remote parameters added locally.
    pub added: usize,
    /// Previously disabled parameters that returned remotely.
    pub reactivated: usize,
    /// Local parameters that disappeared from the remote definition.
    pub disabled: usize,
}

/// Extract the first numeric RunningHub application ID with at least 12 digits.
///
/// # Errors
///
/// Returns `INVALID_WEBAPP_ID` when the input contains no such numeric ID.
pub fn parse_webapp_id(value: &str) -> Result<&str> {
    value
        .split(|c: char| !c.is_ascii_digit())
        .find(|digits| digits.len() >= 12)
        .ok_or_else(|| {
            Error::new(
                "INVALID_WEBAPP_ID",
                format!("无法从输入中解析 webappId：{value}"),
            )
        })
}

/// Parse a RunningHub application-definition response into editable nodes.
///
/// # Errors
///
/// Returns `APP_INFO_FAILED` for a non-zero remote status, or `NO_NODES` when
/// no editable node definitions are present.
pub fn parse_definition(mut response: Value) -> Result<AppDefinition> {
    if response["code"] != 0 {
        let mut error = Error::new(
            "APP_INFO_FAILED",
            response["msg"].as_str().unwrap_or("获取 AI 应用节点失败。"),
        );
        error.detail = response;
        return Err(error);
    }
    let data = response.get_mut("data");
    let name = data
        .as_ref()
        .and_then(|data| data["webappName"].as_str())
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned);
    let nodes = data
        .and_then(|data| data.get_mut("nodeInfoList"))
        .and_then(Value::as_array_mut)
        .filter(|nodes| !nodes.is_empty())
        .map(std::mem::take)
        .ok_or_else(|| {
            Error::new(
                "NO_NODES",
                "这个 AI 应用没有返回可修改节点，请先在网页端成功运行一次。",
            )
        })?;
    Ok(AppDefinition { name, nodes })
}

/// Import an application by URL and persist its remote node definitions.
///
/// Re-importing the same remote application updates its existing local UUID.
///
/// # Errors
///
/// Returns errors from URL parsing, the RunningHub request, node parsing,
/// credential checks, or SQLite persistence.
pub fn import_app(
    registry: &mut Registry,
    client: &Client,
    key: &str,
    url: &str,
    name: Option<&str>,
    description: Option<&str>,
) -> Result<(App, bool)> {
    registry.forbid_secret(key);
    let remote_id = parse_webapp_id(url)?;
    let definition = parse_definition(client.app_definition(remote_id, key)?)?;
    let name = match name {
        Some(name) if !name.trim().is_empty() => name.trim(),
        Some(_) => return Err(Error::new("INVALID_APP_NAME", "应用名称不能为空")),
        None => definition.name.as_deref().unwrap_or(remote_id),
    };
    let mut app = App::new(name, remote_id);
    app.source_url = url.into();
    app.description = description.unwrap_or_default().into();
    app.parameters = parameters_from_nodes(&definition.nodes)?;
    if app_contains_key(&app, key) {
        return Err(Error::new("API_KEY_FORBIDDEN", "API Key 不会写入注册库"));
    }
    registry.import_app(app)
}

/// Re-read a registered application and reconcile changed or removed nodes.
///
/// Existing local names and defaults are retained, and removed parameters are
/// disabled rather than deleted so execution history remains readable.
///
/// # Errors
///
/// Returns errors from the RunningHub request, node parsing, credential checks,
/// or SQLite persistence.
pub fn refresh_app(
    registry: &mut Registry,
    client: &Client,
    key: &str,
    app: &App,
) -> Result<(App, RefreshSummary)> {
    registry.forbid_secret(key);
    let definition = parse_definition(client.app_definition(&app.remote_id, key)?)?;
    let remote_parameters = parameters_from_nodes(&definition.nodes)?;
    let (parameters, summary) = merge_parameters(&app.parameters, &remote_parameters)?;
    let mut refreshed = app.clone();
    refreshed.parameters = parameters;
    if app_contains_key(&refreshed, key) {
        return Err(Error::new("API_KEY_FORBIDDEN", "API Key 不会写入注册库"));
    }
    registry.upsert_app(&refreshed)?;
    Ok((refreshed, summary))
}

fn merge_parameters(
    existing: &[AppParameter],
    remote: &[AppParameter],
) -> Result<(Vec<AppParameter>, RefreshSummary)> {
    let existing_by_mapping = existing
        .iter()
        .enumerate()
        .map(|(index, parameter)| {
            (
                (parameter.node_id.clone(), parameter.field_name.clone()),
                index,
            )
        })
        .collect::<HashMap<_, _>>();
    let mut used_names = existing
        .iter()
        .map(|parameter| parameter.name.to_ascii_lowercase())
        .collect::<HashSet<_>>();
    let mut matched = vec![false; existing.len()];
    let mut summary = RefreshSummary {
        added: 0,
        reactivated: 0,
        disabled: 0,
    };
    let mut parameters = Vec::with_capacity(remote.len() + existing.len());

    for remote_parameter in remote {
        let mapping = (
            remote_parameter.node_id.clone(),
            remote_parameter.field_name.clone(),
        );
        if let Some(index) = existing_by_mapping.get(&mapping) {
            if matched[*index] {
                continue;
            }
            matched[*index] = true;
            let current = &existing[*index];
            let mut refreshed = current.clone();
            refreshed.parameter_type = remote_parameter.parameter_type;
            refreshed.media_kind = remote_parameter.media_kind;
            refreshed.remote_default = remote_parameter.remote_default.clone();
            refreshed.description = remote_parameter.description.clone();
            refreshed.active = true;
            if refreshed
                .default_value
                .as_ref()
                .is_some_and(|value| !default_matches_type(&refreshed, value))
            {
                refreshed.default_value = None;
            }
            if !current.active {
                summary.reactivated += 1;
            }
            parameters.push(refreshed);
            continue;
        }

        let mut added = remote_parameter.clone();
        added.name = available_name(&added.field_name, &added.node_id, &used_names);
        used_names.insert(added.name.to_ascii_lowercase());
        summary.added += 1;
        parameters.push(added);
    }

    for (index, current) in existing.iter().enumerate() {
        if matched[index] {
            continue;
        }
        let mut disabled = current.clone();
        if disabled.active {
            summary.disabled += 1;
        }
        disabled.active = false;
        parameters.push(disabled);
    }
    Ok((parameters, summary))
}

fn default_matches_type(parameter: &AppParameter, value: &Value) -> bool {
    match parameter.parameter_type {
        ParameterType::File | ParameterType::String => value.is_string(),
        ParameterType::Integer => value.as_i64().is_some(),
        ParameterType::Float => value.as_f64().is_some(),
        ParameterType::Boolean => value.is_boolean(),
        ParameterType::Select => {
            parameter.allowed_values.is_empty() || parameter.allowed_values.contains(value)
        }
    }
}

fn available_name(field_name: &str, node_id: &str, used_names: &HashSet<String>) -> String {
    if !used_names.contains(&field_name.to_ascii_lowercase()) {
        return field_name.to_owned();
    }
    let base = format!("{field_name}-{node_id}");
    if !used_names.contains(&base.to_ascii_lowercase()) {
        return base;
    }
    let mut ordinal = 2;
    loop {
        let candidate = format!("{base}-{ordinal}");
        if !used_names.contains(&candidate.to_ascii_lowercase()) {
            return candidate;
        }
        ordinal += 1;
    }
}

fn parameter_from_node(node: &Value) -> Result<AppParameter> {
    let node_id = match &node["nodeId"] {
        Value::String(value) if !value.trim().is_empty() => value.clone(),
        Value::Number(value) => value.to_string(),
        _ => return Err(invalid_node("缺少 nodeId", node)),
    };
    let field_name = node["fieldName"]
        .as_str()
        .filter(|value| !value.trim().is_empty())
        .ok_or_else(|| invalid_node("缺少 fieldName", node))?;
    let (parameter_type, media_kind) =
        parameter_metadata(node["fieldType"].as_str().unwrap_or_default());
    let default_value = node
        .get("fieldValue")
        .filter(|value| !value.is_null())
        .map(|value| current_value(value, parameter_type));
    Ok(AppParameter {
        name: field_name.to_owned(),
        node_id,
        field_name: field_name.to_owned(),
        parameter_type,
        media_kind,
        required: false,
        default_value: None,
        remote_default: default_value,
        description: node["description"].as_str().unwrap_or_default().into(),
        allowed_values: Vec::new(),
        active: true,
    })
}

fn parameters_from_nodes(nodes: &[Value]) -> Result<Vec<AppParameter>> {
    let mut parameters = Vec::with_capacity(nodes.len());
    let mut mappings = HashSet::new();
    let mut names = HashSet::new();
    for node in nodes {
        let mut parameter = parameter_from_node(node)?;
        if !mappings.insert((parameter.node_id.clone(), parameter.field_name.clone())) {
            continue;
        }
        if !names.insert(parameter.name.to_ascii_lowercase()) {
            let base = format!("{}-{}", parameter.name, parameter.node_id);
            let mut candidate = base.clone();
            let mut ordinal = 2;
            while !names.insert(candidate.to_ascii_lowercase()) {
                candidate = format!("{base}-{ordinal}");
                ordinal += 1;
            }
            parameter.name = candidate;
        }
        parameters.push(parameter);
    }
    Ok(parameters)
}

fn parameter_metadata(value: &str) -> (ParameterType, Option<MediaKind>) {
    match value.to_ascii_uppercase().as_str() {
        "IMAGE" => (ParameterType::File, Some(MediaKind::Image)),
        "VIDEO" => (ParameterType::File, Some(MediaKind::Video)),
        "AUDIO" => (ParameterType::File, Some(MediaKind::Audio)),
        "FILE" => (ParameterType::File, Some(MediaKind::File)),
        "INT" | "INTEGER" | "INT64" => (ParameterType::Integer, None),
        "FLOAT" | "DOUBLE" | "NUMBER" => (ParameterType::Float, None),
        "BOOL" | "BOOLEAN" => (ParameterType::Boolean, None),
        "LIST" | "SELECT" | "COMBO" | "ENUM" => (ParameterType::Select, None),
        _ => (ParameterType::String, None),
    }
}

fn current_value(value: &Value, parameter_type: ParameterType) -> Value {
    let Some(text) = value.as_str() else {
        return value.clone();
    };
    match parameter_type {
        ParameterType::Integer => text
            .parse::<i64>()
            .map(Value::from)
            .unwrap_or_else(|_| value.clone()),
        ParameterType::Float => text
            .parse::<f64>()
            .ok()
            .and_then(serde_json::Number::from_f64)
            .map(Value::Number)
            .unwrap_or_else(|| value.clone()),
        ParameterType::Boolean => match text.to_ascii_lowercase().as_str() {
            "true" | "1" => Value::Bool(true),
            "false" | "0" => Value::Bool(false),
            _ => value.clone(),
        },
        ParameterType::File | ParameterType::String | ParameterType::Select => value.clone(),
    }
}

fn invalid_node(message: &str, node: &Value) -> Error {
    let mut error = Error::new("INVALID_APP_NODE", format!("远程节点定义无效：{message}"));
    error.detail = node.clone();
    error
}

fn app_contains_key(app: &App, key: &str) -> bool {
    if key.is_empty() {
        return false;
    }
    let fields = [
        app.name.as_str(),
        app.remote_id.as_str(),
        app.source_url.as_str(),
        app.description.as_str(),
    ];
    fields.iter().any(|field| field.contains(key))
        || app.parameters.iter().any(|parameter| {
            [
                parameter.name.as_str(),
                parameter.node_id.as_str(),
                parameter.field_name.as_str(),
                parameter.description.as_str(),
            ]
            .iter()
            .any(|field| field.contains(key))
                || parameter
                    .default_value
                    .as_ref()
                    .is_some_and(|value| value.as_str().is_some_and(|text| text.contains(key)))
                || parameter
                    .remote_default
                    .as_ref()
                    .is_some_and(|value| value.as_str().is_some_and(|text| text.contains(key)))
        })
}
