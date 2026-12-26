//! Shared configuration for the dance-replacement command line tools.

use crate::{Error, Result};
use serde_json::{Value, json};
use std::{
    env, fs,
    path::{Path, PathBuf},
};
use toml_edit::{DocumentMut, value};

pub const DEFAULT_OUTPUT_DIR: &str = "rh-output";
pub const DEFAULT_DATABASE_PATH: &str = ".rh/rh.sqlite3";
pub const DEFAULT_DOWNLOAD_DIR: &str = "downloads/douyin";
pub const BUILTIN_PERSON_IMAGE: &str = "builtin";

#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum ConfigScope {
    Workdir,
    Home,
}

#[derive(Clone, Debug, Default)]
pub struct ConfigOverrides {
    pub api_key: Option<String>,
    pub output_dir: Option<PathBuf>,
    pub database_path: Option<PathBuf>,
}

#[derive(Clone, Debug)]
pub struct ResolvedConfig {
    pub api_key: Option<String>,
    pub api_key_source: &'static str,
    pub output_dir: PathBuf,
    pub output_dir_source: &'static str,
    pub database_path: PathBuf,
    pub database_path_source: &'static str,
    pub download_dir: PathBuf,
    pub download_dir_source: &'static str,
    pub output_node: Option<String>,
    pub output_node_source: &'static str,
    pub person_image: Option<PathBuf>,
    pub person_image_source: &'static str,
    pub workdir_config: PathBuf,
    pub home_config: PathBuf,
}

pub struct ConfigStore {
    current_dir: PathBuf,
    home_dir: PathBuf,
    workdir_config: PathBuf,
    home_config: PathBuf,
    workdir: DocumentMut,
    home: DocumentMut,
    legacy: DocumentMut,
}

impl ConfigStore {
    pub fn load() -> Result<Self> {
        let home_dir = home_dir();
        Self::load_with_config_path(
            env::current_dir()?,
            home_dir.clone(),
            home_config_path(&home_dir),
        )
    }

    #[cfg(test)]
    pub fn load_at(current_dir: PathBuf, home_dir: PathBuf) -> Result<Self> {
        Self::load_with_config_path(
            current_dir,
            home_dir.clone(),
            home_dir.join(".config/dance-replacement/config.toml"),
        )
    }

    fn load_with_config_path(
        current_dir: PathBuf,
        home_dir: PathBuf,
        home_config: PathBuf,
    ) -> Result<Self> {
        let workdir_config = current_dir.join(".dance-replacement.toml");
        let legacy_config = legacy_config_path(&home_dir);
        Ok(Self {
            current_dir,
            home_dir,
            workdir_config: workdir_config.clone(),
            home_config: home_config.clone(),
            workdir: read_document(&workdir_config)?,
            home: read_document(&home_config)?,
            legacy: read_document(&legacy_config)?,
        })
    }

    pub fn resolve(&self, overrides: ConfigOverrides) -> ResolvedConfig {
        let (api_key, api_key_source) = resolve_secret(
            overrides.api_key,
            env::var("RUNNINGHUB_API_KEY").ok(),
            self.string("api_key"),
            self.legacy_string("api_key"),
        );
        let (output_dir, output_dir_source) = self.resolve_path(
            overrides.output_dir,
            env_path(["DANCE_REPLACEMENT_OUTPUT_DIR", "RH_OUTPUT_DIR"]),
            "output_dir",
            DEFAULT_OUTPUT_DIR,
        );
        let (database_path, database_path_source) = self.resolve_path(
            overrides.database_path,
            env_path(["DANCE_REPLACEMENT_DATABASE_PATH", "RH_DATABASE_PATH"]),
            "database_path",
            DEFAULT_DATABASE_PATH,
        );
        let (download_dir, download_dir_source) = self.resolve_path(
            None,
            env_path(["DANCE_REPLACEMENT_DOWNLOAD_DIR"]),
            "download_dir",
            DEFAULT_DOWNLOAD_DIR,
        );
        let (output_node, output_node_source) = match env::var("DANCE_REPLACEMENT_OUTPUT_NODE")
            .or_else(|_| env::var("RUNNINGHUB_OUTPUT_NODE"))
            .ok()
            .filter(|value| !value.trim().is_empty())
        {
            Some(value) => (Some(value), "env"),
            None => match self.string("output_node") {
                Some((value, source)) => (Some(value), source),
                None => (None, "default"),
            },
        };
        let (person_image, person_image_source) = match env::var("DANCE_REPLACEMENT_PERSON_IMAGE")
            .ok()
            .filter(|value| !value.trim().is_empty())
        {
            Some(value) => (Some(self.resolve_path_value(&value, "env")), "env"),
            None => match self.string("person_image") {
                Some((value, source)) if value == BUILTIN_PERSON_IMAGE => (None, source),
                Some((value, source)) => (Some(self.resolve_path_value(&value, source)), source),
                None => (None, "default"),
            },
        };
        ResolvedConfig {
            api_key,
            api_key_source,
            output_dir,
            output_dir_source,
            database_path,
            database_path_source,
            download_dir,
            download_dir_source,
            output_node,
            output_node_source,
            person_image,
            person_image_source,
            workdir_config: self.workdir_config.clone(),
            home_config: self.home_config.clone(),
        }
    }

