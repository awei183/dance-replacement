use clap::Subcommand;
use rh_cli::{
    Result,
    app_import::{self, parse_webapp_id},
    registry::{App, Registry},
};
use serde_json::{Value, json};

#[derive(Subcommand)]
pub(crate) enum RegistryCommand {
    /// 显示当前实际使用的注册库路径
    Path,
    /// 从 RunningHub 应用 URL 导入或更新应用
    Import {
        /// RunningHub AI 应用 URL 或 API URL。
        url: String,
        /// 本地应用名称；省略时使用远程应用名称。
        #[arg(long)]
        name: Option<String>,
        /// 应用说明。
        #[arg(long)]
        description: Option<String>,
    },
    /// 列出已注册应用
    List,
    /// 查看应用详情和节点参数
    Show {
        /// 本地 UUID、应用名称或 RunningHub 远程应用 ID。
        app: String,
    },
    /// 查看应用参数。
    Params { app: String },
    /// 查看应用执行历史。
    History { app: String },
    /// 设置应用默认参数，格式为 name=value。
    SetDefault {
        app: String,
        #[arg(long = "param", value_name = "NAME=VALUE")]
        param: Vec<String>,
    },
    /// 重新读取远端节点定义并更新本地参数。
    Refresh { app: String },
    /// 软删除应用；保留参数和执行历史。
    Delete { app: String },
    /// 恢复已软删除的应用。
    Restore { app: String },
    /// 设置应用并发任务上限。
    SetConcurrency {
        app: String,
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
        max_concurrency: u32,
    },
}

impl RegistryCommand {
    pub(crate) fn run(self, ctx: &crate::Context, registry: &mut Registry) -> Result<Value> {
        match self {
            Self::Path => Ok(json!({"database_path": registry.path()})),
            Self::Import {
                url,
                name,
                description,
            } => {
                // Validate the URL before requiring credentials so input errors are immediate.
                parse_webapp_id(&url)?;
                let key = ctx.key()?;
                let client = ctx.client()?;
                let (app, created) = app_import::import_app(
                    registry,
                    &client,
                    key,
                    &url,
                    name.as_deref(),
                    description.as_deref(),
                )?;
                let mut value = to_value(&app)?;
                value["status"] = json!(if created { "imported" } else { "updated" });
                Ok(value)
            }
            Self::List => registry
                .list_apps()?
                .iter()
                .map(app_summary)
                .collect::<Result<Vec<_>>>()
                .map(Value::Array),
            Self::History { app } => {
                let app = find_app(registry, &app)?;
                to_value(&registry.list_executions(&app.id)?)
            }
            Self::Params { app } => {
                let app = find_app(registry, &app)?;
                Ok(json!({"app": app.name, "parameters": app.parameters}))
            }
            Self::SetDefault { app, param } => {
                let app = find_app(registry, &app)?;
                let values = parse_values(&param)?;
                to_value(&registry.set_defaults(&app.id, &values)?)
            }
            Self::Refresh { app } => {
                let app = find_app(registry, &app)?;
                let key = ctx.key()?;
                let client = ctx.client()?;
                let (app, summary) = app_import::refresh_app(registry, &client, key, &app)?;
                let mut value = to_value(&app)?;
                value["status"] = json!("refreshed");
                value["refresh"] = to_value(&summary)?;
                Ok(value)
            }
            Self::Delete { app } => {
                let app = find_app(registry, &app)?;
                to_value(&registry.set_app_active(&app.id, false)?)
            }
            Self::Restore { app } => {
                let app = find_app(registry, &app)?;
                to_value(&registry.set_app_active(&app.id, true)?)
            }
            Self::SetConcurrency {
                app,
                max_concurrency,
            } => {
                let app = find_app(registry, &app)?;
                to_value(&registry.set_max_concurrency(&app.id, max_concurrency)?)
            }
            Self::Show { app } => {
                let app = registry
                    .app(&app)?
                    .or(registry.app_by_name(&app)?)
                    .or(registry.app_by_remote_id(&app)?)
                    .ok_or_else(|| {
                        rh_cli::Error::new("APP_NOT_FOUND", format!("未找到已注册应用：{app}"))
                    })?;
                to_value(&app)
            }
        }
    }
}

fn find_app(registry: &Registry, value: &str) -> Result<App> {
    registry
        .app(value)?
        .or(registry.app_by_name(value)?)
        .or(registry.app_by_remote_id(value)?)
        .ok_or_else(|| rh_cli::Error::new("APP_NOT_FOUND", format!("未找到已注册应用：{value}")))
}

fn parse_values(items: &[String]) -> Result<Vec<(String, Value)>> {
    items
        .iter()
        .map(|item| {
            let (name, value) = item.split_once('=').ok_or_else(|| {
                rh_cli::Error::new("INVALID_PARAM", format!("参数格式错误：{item}"))
            })?;
            let value = if let Ok(v) = serde_json::from_str(value) {
                v
            } else {
                Value::String(value.into())
            };
            Ok((name.to_owned(), value))
        })
        .collect()
}

fn app_summary(app: &App) -> Result<Value> {
    Ok(json!({
        "id": app.id,
        "name": app.name,
        "remote_id": app.remote_id,
        "source_url": app.source_url,
        "description": app.description,
        "active": app.active,
        "max_concurrency": app.max_concurrency,
        "node_count": app.parameters.len(),
    }))
}

fn to_value<T: serde::Serialize>(value: &T) -> Result<Value> {
    serde_json::to_value(value).map_err(|error| rh_cli::Error::new("JSON_ERROR", error.to_string()))
}
