use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use rh_cli::app_import::{parse_definition, parse_webapp_id};
use serde_json::{Value, json};

use crate::{Context, Error, Result, api::Client};

#[cfg(test)]
#[path = "app_tests.rs"]
mod tests;

/// 浏览和运行 RunningHub AI 应用。
#[derive(Debug, clap::Subcommand)]
pub(crate) enum App {
    /// 浏览 AI 应用列表。
    List {
        /// RECOMMEND/HOTTEST/NEWEST。
        #[arg(long, default_value = "RECOMMEND")]
        sort: String,
        /// 每页数量，最大 50。
        #[arg(long, default_value_t = 10, allow_negative_numbers = true)]
        size: i64,
        /// 页码。
        #[arg(long, default_value_t = 1, allow_negative_numbers = true)]
        page: i64,
        /// HOTTEST 热度窗口天数。
        #[arg(long, default_value_t = 7, allow_negative_numbers = true)]
        days: i64,
    },
    /// 查看可修改节点。
    Info {
        /// webappId 或 AI 应用 URL。
        webapp: String,
    },
    /// 运行 AI 应用。
    Run {
        /// webappId 或 AI 应用 URL。
        webapp: String,
        /// 设置节点：nodeId:fieldName=value，可重复。
        #[arg(long)]
        node: Vec<String>,
        /// 上传文件并设置节点：nodeId:fieldName=/path，可重复。
        #[arg(long)]
        file: Vec<String>,
        /// default 或 plus。
        #[arg(long, default_value = "default")]
        instance_type: String,
        /// 参数覆盖，格式为 name=value，可重复。
        #[arg(long = "param", value_name = "NAME=VALUE")]
        param: Vec<String>,
        /// 输出文件或目录。
        #[arg(short, long)]
        output: Option<String>,
        /// 仅提交任务，不等待结果。
        #[arg(long)]
        r#async: bool,
        /// 单次执行覆盖已注册应用的并发上限。
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
        max_concurrency: Option<u32>,
    },
}

impl App {
    pub(crate) fn run(
        self,
        ctx: &Context,
        registry: &mut rh_cli::registry::Registry,
    ) -> Result<Value> {
        match self {
            Self::List {
                sort,
                size,
                page,
                days,
            } => {
                let body = list_body(&sort, size, page, days);
                let response = ctx.client()?.post("/openapi/v2/aiapp/list", &body)?;
                list_result(response, &sort, size, page)
            }
            Self::Info { webapp } => {
                let id = parse_webapp_id(&webapp)?;
                let nodes = get_nodes(&ctx.client()?, ctx.key()?, id)?;
                Ok(json!({"webappId": id, "nodeCount": nodes.len(), "nodes": nodes}))
            }
            Self::Run {
                webapp,
                node,
                file,
                instance_type,
                param,
                output,
                r#async,
                max_concurrency,
            } => {
                let key = ctx.key()?;
                let id = parse_webapp_id(&webapp)?;
                let numeric_id = id.parse::<u64>().map_err(|_| invalid_id(&webapp))?;
                let registered = registry.app_by_remote_id(id)?;
                if let Some(app) = &registered {
                    registry.ensure_execution_capacity(&app.id, max_concurrency)?;
                }
                let client = ctx.client()?;
                let mut nodes = get_nodes(&client, key, id)?;
                apply_modifications(&mut nodes, &node, &file, |path| client.upload(path))?;
                if let Some(app) = &registered {
                    let values = parse_values(&param)?;
                    let resolved = registry.resolve_parameters(app, &values)?;
                    for (parameter, value) in resolved {
                        let text = value
                            .as_str()
                            .map(str::to_owned)
                            .unwrap_or_else(|| value.to_string());
                        upsert_node(&mut nodes, &parameter.node_id, &parameter.field_name, &text);
                    }
                } else if !param.is_empty() {
                    return Err(Error::new(
                        "APP_NOT_REGISTERED",
                        "使用 --param 前请先导入应用",
                    ));
                }
                let body = submit_body(key, numeric_id, nodes, &instance_type);
                let mut execution = registered.as_ref().map(|app| {
                    rh_cli::registry::Execution::new(
                        &app.id,
                        json!({"nodes": body["nodeInfoList"], "webappId": id}),
                    )
                });
                if let Some(record) = &mut execution {
                    record.started_at = Some(now_ms());
                    registry.reserve_execution(record, max_concurrency)?;
                }
                if r#async {
                    let task_id = match client.submit_async("/task/openapi/ai-app/run", &body) {
                        Ok(task_id) => task_id,
                        Err(error) => {
                            mark_execution_failed_if_definitive(registry, &mut execution, &error);
                            return Err(error);
                        }
                    };
                    if let Some(mut record) = execution {
                        record.task_id = Some(task_id.clone());
                        record.status = "submitted".into();
                        registry.upsert_execution(&record)?;
                    }
                    return Ok(json!({"task_id": task_id, "status": "submitted"}));
                }
                let response = match client.post("/task/openapi/ai-app/run", &body) {
                    Ok(response) => response,
                    Err(error) => {
                        mark_execution_failed_if_definitive(registry, &mut execution, &error);
                        return Err(error);
                    }
                };
                if let Err(error) = check_submit(&response) {
                    mark_execution_failed_if_definitive(registry, &mut execution, &error);
                    return Err(error);
                }
                record_submitted_task(registry, &mut execution, &response)?;
                let result = match ctx.finish(&client, response, output.as_deref(), "image", true) {
                    Ok(result) => result,
                    Err(error) => {
                        mark_execution_failed_if_definitive(registry, &mut execution, &error);
                        return Err(error);
                    }
                };
                if let Some(mut record) = execution {
                    record.task_id = result["task_id"].as_str().map(str::to_owned);
                    record.status = "succeeded".into();
                    record.outputs = result["files"]
                        .as_array()
                        .into_iter()
                        .flatten()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect();
                    record.cost = result["cost"].as_str().map(str::to_owned);
                    record.duration_ms = result["duration"].as_i64().map(|s| s * 1000);
                    record.finished_at = Some(now_ms());
                    registry.upsert_execution(&record)?;
                }
                Ok(result)
            }
        }
    }
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