    pub fn set(&self, key: &str, raw_value: &str, scope: ConfigScope) -> Result<PathBuf> {
        if !matches!(
            key,
            "api_key"
                | "output_dir"
                | "database_path"
                | "download_dir"
                | "output_node"
                | "person_image"
        ) {
            return Err(Error::new("UNKNOWN_CONFIG", format!("未知配置项：{key}")));
        }
        if key == "api_key" && valid_secret(raw_value).is_none() {
            return Err(Error::new("INVALID_CONFIG", "API Key 不能为空"));
        }
        if key == "person_image" && raw_value.trim().is_empty() {
            return Err(Error::new("INVALID_CONFIG", "人物参考图路径不能为空"));
        }
        let path = match scope {
            ConfigScope::Workdir => &self.workdir_config,
            ConfigScope::Home => &self.home_config,
        };
        let mut document = read_document(path)?;
        document[key] = value(raw_value.trim());
        write_document(path, &document)?;
        Ok(path.clone())
    }

    pub fn show(&self, overrides: ConfigOverrides) -> Value {
        let resolved = self.resolve(overrides);
        json!({
            "files": {
                "workdir": resolved.workdir_config,
                "home": resolved.home_config,
            },
            "api_key": {
                "value": redact(resolved.api_key.as_deref()),
                "source": resolved.api_key_source,
            },
            "output_dir": {
                "value": resolved.output_dir,
                "source": resolved.output_dir_source,
            },
            "database_path": {
                "value": resolved.database_path,
                "source": resolved.database_path_source,
            },
            "download_dir": {
                "value": resolved.download_dir,
                "source": resolved.download_dir_source,
            },
            "output_node": {
                "value": resolved.output_node,
                "source": resolved.output_node_source,
            },
            "person_image": {
                "value": resolved.person_image,
                "source": resolved.person_image_source,
                "builtin": resolved.person_image.is_none(),
            },
        })
    }

    pub fn get(&self, key: &str, overrides: ConfigOverrides, raw: bool) -> Result<Value> {
        let resolved = self.resolve(overrides);
        let (value, source) = match key {
            "api_key" => (
                if raw {
                    resolved.api_key.clone().unwrap_or_default()
                } else {
                    redact(resolved.api_key.as_deref())
                },
                resolved.api_key_source,
            ),
            "output_dir" => (
                resolved.output_dir.display().to_string(),
                resolved.output_dir_source,
            ),
            "database_path" => (
                resolved.database_path.display().to_string(),
                resolved.database_path_source,
            ),
            "download_dir" => (
                resolved.download_dir.display().to_string(),
                resolved.download_dir_source,
            ),
            "output_node" => (
                resolved.output_node.unwrap_or_default(),
                resolved.output_node_source,
            ),
            "person_image" => (
                resolved
                    .person_image
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| BUILTIN_PERSON_IMAGE.to_owned()),
                resolved.person_image_source,
            ),
            _ => {
                return Err(Error::new("UNKNOWN_CONFIG", format!("未知配置项：{key}")));
            }
        };
        Ok(json!({"key":key,"value":value,"source":source}))
    }

    pub fn doctor(&self, overrides: ConfigOverrides) -> Value {
        let resolved = self.resolve(overrides);
        let mut checks = Vec::new();
        let key_ok = resolved.api_key.is_some();
        checks.push(json!({
            "key": "api_key",
            "ok": key_ok,
            "value": redact(resolved.api_key.as_deref()),
            "source": resolved.api_key_source,
            "next": if key_ok { Value::Null } else { json!("运行 dance-replacement config set api_key <你的API Key>") },
        }));
        for (key, path, source) in [
            (
                "output_dir",
                &resolved.output_dir,
                resolved.output_dir_source,
            ),
            (
                "database_path",
                &resolved.database_path,
                resolved.database_path_source,
            ),
            (
                "download_dir",
                &resolved.download_dir,
                resolved.download_dir_source,
            ),
        ] {
            checks.push(json!({
                "key": key,
                "ok": path_is_usable(path),
                "value": path,
                "source": source,
                "next": if path_is_usable(path) { Value::Null } else { json!(format!("检查路径并运行 config set {key} <路径>")) },
            }));
        }
        let image_ok = resolved
            .person_image
            .as_ref()
            .is_none_or(|path| path.is_file());
        checks.push(json!({
            "key": "person_image",
            "ok": image_ok,
            "value": resolved.person_image,
            "source": resolved.person_image_source,
            "next": if image_ok { Value::Null } else { json!("运行 dance-replacement model set <图片路径>") },
        }));
        let ok = checks.iter().all(|check| check["ok"] == true);
        json!({"status": if ok { "ok" } else { "needs_attention" }, "checks": checks})
    }

    fn string(&self, key: &str) -> Option<(String, &'static str)> {
        self.workdir
            .get(key)
            .and_then(ItemString::string)
            .map(|value| (value, "workdir"))
            .or_else(|| {
                self.home
                    .get(key)
                    .and_then(ItemString::string)
                    .map(|value| (value, "home"))
            })
    }

    fn legacy_string(&self, key: &str) -> Option<String> {
        self.legacy.get(key).and_then(ItemString::string)
    }

    fn resolve_path(
        &self,
        explicit: Option<PathBuf>,
        environment: Option<(PathBuf, &'static str)>,
        key: &str,
        default: &str,
    ) -> (PathBuf, &'static str) {
        if let Some(path) = explicit {
            return (absolute_from(&self.current_dir, path), "cli");
        }
        if let Some((path, source)) = environment {
            return (absolute_from(&self.current_dir, path), source);
        }
        if let Some((value, source)) = self.string(key) {
            return (self.resolve_path_value(&value, source), source);
        }
        (self.current_dir.join(default), "default")
    }

    fn resolve_path_value(&self, raw: &str, source: &str) -> PathBuf {
        let path = expand_home(Path::new(raw), &self.home_dir);
        if path.is_absolute() {
            path
        } else if source == "home" {
            self.home_config
                .parent()
                .unwrap_or(&self.home_dir)
                .join(path)
        } else {
            self.current_dir.join(path)
        }
    }
}

