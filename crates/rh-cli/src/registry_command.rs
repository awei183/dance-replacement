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

fn app_summary(app: &App) -> Result<Value> {
    Ok(json!({
        "id": app.id,
        "name": app.name,
        "remote_id": app.remote_id,
        "source_url": app.source_url,
        "description": app.description,
        "active": app.active,
        "node_count": app.parameters.len(),
    }))
}

fn to_value<T: serde::Serialize>(value: &T) -> Result<Value> {
    serde_json::to_value(value).map_err(|error| rh_cli::Error::new("JSON_ERROR", error.to_string()))
}
