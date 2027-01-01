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
fn download_rejects_non_douyin_input_and_invalid_subcommand_args() {
    let mock = Mock::new(false);
    let output = mock
        .configure(dance())
        .args(["download", "invalid", "out.mp4"])
        .output()
        .unwrap();
    assert_eq!(output.status.code(), Some(1));
    assert!(String::from_utf8_lossy(&output.stderr).contains("请提供抖音视频链接"));
    assert!(!mock.dir.path().join("out.mp4").exists());

    for args in [
        &["download"][..],
        &["download", "list", "extra"][..],
        &["download", "show"][..],
        &["download", "show", "a", "b"][..],
    ] {
        let output = mock.configure(dance()).args(args).output().unwrap();
        assert_eq!(output.status.code(), Some(1), "{args:?}");
        assert!(
            String::from_utf8_lossy(&output.stderr).contains("命令或参数不正确"),
            "{args:?}: {output:?}"
        );
    }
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
