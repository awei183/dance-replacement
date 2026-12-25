use crate::{Error, Result};
use clap::Subcommand;
use serde_json::{Value, json};
use std::{
    env, fs,
    io::Write,
    path::{Path, PathBuf},
};
use toml_edit::{DocumentMut, value};

#[derive(Subcommand)]
pub(crate) enum Auth {
    /// 将 RunningHub API Key 保存到本地配置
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
    output_dir_explicit: bool,
    database: Option<PathBuf>,
    path: PathBuf,
    key: Option<String>,
    source: &'static str,
}

fn valid(key: &str) -> Option<String> {
    match key.trim() {
        "" | "your_api_key_here" | "<your_api_key>" | "YOUR_API_KEY" | "RUNNINGHUB_API_KEY" => None,
        s => Some(s.into()),
    }
}

fn home() -> PathBuf {
    env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}
fn expand(p: &Path) -> PathBuf {
    p.strip_prefix("~")
        .map_or_else(|_| p.to_owned(), |rest| home().join(rest))
}
fn legacy() -> Option<String> {
    legacy_from_path(&home().join(".openclaw/openclaw.json"))
}

fn legacy_from_path(path: &Path) -> Option<String> {
    let data: Value = serde_json::from_slice(&fs::read(path).ok()?).ok()?;
    let item = &data["skills"]["entries"]["runninghub"];
    [&item["apiKey"], &item["env"]["RUNNINGHUB_API_KEY"]]
        .into_iter()
        .find_map(|s| valid(s.as_str()?))
}

fn resolve_key(
    cli: Option<String>,
    env: Option<String>,
    config: Option<String>,
    legacy: Option<String>,
) -> (Option<String>, &'static str) {
    [
        (cli, "cli"),
        (env, "env"),
        (config, "config"),
        (legacy, "openclaw"),
    ]
    .into_iter()
    .find_map(|(candidate, source)| Some((Some(valid(&candidate?)?), source)))
    .unwrap_or((None, "none"))
}

fn resolve_output_dir(
    explicit: Option<PathBuf>,
    env: Option<PathBuf>,
    configured: Option<PathBuf>,
) -> PathBuf {
    explicit
        .or(env)
        .or(configured)
        .unwrap_or_else(|| PathBuf::from("rh-output"))
}

