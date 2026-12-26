use crate::{
    Error, Result,
    config::{ConfigOverrides, ConfigScope, ConfigStore},
};
use clap::Subcommand;
use serde_json::{Value, json};
use std::path::PathBuf;

#[derive(Subcommand)]
pub(crate) enum Auth {
    /// 将 RunningHub API Key 保存到家目录配置
    SetKey {
        /// 要保存的 RunningHub API Key。
        key: String,
    },
    /// 查看配置来源及脱敏密钥
    Show,
    /// 设置默认结果目录
    SetOutputDir {
        /// 保存生成结果的目录。
        directory: PathBuf,
    },
}

pub(crate) struct Context {
    pub json: bool,
    pub verbose: bool,
    pub output_dir: PathBuf,
    database: PathBuf,
    key: Option<String>,
    source: &'static str,
}

impl Context {
    pub fn load(
        cli: Option<String>,
        dir: Option<PathBuf>,
        database: Option<PathBuf>,
        json: bool,
        verbose: bool,
    ) -> Result<Self> {
        let store = ConfigStore::load()?;
        let resolved = store.resolve(ConfigOverrides {
            api_key: cli,
            output_dir: dir,
            database_path: database,
        });
        Ok(Self {
            json,
            verbose,
            output_dir: resolved.output_dir,
            database: resolved.database_path,
            key: resolved.api_key,
            source: resolved.api_key_source,
        })
    }

    pub fn key(&self) -> Result<&str> {
        self.key.as_deref().ok_or_else(|| {
            Error::new(
                "NO_API_KEY",
                "缺少 API Key，请运行 `dance-replacement config set api_key <你的API Key>`",
            )
        })
    }

    pub fn optional_key(&self) -> Option<&str> {
        self.key.as_deref()
    }

    pub fn database_path(&self) -> Result<PathBuf> {
        Ok(self.database.clone())
    }

    pub fn app_output_root(&self) -> PathBuf {
        self.output_dir.clone()
    }

    fn prefix(&self) -> Option<String> {
        self.key.as_ref().map(|key| {
            if key.chars().count() > 4 {
                format!("{}****", key.chars().take(4).collect::<String>())
            } else {
                "****".to_owned()
            }
        })
    }

    pub fn redact(&self, value: &mut Value) {
        let Some(key) = &self.key else {
            return;
        };
        match value {
            Value::String(text) => *text = text.replace(key, "****"),
            Value::Array(values) => values.iter_mut().for_each(|item| self.redact(item)),
            Value::Object(values) => values.values_mut().for_each(|item| self.redact(item)),
            _ => {}
        }
    }

    pub fn auth(&self, command: Auth) -> Result<Value> {
        let store = ConfigStore::load()?;
        match command {
            Auth::Show => {
                let mut value = store.show(ConfigOverrides {
                    api_key: self.key.clone(),
                    output_dir: Some(self.output_dir.clone()),
                    database_path: Some(self.database.clone()),
                });
                value["key_source"] = json!(if self.source == "home" {
                    "config"
                } else {
                    self.source
                });
                value["key_prefix"] = json!(self.prefix());
                value["output_dir"] = json!(self.output_dir);
                Ok(value)
            }
            Auth::SetKey { key } => {
                let path = store.set("api_key", &key, ConfigScope::Home)?;
                Ok(json!({"status":"saved","config_path":path}))
            }
            Auth::SetOutputDir { directory } => {
                let path = store.set(
                    "output_dir",
                    &directory.display().to_string(),
                    ConfigScope::Home,
                )?;
                Ok(json!({"status":"saved","config_path":path}))
            }
        }
    }

    pub fn check(&self) -> Result<Value> {
        let Ok(key) = self.key() else {
            return Ok(json!({
                "status":"no_key",
                "key_source":self.source,
                "message":"缺少 API Key，请运行 dance-replacement config doctor"
            }));
        };
        let response = self
            .client()?
            .post("/uc/openapi/accountStatus", &json!({"apikey":key}));
        let body = match response {
            Ok(value) if value["code"] == 0 => value,
            Err(error) if error.code != "AUTH_FAILED" => return Err(error),
            _ => {
                return Ok(json!({
                    "status":"invalid_key",
                    "key_source":self.source,
                    "key_prefix":self.prefix(),
                    "message":"密钥验证失败"
                }));
            }
        };
        let data = &body["data"];
        let field = |key: &str, default: &str| {
            if data[key].is_null() {
                Value::from(default)
            } else {
                data[key].clone()
            }
        };
        let amount = field("remainMoney", "0");
        let balance = amount
            .as_str()
            .map(str::to_owned)
            .unwrap_or_else(|| amount.to_string());
        let status = if balance.parse::<f64>().unwrap_or_default() > 0.0 {
            "ready"
        } else {
            "no_balance"
        };
        Ok(json!({
            "status":status,
            "key_prefix":self.prefix(),
            "key_source":self.source,
            "balance":balance,
            "currency":field("currency","CNY"),
            "coins":field("remainCoins","0"),
            "running_tasks":field("currentTaskCounts","0"),
            "api_type":field("apiType","")
        }))
    }
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
