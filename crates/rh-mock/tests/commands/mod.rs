//! Run the same command scenarios against both binaries via their Cargo test targets.
use serde_json::{Value, json};
use std::{fs, path::Path, process::Command};
use tempfile::TempDir;
use tokio::{net::TcpListener, runtime::Runtime};

pub const APP: &str = "2079168949203304450";
pub const VIDEO: &[u8] = include_bytes!("../../fixtures/sample.mp4");
const IMAGE: &[u8] = include_bytes!("../../fixtures/sample.png");
const KEY: &str = "local-test-key";

pub struct Mock {
    _runtime: Runtime,
    origin: String,
    pub dir: TempDir,
}

impl Mock {
    pub fn new(fail: bool) -> Self {
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .worker_threads(1)
            .enable_all()
            .build()
            .unwrap();
        let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0")).unwrap();
        let origin = format!("http://{}", listener.local_addr().unwrap());
        runtime.spawn(rh_mock::serve(listener, fail));
        let dir = tempfile::tempdir().unwrap();
        fs::write(dir.path().join("video.mp4"), VIDEO).unwrap();
        fs::write(dir.path().join("image.png"), IMAGE).unwrap();
        fs::write(
            dir.path().join(".dance-replacement.toml"),
            format!(
                "api_key = '{KEY}'\ndatabase_path = 'mock.sqlite3'\ntest_api_origin = '{origin}'\ntest_poll_delay_ms = '0'\n"
            ),
        )
        .unwrap();
        Self {
            _runtime: runtime,
            origin,
            dir,
        }
    }

    pub fn configure(&self, mut cmd: Command) -> Command {
        let root = self.dir.path();
        cmd.current_dir(root)
            .env("HOME", root)
            .env("USERPROFILE", root)
            .env("APPDATA", root)
            .env("XDG_CONFIG_HOME", root);
        cmd
    }

    fn json_command(&self, args: &[&str]) -> Command {
        let mut cmd = self.configure(super::rh_command());
        cmd.arg("--json").args(args);
        cmd
    }