fn home_dir() -> PathBuf {
    env::var_os(if cfg!(windows) { "USERPROFILE" } else { "HOME" })
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("."))
}

fn home_config_path(home: &Path) -> PathBuf {
    let base = env::var_os(if cfg!(windows) {
        "APPDATA"
    } else {
        "XDG_CONFIG_HOME"
    })
    .filter(|value| !value.is_empty())
    .map(PathBuf::from)
    .unwrap_or_else(|| {
        home.join(if cfg!(windows) {
            "AppData/Roaming"
        } else {
            ".config"
        })
    });
    base.join("dance-replacement/config.toml")
}

fn legacy_config_path(home: &Path) -> PathBuf {
    home.join(".config/rh/config.toml")
}

fn read_document(path: &Path) -> Result<DocumentMut> {
    if !path.is_file() {
        return Ok(DocumentMut::new());
    }
    fs::read_to_string(path)?
        .parse::<DocumentMut>()
        .map_err(|error| Error::new("INVALID_CONFIG", format!("配置文件格式无效：{error}")))
}

fn write_document(path: &Path, document: &DocumentMut) -> Result<()> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(path, document.to_string())?;
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        fs::set_permissions(path, fs::Permissions::from_mode(0o600))?;
    }
    Ok(())
}

fn valid_secret(raw: &str) -> Option<String> {
    match raw.trim() {
        "" | "your_api_key_here" | "<your_api_key>" | "YOUR_API_KEY" | "RUNNINGHUB_API_KEY" => None,
        value => Some(value.to_owned()),
    }
}

fn resolve_secret(
    cli: Option<String>,
    environment: Option<String>,
    workdir: Option<(String, &'static str)>,
    legacy: Option<String>,
) -> (Option<String>, &'static str) {
    cli.and_then(|value| valid_secret(&value).map(|value| (Some(value), "cli")))
        .or_else(|| {
            environment.and_then(|value| valid_secret(&value).map(|value| (Some(value), "env")))
        })
        .or_else(|| {
            workdir
                .and_then(|(value, source)| valid_secret(&value).map(|value| (Some(value), source)))
        })
        .or_else(|| {
            legacy.and_then(|value| valid_secret(&value).map(|value| (Some(value), "legacy")))
        })
        .unwrap_or((None, "missing"))
}

fn env_path<const N: usize>(names: [&str; N]) -> Option<(PathBuf, &'static str)> {
    names.into_iter().find_map(|name| {
        env::var_os(name)
            .filter(|value| !value.is_empty())
            .map(|value| (PathBuf::from(value), "env"))
    })
}

fn absolute_from(current_dir: &Path, path: PathBuf) -> PathBuf {
    let path = expand_home(&path, &home_dir());
    if path.is_absolute() {
        path
    } else {
        current_dir.join(path)
    }
}

fn expand_home(path: &Path, home: &Path) -> PathBuf {
    path.strip_prefix("~")
        .map_or_else(|_| path.to_owned(), |rest| home.join(rest))
}

fn path_is_usable(path: &Path) -> bool {
    if path.exists() {
        return true;
    }
    path.ancestors().skip(1).any(Path::is_dir)
}

fn redact(value: Option<&str>) -> String {
    value.map_or_else(String::new, |value| {
        if value.chars().count() > 4 {
            format!("{}****", value.chars().take(4).collect::<String>())
        } else {
            "****".to_owned()
        }
    })
}

trait ItemString {
    fn string(self) -> Option<String>;
}

impl ItemString for &toml_edit::Item {
    fn string(self) -> Option<String> {
        self.as_str()
            .filter(|value| !value.trim().is_empty())
            .map(str::to_owned)
    }
}
