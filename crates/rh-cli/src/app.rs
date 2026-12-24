use std::{
    path::{Path, PathBuf},
    time::{SystemTime, UNIX_EPOCH},
};

use rh_cli::{
    api::TaskTarget,
    app_import::{parse_definition, parse_webapp_id},
};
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
        /// 本次执行的 JSON 参数对象。
        #[arg(
            long = "json-params",
            visible_alias = "params-json",
            value_name = "JSON"
        )]
        json_params: Option<String>,
        /// 视频文件快捷参数，映射到视频文件节点。
        #[arg(long)]
        video: Option<String>,
        /// 图片文件快捷参数，可重复并依次映射到图片文件节点。
        #[arg(long = "image")]
        image: Vec<String>,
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
                json_params,
                video,
                image,
                output,
                r#async,
                max_concurrency,
            } => run_app(
                ctx,
                registry,
                RunOptions {
                    webapp,
                    node,
                    file,
                    instance_type,
                    param,
                    json_params,
                    video,
                    image,
                    output,
                    r#async,
                    max_concurrency,
                },
            ),
        }
    }
}

struct RunOptions {
    webapp: String,
    node: Vec<String>,
    file: Vec<String>,
    instance_type: String,
    param: Vec<String>,
    json_params: Option<String>,
    video: Option<String>,
    image: Vec<String>,
    output: Option<String>,
    r#async: bool,
    max_concurrency: Option<u32>,
}

fn run_app(
    ctx: &Context,
    registry: &mut rh_cli::registry::Registry,
    options: RunOptions,
) -> Result<Value> {
    let key = ctx.key()?;
    let (registered, id, numeric_id) = resolve_run_target(registry, &options.webapp)?;
    if let Some(app) = &registered {
        registry.ensure_execution_capacity(&app.id, options.max_concurrency)?;
    }
    let client = ctx.client()?;
    let prepared = prepare_run_nodes(&client, key, &id, &registered, &options)?;
    let body = submit_body(key, numeric_id, prepared.nodes, &options.instance_type);
    let mut execution = registered.as_ref().map(|app| {
        rh_cli::registry::Execution::new(
            &app.id,
            json!({
                "parameters": prepared.parameters,
                "nodes": body["nodeInfoList"],
                "direct": {
                    "node": options.node,
                    "file": options.file,
                },
                "webappId": id,
            }),
        )
    });
    if let Some(record) = &mut execution {
        record.started_at = Some(now_ms());
        registry.reserve_execution(record, options.max_concurrency)?;
    }
    if options.r#async {
        submit_async_run(registry, &client, &body, execution)
    } else {
        let app_name = registered
            .as_ref()
            .map_or(id.as_ref(), |app| app.name.as_str());
        submit_sync_run(
            ctx,
            registry,
            &client,
            &body,
            execution,
            options.output.as_deref(),
            app_name,
        )
    }
}

struct PreparedRun {
    nodes: Vec<Value>,
    parameters: Vec<Value>,
}

fn resolve_run_target(
    registry: &rh_cli::registry::Registry,
    selector: &str,
) -> Result<(Option<rh_cli::registry::App>, String, u64)> {
    let (registered, remote_selector) = registered_app_for_run(registry, selector)?;
    let id = parse_webapp_id(&remote_selector)?.to_owned();
    let numeric_id = id.parse::<u64>().map_err(|_| invalid_id(selector))?;
    let registered = match registered {
        Some(app) => Some(app),
        None => registry.app_by_remote_id(&id)?,
    };
    Ok((registered, id, numeric_id))
}

fn prepare_run_nodes(
    client: &Client,
    key: &str,
    id: &str,
    registered: &Option<rh_cli::registry::App>,
    options: &RunOptions,
) -> Result<PreparedRun> {
    let mut nodes = get_nodes(client, key, id)?;
    let mut parameters = Vec::new();
    if let Some(app) = registered {
        let mut values = match options.json_params.as_deref() {
            Some(raw) => crate::assignment::parse_json_object(raw)?,
            None => Vec::new(),
        };
        values.extend(crate::assignment::parse_assignments(&options.param)?);
        values.extend(shortcut_overrides(
            app,
            options.video.as_deref(),
            &options.image,
        )?);
        let resolved = app.resolve_parameters(&values)?;
        parameters = parameter_snapshot(&resolved)?;
        apply_registered_parameters(&mut nodes, &resolved, |path| client.upload(path))?;
    } else if !options.param.is_empty()
        || options.json_params.is_some()
        || options.video.is_some()
        || !options.image.is_empty()
    {
        return Err(Error::new(
            "APP_NOT_REGISTERED",
            "使用参数覆盖或快捷参数前请先导入应用",
        ));
    }
    apply_modifications(&mut nodes, &options.node, &options.file, |path| {
        client.upload(path)
    })?;
    Ok(PreparedRun { nodes, parameters })
}