fn mark_execution_failed(
    registry: &mut rh_cli::registry::Registry,
    execution: &mut rh_cli::registry::Execution,
    error: &Error,
) {
    let finished_at = now_ms();
    execution.status = "failed".into();
    execution.error = Some(error.message.clone());
    execution.finished_at = Some(finished_at);
    execution.duration_ms = execution
        .started_at
        .map(|started_at| (finished_at - started_at).max(0));
    let _ = registry.upsert_execution(execution);
}

fn mark_execution_failed_if_definitive(
    registry: &mut rh_cli::registry::Registry,
    execution: &mut Option<rh_cli::registry::Execution>,
    error: &Error,
) {
    if execution_error_is_definitive(error)
        && let Some(record) = execution
    {
        mark_execution_failed(registry, record, error);
    }
}

fn execution_error_is_definitive(error: &Error) -> bool {
    !matches!(error.code, "API_ERROR" | "TASK_TIMEOUT")
}

fn record_submitted_task(
    registry: &mut rh_cli::registry::Registry,
    execution: &mut Option<rh_cli::registry::Execution>,
    response: &Value,
) -> Result<()> {
    let task_id = response["data"]["taskId"]
        .as_str()
        .filter(|id| !id.is_empty())
        .map(str::to_owned)
        .or_else(|| response["data"]["taskId"].as_u64().map(|id| id.to_string()));
    let (Some(record), Some(task_id)) = (execution.as_mut(), task_id) else {
        return Ok(());
    };
    record.task_id = Some(task_id);
    record.status = "running".into();
    registry.upsert_execution(record)
}

fn parse_values(items: &[String]) -> Result<Vec<(String, Value)>> {
    items
        .iter()
        .map(|item| {
            let (name, value) = item
                .split_once('=')
                .ok_or_else(|| Error::new("INVALID_PARAM", format!("参数格式错误：{item}")))?;
            let value: Value =
                serde_json::from_str(value).unwrap_or_else(|_| Value::String(value.into()));
            Ok((name.to_owned(), value))
        })
        .collect()
}

fn invalid_id(value: &str) -> Error {
    Error::new(
        "INVALID_WEBAPP_ID",
        format!("无法从输入中解析 webappId：{value}"),
    )
}

fn extract_webapp_id_from_invoke(example: &str) -> Option<&str> {
    const PREFIX: &str = "/run/ai-app/";
    example.match_indices(PREFIX).find_map(|(start, _)| {
        let rest = &example[start + PREFIX.len()..];
        let digits = rest.bytes().take_while(u8::is_ascii_digit).count();
        (digits > 0).then_some(&rest[..digits])
    })
}

fn list_body(sort: &str, size: i64, page: i64, days: i64) -> Value {
    let mut body = json!({"current": page, "size": size.min(50), "sort": sort});
    if sort == "HOTTEST" && days != 0 {
        body["days"] = days.into();
    }
    body
}

fn check_response(response: &Value, code: &'static str, fallback: &str) -> Result<()> {
    if response["code"] == 0 {
        return Ok(());
    }
    let mut error = Error::new(code, response["msg"].as_str().unwrap_or(fallback));
    error.detail = response.clone();
    Err(error)
}

