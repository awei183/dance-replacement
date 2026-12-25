//! Port of HM-RunningHub/RH_CLI at 0ed2b31 (Apache-2.0). ../../LICENSE and
//! ../../capabilities.json (src/rh_cli/catalog/data/) are unchanged upstream blobs.
use clap::{Args, Subcommand};
use serde_json::{Value, json};

use super::Context;
use crate::{Error, Result, api::TaskTarget};

#[path = "model_menu.rs"]
mod menu;
pub(crate) use menu::{Image, Video};

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;

#[derive(Debug, Subcommand)]
pub(crate) enum Model {
    /// 列出端点，可按输出类型和任务过滤。
    List {
        /// 按输出类型过滤，例如 image、video 或 audio。
        #[arg(long = "type")]
        output_type: Option<String>,
        /// 按任务类型过滤，例如 image-to-video。
        #[arg(long)]
        task: Option<String>,
    },
    /// 查看端点定义和参数。
    Info {
        /// 端点名称，可用 rh model list 查询。
        endpoint: String,
    },
    /// 指定端点，或按任务选择排名最佳的端点。
    Run {
        /// 直接指定端点名称。
        #[arg(short, long)]
        endpoint: Option<String>,
        /// 未指定端点时，按任务类型选择排名最高的端点。
        #[arg(short, long)]
        task: Option<String>,
        #[command(flatten)]
        input: Input,
    },
}

#[derive(Debug, Default, Args)]
pub(crate) struct Input {
    /// 生成提示词。
    #[arg(short, long)]
    prompt: Option<String>,
    /// 输入视频的本地路径或 URL。
    #[arg(long)]
    video: Option<String>,
    /// 输入音频的本地路径或 URL。
    #[arg(long)]
    audio: Option<String>,
    #[command(flatten)]
    options: Options,
}

#[derive(Debug, Default, Args)]
struct Options {
    /// 输入图片，可重复。
    #[arg(short, long)]
    image: Vec<String>,
    /// 附加参数，可重复，后者优先。
    #[arg(long, value_name = "KEY=VALUE")]
    param: Vec<String>,
    /// 输出文件或目录。
    #[arg(short, long)]
    output: Option<String>,
}

fn catalog() -> Result<Value> {
    serde_json::from_str(include_str!("../../capabilities.json"))
        .map_err(|e| Error::new("CATALOG_NOT_FOUND", format!("无法解析端点目录：{e}")))
}

fn endpoints(catalog: &Value) -> &[Value] {
    catalog["endpoints"].as_array().map_or(&[], Vec::as_slice)
}

fn list(items: &[Value], kind: Option<&str>, task: Option<&str>) -> Value {
    let matches: Vec<_> = items
        .iter()
        .filter(|item| {
            kind.is_none_or(|s| s.is_empty() || item["output_type"] == s)
                && task.is_none_or(|s| s.is_empty() || item["task"] == s)
        })
        .collect();
    json!({"total": matches.len(), "endpoints": matches})
}

fn lookup<'a>(items: &'a [Value], id: &str) -> Result<&'a Value> {
    items
        .iter()
        .find(|item| item["endpoint"] == id)
        .ok_or_else(|| Error::new("ENDPOINT_NOT_FOUND", format!("找不到端点：{id}")))
}

fn select<'a>(items: &'a [Value], id: Option<&str>, task: Option<&str>) -> Result<&'a Value> {
    if let Some(id) = id.filter(|s| !s.is_empty()) {
        return lookup(items, id);
    }
    let task = task
        .filter(|s| !s.is_empty())
        .ok_or_else(|| Error::new("INVALID_COMMAND", "必须提供 --endpoint 或 --task。"))?;
    items
        .iter()
        .filter(|item| item["task"] == task)
        .min_by_key(|item| item["popularity"].as_i64().unwrap_or(99))
        .ok_or_else(|| {
            Error::new(
                "ENDPOINT_NOT_FOUND",
                format!("找不到 task 对应端点：{task}"),
            )
        })
}