fn submit_async_run(
    registry: &mut rh_cli::registry::Registry,
    client: &Client,
    body: &Value,
    execution: Option<rh_cli::registry::Execution>,
) -> Result<Value> {
    let mut execution = execution;
    let task_id = match client.submit_async("/task/openapi/ai-app/run", body) {
        Ok(task_id) => task_id,
        Err(error) => return Err(fail_run(registry, &mut execution, error)),
    };
    if let Some(mut record) = execution {
        record.mark_submitted(task_id.clone());
        registry.upsert_execution(&record)?;
    }
    Ok(json!({"task_id": task_id, "status": "submitted"}))
}

fn submit_sync_run(
    ctx: &Context,
    registry: &mut rh_cli::registry::Registry,
    client: &Client,
    body: &Value,
    execution: Option<rh_cli::registry::Execution>,
    output: Option<&str>,
    app_name: &str,
) -> Result<Value> {
    let mut execution = execution;
    let response = match client.post("/task/openapi/ai-app/run", body) {
        Ok(response) => response,
        Err(error) => return Err(fail_run(registry, &mut execution, error)),
    };
    if let Err(error) = check_submit(&response) {
        return Err(fail_run(registry, &mut execution, error));
    }
    record_submitted_task(registry, &mut execution, &response)?;
    let result = match ctx.finish(client, response, output, TaskTarget::App { app_name }) {
        Ok(result) => result,
        Err(error) => return Err(fail_run(registry, &mut execution, error)),
    };
    if let Some(mut record) = execution {
        record.mark_succeeded_from_result(&result, now_ms());
        registry.upsert_execution(&record)?;
    }
    Ok(result)
}