fn list_result(response: Value, sort: &str, size: i64, page: i64) -> Result<Value> {
    check_response(&response, "LIST_FAILED", "获取 AI 应用列表失败。")?;
    let data = &response["data"];
    let number = |key: &str, default: i64| {
        data[key]
            .as_i64()
            .or_else(|| data[key].as_str()?.trim().parse().ok())
            .unwrap_or(default)
    };
    let mut apps = Vec::new();
    for record in data["records"].as_array().into_iter().flatten() {
        let id = record["invokeExample"]
            .as_str()
            .and_then(extract_webapp_id_from_invoke);
        let mut app = json!({"webappId": id});
        for key in ["title", "description", "cover"] {
            app[key] = record.get(key).cloned().unwrap_or_else(|| json!(""));
        }
        apps.push(app);
    }
    Ok(json!({
        "sort": sort, "page": number("current", page), "size": number("size", size),
        "total": number("total", 0), "pages": number("pages", 0),
        "hasNext": data.get("hasNext").cloned().unwrap_or(Value::Bool(false)),
        "apps": apps,
    }))
}

fn get_nodes(client: &Client, key: &str, id: &str) -> Result<Vec<Value>> {
    let response = client.app_definition(id, key)?;
    node_list(response)
}

fn node_list(response: Value) -> Result<Vec<Value>> {
    parse_definition(response).map(|definition| definition.nodes)
}

fn parse_node_arg(arg: &str) -> Result<(&str, &str, &str)> {
    let invalid = || {
        Error::new(
            "INVALID_NODE_ARG",
            format!("节点参数格式错误：{arg}，应为 nodeId:fieldName=value。"),
        )
    };
    let (id, rest) = arg.split_once(':').ok_or_else(invalid)?;
    let (field, value) = rest.split_once('=').ok_or_else(invalid)?;
    Ok((id, field, value))
}

fn upsert_node(nodes: &mut Vec<Value>, id: &str, field: &str, value: &str) {
    let target = nodes.iter_mut().find(|node| {
        node["fieldName"] == field
            && match &node["nodeId"] {
                Value::String(s) => s == id,
                Value::Number(n) => n.to_string() == id,
                _ => false,
            }
    });
    if let Some(node) = target {
        node["fieldValue"] = value.into();
    } else {
        nodes.push(json!({"nodeId": id, "fieldName": field, "fieldValue": value}));
    }
}

fn expand_home(value: &str) -> PathBuf {
    let path = Path::new(value);
    if let (Ok(rest), Some(home)) = (path.strip_prefix("~"), std::env::home_dir()) {
        return home.join(rest);
    }
    path.to_owned()
}

fn apply_modifications(
    nodes: &mut Vec<Value>,
    node_args: &[String],
    file_args: &[String],
    mut upload: impl FnMut(&Path) -> Result<Value>,
) -> Result<()> {
    for arg in node_args {
        let (id, field, value) = parse_node_arg(arg)?;
        upsert_node(nodes, id, field, value);
    }
    for arg in file_args {
        let (id, field, value) = parse_node_arg(arg)?;
        let path = expand_home(value);
        if !path.exists() {
            return Err(Error::new(
                "FILE_NOT_FOUND",
                format!("文件不存在：{}", path.display()),
            ));
        }
        let data = upload(&path)?;
        let name = data["fileName"]
            .as_str()
            .filter(|s| !s.is_empty())
            .ok_or_else(|| Error::new("UPLOAD_FAILED", "上传成功但响应中没有 fileName。"))?;
        upsert_node(nodes, id, field, name);
    }
    Ok(())
}

fn submit_body(key: &str, id: u64, nodes: Vec<Value>, instance_type: &str) -> Value {
    let mut body = json!({"apiKey": key, "webappId": id});
    body["nodeInfoList"] = Value::Array(nodes);
    if !instance_type.is_empty() && instance_type != "default" {
        body["instanceType"] = instance_type.into();
    }
    body
}

fn check_submit(response: &Value) -> Result<()> {
    check_response(response, "SUBMIT_FAILED", "提交 AI 应用失败。")?;
    let data = &response["data"];
    let id = &data["taskId"];
    if id.is_null() || id == "" || id == 0 || id == false {
        let mut error = Error::new("SUBMIT_FAILED", "提交成功但响应中没有 taskId。");
        error.detail = response.clone();
        return Err(error);
    }
    if let Some(tips) = data["promptTips"]
        .as_str()
        .filter(|s| s.contains("node_errors"))
    {
        let mut error = Error::new("NODE_ERRORS", "工作流节点校验失败。");
        error.detail = tips.into();
        return Err(error);
    }
    Ok(())
}