impl Context {
    pub fn load(
        cli: Option<String>,
        dir: Option<PathBuf>,
        database: Option<PathBuf>,
        json: bool,
        verbose: bool,
    ) -> Self {
        let (var, default) = if cfg!(windows) {
            ("APPDATA", "AppData/Roaming")
        } else {
            ("XDG_CONFIG_HOME", ".config")
        };
        let path = env::var_os(var)
            .filter(|v| !v.is_empty())
            .map(PathBuf::from)
            .unwrap_or_else(|| home().join(default))
            .join("rh/config.toml");
        let doc = fs::read_to_string(&path)
            .ok()
            .and_then(|s| s.parse::<DocumentMut>().ok())
            .unwrap_or_default();
        let get = |k: &str| doc.get(k)?.as_str().filter(|s| !s.trim().is_empty());
        let (key, source) = resolve_key(
            cli,
            env::var("RUNNINGHUB_API_KEY").ok(),
            get("api_key").map(str::to_owned),
            legacy(),
        );
        let environment_output = env::var_os("RH_OUTPUT_DIR")
            .filter(|s| !s.is_empty())
            .map(PathBuf::from);
        let configured_output = get("output_dir").map(PathBuf::from);
        let output_dir_explicit =
            dir.is_some() || environment_output.is_some() || configured_output.is_some();
        let output_dir = resolve_output_dir(dir, environment_output, configured_output);
        Self {
            json,
            verbose,
            output_dir: expand(&output_dir),
            output_dir_explicit,
            database,
            path,
            key,
            source,
        }
    }
    pub fn key(&self) -> Result<&str> {
        self.key.as_deref().ok_or_else(|| {
            Error::new(
                "NO_API_KEY",
                "请设置 RUNNINGHUB_API_KEY 或执行 rh auth set-key",
            )
        })
    }
    pub fn optional_key(&self) -> Option<&str> {
        self.key.as_deref()
    }
    pub fn database_path(&self) -> Result<PathBuf> {
        crate::registry::configured_database_path(self.database.as_deref())
    }
    pub fn app_output_root(&self) -> PathBuf {
        if self.output_dir_explicit {
            self.output_dir.clone()
        } else {
            env::current_dir()
                .unwrap_or_else(|_| PathBuf::from("."))
                .join(".rh/outputs")
        }
    }
    fn prefix(&self) -> Option<String> {
        self.key.as_ref().map(|s| {
            if s.chars().count() > 4 {
                format!("{}****", s.chars().take(4).collect::<String>())
            } else {
                "****".into()
            }
        })
    }
    pub fn redact(&self, v: &mut Value) {
        let Some(key) = &self.key else { return };
        match v {
            Value::String(s) => *s = s.replace(key, "****"),
            Value::Array(a) => a.iter_mut().for_each(|v| self.redact(v)),
            Value::Object(m) => m.values_mut().for_each(|v| self.redact(v)),
            _ => (),
        }
    }
    pub fn auth(&self, cmd: Auth) -> Result<Value> {
        let (name, data) = match cmd {
            Auth::Show => {
                return Ok(
                    json!({"key_source":self.source,"key_prefix":self.prefix(),"config_path":self.path,"output_dir":self.output_dir}),
                );
            }
            Auth::SetKey { key } => (
                "api_key",
                valid(&key).ok_or_else(|| Error::new("INVALID_PARAM", "请输入有效密钥"))?,
            ),
            Auth::SetOutputDir { directory } => {
                ("output_dir", expand(&directory).display().to_string())
            }
        };
        let mut doc = if self.path.try_exists()? {
            fs::read_to_string(&self.path)?
                .parse::<DocumentMut>()
                .map_err(|_| Error::new("INVALID_CONFIG", "配置文件格式错误，未覆盖"))?
        } else {
            DocumentMut::new()
        };
        doc[name] = value(data);
        let dir = self
            .path
            .parent()
            .ok_or_else(|| Error::new("INVALID_CONFIG", "配置路径无效"))?;
        fs::create_dir_all(dir)?;
        let mut file = tempfile::NamedTempFile::new_in(dir)?;
        file.write_all(doc.to_string().as_bytes())?;
        file.persist(&self.path).map_err(|e| e.error)?;
        Ok(json!({"status":"saved","config_path":self.path}))
    }
    pub fn check(&self) -> Result<Value> {
        let Ok(key) = self.key() else {
            return Ok(
                json!({"status":"no_key","key_source":"none","message":"No API key configured"}),
            );
        };
        let response = self
            .client()?
            .post("/uc/openapi/accountStatus", &json!({"apikey":key}));
        let body = match response {
            Ok(v) if v["code"] == 0 => v,
            Err(e) if e.code != "AUTH_FAILED" => return Err(e),
            _ => {
                return Ok(
                    json!({"status":"invalid_key","key_source":self.source,"key_prefix":self.prefix(),"message":"密钥验证失败"}),
                );
            }
        };
        let data = &body["data"];
        let field = |k: &str, default: &str| {
            if data[k].is_null() {
                Value::from(default)
            } else {
                data[k].clone()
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
        Ok(
            json!({"status":status,"key_prefix":self.prefix(),"key_source":self.source,"balance":balance,"currency":field("currency","CNY"),"coins":field("remainCoins","0"),"running_tasks":field("currentTaskCounts","0"),"api_type":field("apiType","")}),
        )
    }
}

#[cfg(test)]
#[path = "config_tests.rs"]
mod tests;
