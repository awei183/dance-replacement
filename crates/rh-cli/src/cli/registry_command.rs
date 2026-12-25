use crate::{
    Result,
    app_import::{self, parse_webapp_id},
    registry::{App, Registry},
};
use clap::Subcommand;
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
    Params {
        /// 本地 UUID、应用名称或 RunningHub 远程应用 ID。
        app: String,
    },
    /// 查看应用执行历史。
    History {
        /// 本地 UUID、应用名称或 RunningHub 远程应用 ID。
        app: String,
    },
    /// 设置应用默认参数，格式为 name=value。
    SetDefault {
        /// 本地 UUID、应用名称或 RunningHub 远程应用 ID。
        app: String,
        /// 参数默认值，可重复。使用 name=null 清除默认值。
        #[arg(long = "param", value_name = "NAME=VALUE")]
        param: Vec<String>,
    },
    /// 设置参数是否必填以及 select 参数的允许值。
    SetParam {
        /// 本地 UUID、应用名称或 RunningHub 远程应用 ID。
        app: String,
        /// 要配置的参数名称。
        name: String,
        /// 参数是否必填，取值为 true 或 false。
        #[arg(long, value_parser = clap::value_parser!(bool))]
        required: Option<bool>,
        /// select 参数的允许值，可重复。
        #[arg(long = "choice", value_name = "VALUE")]
        choice: Vec<String>,
        /// 清除 select 参数的允许值。
        #[arg(long, conflicts_with = "choice")]
        clear_choices: bool,
    },
    /// 重新读取远端节点定义并更新本地参数。
    Refresh {
        /// 本地 UUID、应用名称或 RunningHub 远程应用 ID。
        app: String,
    },
    /// 软删除应用；保留参数和执行历史。
    Delete {
        /// 本地 UUID、应用名称或 RunningHub 远程应用 ID。
        app: String,
    },
    /// 恢复已软删除的应用。
    Restore {
        /// 本地 UUID、应用名称或 RunningHub 远程应用 ID。
        app: String,
    },
    /// 设置应用并发任务上限。
    SetConcurrency {
        /// 本地 UUID、应用名称或 RunningHub 远程应用 ID。
        app: String,
        /// 允许同时执行的任务数，至少为 1。
        #[arg(long, value_parser = clap::value_parser!(u32).range(1..))]
        max_concurrency: u32,
    },
}

impl RegistryCommand {
    pub(crate) fn run(self, ctx: &super::Context, registry: &mut Registry) -> Result<Value> {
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
                let app = registry.find_app(&app)?;
                to_value(&registry.list_executions(&app.id)?)
            }
            Self::Params { app } => {
                let app = registry.find_app(&app)?;
                Ok(json!({"app": app.name, "parameters": app.parameters}))
            }
            Self::SetDefault { app, param } => {
                let app = registry.find_app(&app)?;
                let values = super::assignment::parse_assignments(&param)?;
                to_value(&registry.set_defaults(&app.id, &values)?)
            }
            Self::SetParam {
                app,
                name,
                required,
                choice,
                clear_choices,
            } => {
                let app = registry.find_app(&app)?;
                let allowed_values = if clear_choices {
                    Some(Vec::new())
                } else if choice.is_empty() {
                    None
                } else {
                    Some(
                        choice
                            .iter()
                            .map(|value| super::assignment::parse_cli_value(value))
                            .collect(),
                    )
                };
                to_value(&registry.configure_parameter(&app.id, &name, required, allowed_values)?)
            }
            Self::Refresh { app } => {
                let app = registry.find_app(&app)?;
                let key = ctx.key()?;
                let client = ctx.client()?;
                let (app, summary) = app_import::refresh_app(registry, &client, key, &app)?;
                let mut value = to_value(&app)?;
                value["status"] = json!("refreshed");
                value["refresh"] = to_value(&summary)?;
                Ok(value)
            }
            Self::Delete { app } => {
                let app = registry.find_app(&app)?;
                to_value(&registry.set_app_active(&app.id, false)?)
            }
            Self::Restore { app } => {
                let app = registry.find_app(&app)?;
                to_value(&registry.set_app_active(&app.id, true)?)
            }
            Self::SetConcurrency {
                app,
                max_concurrency,
            } => {
                let app = registry.find_app(&app)?;
                to_value(&registry.set_max_concurrency(&app.id, max_concurrency)?)
            }
            Self::Show { app } => to_value(&registry.find_app(&app)?),
        }
    }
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
    serde_json::to_value(value).map_err(|error| crate::Error::new("JSON_ERROR", error.to_string()))
}