    pub fn rh(&self, args: &[&str]) -> Value {
        let out = self.json_command(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        serde_json::from_slice(&out.stdout).unwrap()
    }

    fn error(&self, args: &[&str], code: &str) {
        let out = self.json_command(args).output().unwrap();
        assert_eq!(out.status.code(), Some(1), "{args:?}: {out:?}");
        assert!(out.stdout.is_empty());
        let error: Value = serde_json::from_slice(&out.stderr).unwrap();
        assert_eq!(error["error"], code, "{args:?}: {error}");
        assert!(!error.to_string().contains(KEY));
    }

    pub fn import(&self) -> Value {
        let app = self.rh(&["registry", "import", APP]);
        assert_eq!(app["status"], "imported");
        assert_eq!(app["remote_id"], APP);
        app
    }

    fn check_file(&self, result: &Value, path: &str, expected: &[u8]) {
        let file = self.dir.path().join(path);
        assert_eq!(result["files"], json!([file.canonicalize().unwrap()]));
        assert_eq!(result["cost"], "0");
        assert_eq!(fs::read(file).unwrap(), expected);
    }
}

#[test]
fn help_matches_help_flag_at_every_level() {
    let mock = Mock::new(false);
    let mut pending = vec![Vec::<String>::new()];
    let mut leaves = 0;
    while let Some(path) = pending.pop() {
        let flag = mock
            .configure(super::rh_command())
            .args(&path)
            .arg("--help")
            .output()
            .unwrap();
        let help = mock
            .configure(super::rh_command())
            .arg("help")
            .args(&path)
            .output()
            .unwrap();
        assert!(
            flag.status.success() && help.status.success(),
            "{path:?}: {flag:?} {help:?}"
        );
        let page = String::from_utf8(flag.stdout).unwrap();
        assert_eq!(page, String::from_utf8(help.stdout).unwrap(), "{path:?}");
        assert!(page.contains("Usage:") && page.contains("--help"));
        let Some((_, commands)) = page.split_once("\nCommands:\n") else {
            leaves += 1;
            continue;
        };
        for line in commands.lines().take_while(|line| !line.is_empty()) {
            let name = line.split_whitespace().next().unwrap();
            if name != "help" {
                let mut child = path.clone();
                child.push(name.to_owned());
                pending.push(child);
            }
        }
    }
    assert_eq!(
        leaves, 26,
        "update the mock command scenarios when commands change"
    );
}

#[test]
fn auth_set_key_show_set_output_dir_and_check() {
    let mock = Mock::new(false);
    fs::write(
        mock.dir.path().join(".dance-replacement.toml"),
        format!(
            "database_path = 'mock.sqlite3'\ntest_api_origin = '{}'\ntest_poll_delay_ms = '0'\n",
            mock.origin
        ),
    )
    .unwrap();
    let run = |args: &[&str]| {
        let out = mock.json_command(args).output().unwrap();
        assert!(out.status.success(), "{args:?}: {out:?}");
        let value: Value = serde_json::from_slice(&out.stdout).unwrap();
        assert!(!value.to_string().contains(KEY));
        value
    };
    assert_eq!(run(&["check"])["status"], "no_key");
    assert_eq!(run(&["auth", "set-key", KEY])["status"], "saved");
    assert_eq!(
        run(&["auth", "set-output-dir", "generated"])["status"],
        "saved"
    );
    let config = run(&["auth", "show"]);
    assert_eq!(config["key_source"], "config");
    assert_eq!(config["key_prefix"], "loca****");
    assert!(
        Path::new(config["output_dir"].as_str().unwrap())
            .ends_with(mock.dir.path().join("dance-replacement/generated"))
    );
    let account = run(&["check"]);
    assert_eq!(account["api_type"], "MOCK");
    assert_eq!(account["status"], "ready");
    assert_eq!(account["balance"], "100.00");
}

#[test]
fn model_list_info_run_image_and_video() {
    let mock = Mock::new(false);
    let endpoint = "rhart-image-n-pro/text-to-image";
    let list = mock.rh(&[
        "model",
        "list",
        "--type",
        "image",
        "--task",
        "text-to-image",
    ]);
    let info = mock.rh(&["model", "info", endpoint]);
    assert_eq!(info["endpoint"], endpoint);
    assert!(list["endpoints"].as_array().unwrap().contains(&info));
    let result = mock.rh(&[
        "model",
        "run",
        "-e",
        endpoint,
        "-p",
        "test",
        "-o",
        "model.png",
    ]);
    mock.check_file(&result, "model.png", IMAGE);
    let image = mock.rh(&["image", "--model", "1", "-p", "test", "-o", "out.png"]);
    mock.check_file(&image, "out.png", IMAGE);
    let video = mock.rh(&[
        "video",
        "--model",
        "1",
        "-p",
        "test",
        "-i",
        "image.png",
        "--duration",
        "5",
        "-o",
        "out.mp4",
    ]);
    mock.check_file(&video, "out.mp4", VIDEO);
    mock.error(&["model", "info", "missing"], "ENDPOINT_NOT_FOUND");
}

#[test]
fn registry_path_import_list_show_params_set_default_set_param_and_refresh() {
    let mock = Mock::new(false);
    let path = mock.rh(&["registry", "path"]);
    assert_eq!(
        Path::new(path["database_path"].as_str().unwrap()),
        mock.dir.path().join("mock.sqlite3").canonicalize().unwrap()
    );
    let app = mock.import();
    let id = app["id"].as_str().unwrap();
    let list = mock.rh(&["registry", "list"]);
    assert_eq!(list.as_array().unwrap().len(), 1);
    assert_eq!(list[0]["id"], id);
    assert_eq!(mock.rh(&["registry", "show", id])["remote_id"], APP);
    mock.rh(&["registry", "set-default", APP, "--param", "prompt=demo"]);
    mock.rh(&["registry", "set-param", APP, "prompt", "--required", "true"]);
    let refreshed = mock.rh(&["registry", "refresh", APP]);
    assert_eq!(refreshed["status"], "refreshed");
    assert_eq!(
        refreshed["refresh"],
        json!({"added":0, "disabled":0, "reactivated":0})
    );
    let params = mock.rh(&["registry", "params", app["name"].as_str().unwrap()]);
    let prompt = params["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|p| p["name"] == "prompt")
        .unwrap();
    assert_eq!(prompt["default_value"], "demo");
    assert_eq!(prompt["required"], true);
}

#[test]
fn registry_delete_restore_and_set_concurrency_control_submissions() {
    let mock = Mock::new(false);
    mock.import();
    assert_eq!(mock.rh(&["registry", "delete", APP])["active"], false);
    mock.error(&["app", "run", APP], "APP_INACTIVE");
    assert_eq!(mock.rh(&["registry", "restore", APP])["active"], true);
    let submit = ["app", "run", APP, "--async"];
    let first = mock.rh(&submit);
    mock.error(&submit, "CONCURRENCY_LIMIT");
    let updated = mock.rh(&["registry", "set-concurrency", APP, "--max-concurrency", "2"]);
    assert_eq!(updated["max_concurrency"], 2);
    assert_ne!(mock.rh(&submit)["task_id"], first["task_id"]);
    mock.error(&submit, "CONCURRENCY_LIMIT");
}

#[test]
fn app_list_info_run_and_registry_history() {
    let mock = Mock::new(false);
    let list = mock.rh(&["app", "list", "--sort", "HOTTEST"]);
    assert_eq!(list["apps"][0]["webappId"], APP);
    let info = mock.rh(&["app", "info", APP]);
    assert_eq!(info["nodeCount"], 3);
    mock.import();
    let result = mock.rh(&[
        "app",
        "run",
        APP,
        "--video",
        "video.mp4",
        "--image",
        "image.png",
        "--param",
        "prompt=demo",
        "-o",
        "app.mp4",
    ]);
    mock.check_file(&result, "app.mp4", VIDEO);
    let history = mock.rh(&["registry", "history", APP]);
    assert_eq!(history[0]["status"], "succeeded");
    assert_eq!(history[0]["task_id"], result["task_id"]);
    assert_eq!(history[0]["outputs"], result["files"]);
    assert!(
        history[0]["input_parameters"]["nodes"]
            .as_array()
            .unwrap()
            .iter()
            .any(|node| node["fieldName"] == "prompt" && node["fieldValue"] == "demo")
    );
}

#[test]
fn task_status_and_fetch_complete_the_same_async_execution() {
    let mock = Mock::new(false);
    mock.import();
    let submitted = mock.rh(&["app", "run", APP, "--async"]);
    let id = submitted["task_id"].as_str().unwrap();
    assert_eq!(submitted["status"], "submitted");
    assert_eq!(mock.rh(&["task", "status", id])["status"], "RUNNING");
    assert_eq!(
        mock.rh(&["registry", "history", APP])[0]["status"],
        "running"
    );
    let fetched = mock.rh(&["task", "fetch", id, "-o", "fetched.mp4"]);
    mock.check_file(&fetched, "fetched.mp4", VIDEO);
    assert_eq!(fetched["task_id"], id);
    let history = mock.rh(&["registry", "history", APP]);
    assert_eq!(history.as_array().unwrap().len(), 1);
    assert_eq!(history[0]["status"], "succeeded");
}

#[test]
fn failed_task_records_failure_without_creating_output() {
    let mock = Mock::new(true);
    mock.import();
    mock.error(&["app", "run", APP, "-o", "failed.mp4"], "TASK_FAILED");
    assert!(!mock.dir.path().join("failed.mp4").exists());
    assert_eq!(
        mock.rh(&["registry", "history", APP])[0]["status"],
        "failed"
    );
    mock.error(&["task", "fetch", "unknown"], "TASK_FAILED");
}
