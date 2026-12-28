use std::path::{Path, PathBuf};

use serde_json::{Value, json};

use crate::{Error, Result, registry};

pub fn upsert_node(nodes: &mut Vec<Value>, id: &str, field: &str, value: &str) {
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

pub fn apply_registered_parameters(
    nodes: &mut Vec<Value>,
    resolved: &[registry::ResolvedParameter],
    mut upload: impl FnMut(&Path) -> Result<Value>,
) -> Result<()> {
    for item in resolved {
        let mut text = item
            .value
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| item.value.to_string());
        if item.parameter.parameter_type == registry::ParameterType::File
            && item.source != registry::ParameterValueSource::RemoteDefault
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
        if let Some(node) = nodes.iter_mut().find(|node| {
            node["nodeId"] == item.parameter.node_id
                && node["fieldName"] == item.parameter.field_name
        }) {
            node["description"] = item.parameter.description.clone().into();
        }
    }
    Ok(())
}

pub fn shortcut_overrides(
    app: &registry::App,
    video: Option<&str>,
    images: &[String],
) -> Result<Vec<(String, Value)>> {
    let mut used = std::collections::HashSet::new();
    let mut values = Vec::new();
    if let Some(path) = video {
        let parameter = file_shortcut_parameter(app, registry::MediaKind::Video, &used)
            .ok_or_else(|| {
                Error::new("SHORTCUT_PARAMETER_NOT_FOUND", "应用没有可用的视频文件参数")
            })?;
        used.insert(parameter.name.clone());
        values.push((parameter.name.clone(), json!(path)));
    }
    for path in images {
        let parameter = file_shortcut_parameter(app, registry::MediaKind::Image, &used)
            .ok_or_else(|| {
                Error::new("SHORTCUT_PARAMETER_NOT_FOUND", "应用没有足够的图片文件参数")
            })?;
        used.insert(parameter.name.clone());
        values.push((parameter.name.clone(), json!(path)));
    }
    Ok(values)
}

fn file_shortcut_parameter<'a>(
    app: &'a registry::App,
    kind: registry::MediaKind,
    used: &std::collections::HashSet<String>,
) -> Option<&'a registry::AppParameter> {
    let candidates = app.parameters.iter().filter(|parameter| {
        parameter.active
            && parameter.parameter_type == registry::ParameterType::File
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

pub fn expand_home(value: &str) -> PathBuf {
    let path = Path::new(value);
    if let (Ok(rest), Some(home)) = (path.strip_prefix("~"), std::env::home_dir()) {
        return home.join(rest);
    }
    path.to_owned()
}