impl Model {
    pub(crate) fn run(self, ctx: &Context) -> Result<Value> {
        let data = catalog()?;
        let items = endpoints(&data);
        match self {
            Self::List { output_type, task } => {
                Ok(list(items, output_type.as_deref(), task.as_deref()))
            }
            Self::Info { endpoint } => lookup(items, &endpoint).cloned(),
            Self::Run {
                endpoint,
                task,
                input,
            } => {
                let def = select(items, endpoint.as_deref(), task.as_deref())?;
                let client = ctx.client()?;
                let force = def["output_type"] == "video" || input.options.image.len() > 1;
                let body = payload(def, &input, |source| {
                    if force
                        || input.video.as_deref() == Some(source)
                        || input.audio.as_deref() == Some(source)
                    {
                        client.media_with_upload(source, true)
                    } else {
                        client.media(source)
                    }
                })?;
                let id = def["endpoint"].as_str().unwrap_or_default();
                let response = client.post(&format!("/openapi/v2/{id}"), &body)?;
                let kind = def["output_type"].as_str().unwrap_or_default();
                ctx.finish(
                    &client,
                    response,
                    input.options.output.as_deref(),
                    TaskTarget::Model { kind },
                )
            }
        }
    }
}

fn coerce(value: &str, kind: Option<&str>) -> Value {
    match kind {
        Some("BOOLEAN") => {
            return Value::Bool(matches!(
                value.to_ascii_lowercase().as_str(),
                "true" | "1" | "yes" | "y" | "on"
            ));
        }
        Some("INT") => {
            if let Ok(n) = value.trim().parse::<i64>() {
                return n.into();
            }
            if let Ok(n) = value.trim().parse::<u64>() {
                return n.into();
            }
        }
        Some("FLOAT") => {
            if let Some(n) = value.trim().parse::<f64>().ok().filter(|n| n.is_finite()) {
                return n.into();
            }
        }
        _ => {}
    }
    value.into()
}

fn payload(
    def: &Value,
    input: &Input,
    mut media: impl FnMut(&str) -> Result<String>,
) -> Result<Value> {
    let params = def["params"].as_array().map_or(&[][..], Vec::as_slice);
    let mut body = json!({});
    if let Some(prompt) = input.prompt.as_deref().filter(|s| !s.is_empty()) {
        let key = params
            .iter()
            .filter_map(|p| p["key"].as_str())
            .find(|k| matches!(*k, "prompt" | "text"))
            .unwrap_or("prompt");
        body[key] = prompt.into();
    }
    let mut image_params = params.iter().filter(|p| p["type"] == "IMAGE");
    let images = &input.options.image;
    match images.as_slice() {
        [] => {}
        [image] => {
            if let Some(p) = image_params.next() {
                let value = Value::String(media(image)?);
                body[key(p)] = if p["multiple"] == true {
                    Value::Array(vec![value])
                } else {
                    value
                };
            }
        }
        _ => {
            if let Some(p) = image_params.clone().find(|p| p["multiple"] == true) {
                let values = images
                    .iter()
                    .map(|s| media(s).map(Value::String))
                    .collect::<Result<_>>()?;
                body[key(p)] = Value::Array(values);
            } else {
                for (image, p) in images.iter().zip(image_params) {
                    body[key(p)] = media(image)?.into();
                }
            }
        }
    }
    for (kind, source) in [("VIDEO", &input.video), ("AUDIO", &input.audio)] {
        if let (Some(path), Some(p)) = (
            source.as_deref().filter(|s| !s.is_empty()),
            params.iter().find(|p| p["type"] == kind),
        ) {
            body[key(p)] = media(path)?.into();
        }
    }
    for item in &input.options.param {
        let (name, value) = item.split_once('=').ok_or_else(|| {
            Error::new(
                "INVALID_PARAM",
                format!("参数格式错误：{item}，应为 key=value。"),
            )
        })?;
        let kind = params
            .iter()
            .find(|p| p["key"] == name)
            .and_then(|p| p["type"].as_str());
        body[name] = coerce(value, kind);
    }
    for p in params {
        if p["required"] == true && body.get(key(p)).is_none() && p.get("default").is_some() {
            body[key(p)] = p["default"].clone();
        }
    }
    Ok(body)
}

fn key(param: &Value) -> &str {
    param["key"].as_str().unwrap_or_default()
}
