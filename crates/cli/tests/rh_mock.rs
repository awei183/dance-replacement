#![cfg(debug_assertions)]

#[path = "../../rh-mock/tests/commands/mod.rs"]
mod commands;

use commands::{APP, Mock, VIDEO};
use std::{fs, process::Command};

fn dance() -> Command {
    Command::new(env!("CARGO_BIN_EXE_dance-replacement"))
}

fn rh_command() -> Command {
    let mut command = dance();
    command.arg("rh");
    command
}

#[test]
fn replace_and_fetch_download_the_same_task_and_protect_existing_files() {
    let mock = Mock::new(false);
    mock.import();
    let output = mock
        .configure(dance())
        .args(["replace", APP, "video.mp4", "image.png", "result.mp4"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(fs::read(mock.dir.path().join("result.mp4")).unwrap(), VIDEO);
    let history = mock.rh(&["registry", "history", APP]);
    assert_eq!(history[0]["status"], "succeeded");
    let task = history[0]["task_id"].as_str().unwrap();
    let fetch = || {
        mock.configure(dance())
            .args(["fetch", task, "copy.mp4"])
            .output()
            .unwrap()
    };
    let output = fetch();
    assert!(output.status.success(), "{output:?}");
    let path = mock.dir.path().join("copy.mp4");
    assert_eq!(fs::read(&path).unwrap(), VIDEO);
    fs::write(&path, "existing").unwrap();
    assert!(!fetch().status.success());
    assert_eq!(fs::read(&path).unwrap(), b"existing");
    assert_eq!(
        mock.rh(&["registry", "history", APP])
            .as_array()
            .unwrap()
            .len(),
        1
    );
}

#[test]
fn douyin_rejects_non_douyin_input_locally() {
    let mock = Mock::new(false);
    let output = mock
        .configure(dance())
        .args(["douyin", "invalid", "out.mp4"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("请提供抖音视频链接"));
    assert!(!mock.dir.path().join("out.mp4").exists());
}

#[test]
fn dance_rejects_non_douyin_input_before_selecting_an_app() {
    let mock = Mock::new(false);
    let output = mock
        .configure(dance())
        .args(["dance", "invalid", "image.png"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("请提供抖音视频链接"));
    assert!(!mock.dir.path().join("downloads").exists());
}

#[cfg(unix)]
#[test]
fn web_imports_an_app_submits_a_workflow_and_fetches_its_output() {
    use reqwest::blocking::{Client, multipart::Form};
    use serde_json::{Value, json};
    use std::{net::TcpListener, process::Child, time::Duration};

    struct Web(Child);
    impl Drop for Web {
        fn drop(&mut self) {
            let _ = self.0.kill();
            let _ = self.0.wait();
        }
    }

    let mock = Mock::new(false);
    let root = mock.dir.path();
    // Keep the real web command headless by replacing its browser launcher.
    std::os::unix::fs::symlink("/usr/bin/true", root.join("open")).unwrap();
    let address = TcpListener::bind("127.0.0.1:0")
        .unwrap()
        .local_addr()
        .unwrap();
    let mut web = Web(mock
        .configure(dance())
        .arg("web")
        .env("PATH", root)
        .env("DANCE_REPLACEMENT_WEB_ADDR", address.to_string())
        .env("RUNNINGHUB_WORKFLOW_ID", "demo")
        .env("RUNNINGHUB_VIDEO_NODE", "275")
        .env("RUNNINGHUB_IMAGE_NODE", "39")
        .spawn()
        .unwrap());
    let client = Client::builder()
        .no_proxy()
        .timeout(Duration::from_secs(5))
        .build()
        .unwrap();
    let base = format!("http://{address}/api");
    let get = |path: &str| {
        client
            .get(format!("{base}/{path}"))
            .send()?
            .error_for_status()?
            .json::<Value>()
    };
    let health = (0..100)
        .find_map(|_| {
            assert!(
                web.0.try_wait().unwrap().is_none(),
                "web exited during startup"
            );
            if let Ok(health) = get("health") {
                return Some(health);
            }
            std::thread::sleep(Duration::from_millis(50));
            None
        })
        .expect("web did not start");
    assert_eq!(health["configured"], true);
    let app: Value = client
        .post(format!("{base}/apps"))
        .json(&json!({"url":format!("https://www.runninghub.cn/ai-detail/{APP}")}))
        .send()
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .unwrap();
    assert_eq!(app["remote_id"], APP);
    assert_eq!(get("apps").unwrap()[0]["id"], app["id"]);
    let form = Form::new()
        .file("video", root.join("video.mp4"))
        .unwrap()
        .file("image", root.join("image.png"))
        .unwrap();
    let task: Value = client
        .post(format!("{base}/tasks"))
        .multipart(form)
        .send()
        .unwrap()
        .error_for_status()
        .unwrap()
        .json()
        .unwrap();
    let id = task["id"].as_str().unwrap();
    assert_eq!(task["status"], "submitted");
    let path = format!("tasks/{id}");
    assert_eq!(get(&path).unwrap()["status"], "running");
    assert_eq!(get(&path).unwrap()["status"], "success");
    assert_eq!(get("tasks").unwrap()[0]["id"], id);
    let output = mock
        .configure(dance())
        .args(["fetch", id, "web.mp4"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    assert_eq!(fs::read(root.join("web.mp4")).unwrap(), VIDEO);
}