fn registered_app_for_run(
    registry: &rh_cli::registry::Registry,
    selector: &str,
) -> Result<(Option<rh_cli::registry::App>, String)> {
    match registry.find_app(selector) {
        Ok(app) => {
            let remote = app.remote_id.clone();
            Ok((Some(app), remote))
        }
        Err(error) if error.code == "APP_NOT_FOUND" => Ok((None, selector.to_owned())),
        Err(error) => Err(error),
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
) -> Result<()> {
    execution.mark_failed(error.message.clone(), now_ms());
    registry.upsert_execution(execution)
}

fn mark_execution_failed_if_definitive(
    registry: &mut rh_cli::registry::Registry,
    execution: &mut Option<rh_cli::registry::Execution>,
    error: &Error,
) -> Result<()> {
    if execution_error_is_definitive(error)
        && let Some(record) = execution
    {
        mark_execution_failed(registry, record, error)?;
    }
    Ok(())
}

fn fail_run(
    registry: &mut rh_cli::registry::Registry,
    execution: &mut Option<rh_cli::registry::Execution>,
    error: Error,
) -> Error {
    match mark_execution_failed_if_definitive(registry, execution, &error) {
        Ok(()) => error,
        Err(history) => attach_history_error(error, history),
    }
}

fn attach_history_error(mut original: Error, history: Error) -> Error {
    let original_detail = std::mem::replace(&mut original.detail, Value::Null);
    original.detail = json!({
        "original_detail": original_detail,
        "history_error": {
            "code": history.code,
            "message": history.message,
        }
    });
    original
}

fn execution_error_is_definitive(error: &Error) -> bool {
    !matches!(error.code, "API_ERROR" | "TASK_TIMEOUT")
}

fn record_submitted_task(
    registry: &mut rh_cli::registry::Registry,
    execution: &mut Option<rh_cli::registry::Execution>,
    response: &Value,
) -> Result<()> {
    let task_id = rh_cli::api::task_id_from_response(response);
    let (Some(record), Some(task_id)) = (execution.as_mut(), task_id) else {
        return Ok(());
    };
    record.mark_submitted(task_id);
    record.mark_running();
    registry.upsert_execution(record)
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

fn apply_registered_parameters(
    nodes: &mut Vec<Value>,
    resolved: &[rh_cli::registry::ResolvedParameter],
    mut upload: impl FnMut(&Path) -> Result<Value>,
) -> Result<()> {
    for item in resolved {
        let mut text = item
            .value
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| item.value.to_string());
        if item.parameter.parameter_type == rh_cli::registry::ParameterType::File
            && item.source != rh_cli::registry::ParameterValueSource::RemoteDefault
        {
            let path = expand_home(&text);
            if !path.is_file() {
                return Err(Error::new(
                    "FILE_NOT_FOUND",
                    format!("文件不存在：{}", path.display()),
                ));
            }
            let data = upload(&path)?;
            text = data["fileName"]
                .as_str()
                .filter(|name| !name.is_empty())
                .ok_or_else(|| Error::new("UPLOAD_FAILED", "上传成功但响应中没有 fileName。"))?
                .to_owned();
        }
        upsert_node(
            nodes,
            &item.parameter.node_id,
            &item.parameter.field_name,
            &text,
        );
    }
    Ok(())
}

fn shortcut_overrides(
    app: &rh_cli::registry::App,
    video: Option<&str>,
    images: &[String],
) -> Result<Vec<(String, Value)>> {
    let mut used = std::collections::HashSet::new();
    let mut values = Vec::new();
    if let Some(path) = video {
        let parameter = file_shortcut_parameter(app, rh_cli::registry::MediaKind::Video, &used)
            .ok_or_else(|| {
                Error::new("SHORTCUT_PARAMETER_NOT_FOUND", "应用没有可用的视频文件参数")
            })?;
        used.insert(parameter.name.clone());
        values.push((parameter.name.clone(), json!(path)));
    }
    for path in images {
        let parameter = file_shortcut_parameter(app, rh_cli::registry::MediaKind::Image, &used)
            .ok_or_else(|| {
                Error::new("SHORTCUT_PARAMETER_NOT_FOUND", "应用没有足够的图片文件参数")
            })?;
        used.insert(parameter.name.clone());
        values.push((parameter.name.clone(), json!(path)));
    }
    Ok(values)
}

fn file_shortcut_parameter<'a>(
    app: &'a rh_cli::registry::App,
    kind: rh_cli::registry::MediaKind,
    used: &std::collections::HashSet<String>,
) -> Option<&'a rh_cli::registry::AppParameter> {
    let candidates = app.parameters.iter().filter(|parameter| {
        parameter.active
            && parameter.parameter_type == rh_cli::registry::ParameterType::File
            && parameter.media_kind == Some(kind)
            && !used.contains(&parameter.name)
    });
    let exact_name = kind.as_str();
    let mut matching = candidates.clone();
    matching
        .find(|parameter| {
            parameter.name.eq_ignore_ascii_case(exact_name)
                || parameter.field_name.eq_ignore_ascii_case(exact_name)
        })
        .or_else(|| candidates.into_iter().next())
}

fn parameter_snapshot(resolved: &[rh_cli::registry::ResolvedParameter]) -> Result<Vec<Value>> {
    resolved
        .iter()
        .map(|item| {
            let mut snapshot = json!({
                "name": item.parameter.name,
                "node_id": item.parameter.node_id,
                "field_name": item.parameter.field_name,
                "value": item.value,
                "source": item.source,
            });
            if let Some(kind) = item.parameter.media_kind {
                snapshot["media_kind"] = json!(kind);
            }
            if item.parameter.parameter_type == rh_cli::registry::ParameterType::File
                && item.source != rh_cli::registry::ParameterValueSource::RemoteDefault
            {
                let raw_path = item.value.as_str().ok_or_else(|| {
                    Error::new(
                        "INVALID_PARAMETER",
                        format!("参数 {} 的值不是文件路径", item.parameter.name),
                    )
                })?;
                let path = expand_home(raw_path);
                let metadata = std::fs::metadata(&path)?;
                snapshot["local_file"] = json!({
                    "path": std::fs::canonicalize(&path)?,
                    "size_bytes": metadata.len(),
                });
            }
            Ok(snapshot)
        })
        .collect()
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
