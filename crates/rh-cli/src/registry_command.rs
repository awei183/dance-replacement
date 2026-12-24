use clap::Subcommand;
use rh_cli::{Result, registry::Registry};
use serde_json::{Value, json};

#[derive(Subcommand)]
pub(crate) enum RegistryCommand {
    /// 显示当前实际使用的注册库路径
    Path,
}

impl RegistryCommand {
    pub(crate) fn run(self, registry: &Registry) -> Result<Value> {
        match self {
            Self::Path => Ok(json!({"database_path": registry.path()})),
        }
    }
}
