use serde_json::{Value, json};
use std::{
    fs,
    io::{BufRead, BufReader, Read, Write},
    net::{TcpListener, TcpStream},
    path::Path,
    process::{Command, Output},
    sync::mpsc::{self, Receiver},
    time::Duration,
};

const KEY: &str = "cli-e2e-secret-8492";
const APP_URL: &str = "https://www.runninghub.cn/ai-detail/2079168949203304450";

#[test]
fn help_lists_commands_and_describes_leaf_options() {
    for (args, expected) in [
        (
            &["--help"][..],
            &["子命令索引", "list, info, run", "set-concurrency"][..],
        ),
        (
            &["registry", "--help"][..],
            &["set-param", "set-concurrency"][..],
        ),
        (
            &["registry", "set-param", "--help"][..],
            &["<APP> <NAME>", "--required", "参数是否必填", "--choice"][..],
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_rh"))
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        let help = String::from_utf8(output.stdout).unwrap();
        for entry in expected {
            assert!(help.contains(entry), "{args:?} missing {entry:?}: {help}");
        }
    }
}

fn json_reply(value: Value) -> (u16, Vec<u8>) {
    (200, serde_json::to_vec(&value).unwrap())
}

fn serve(replies: Vec<(u16, Vec<u8>)>) -> (String, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let server_origin = origin.clone();
    let (sender, receiver) = mpsc::channel();
    std::thread::spawn(move || {
        for (status, mut body) in replies {
            let (stream, _) = listener.accept().unwrap();
            handle(stream, status, &mut body, &server_origin, &sender);
        }
    });
    (origin, receiver)
}

fn handle(
    stream: TcpStream,
    status: u16,
    body: &mut Vec<u8>,
    origin: &str,
    sender: &mpsc::Sender<String>,
) {
    stream
        .set_read_timeout(Some(Duration::from_secs(5)))
        .unwrap();
    let request = {
        let mut reader = BufReader::new(&stream);
        let mut headers = String::new();
        while !headers.ends_with("\r\n\r\n") {
            assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
        }
        let length = headers
            .lines()
            .filter_map(|line| line.split_once(':'))
            .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
            .map_or(0, |(_, value)| value.trim().parse::<usize>().unwrap());
        let mut payload = vec![0; length];
        reader.read_exact(&mut payload).unwrap();
        headers.push_str(&String::from_utf8_lossy(&payload));
        headers
    };
    sender.send(request).unwrap();
    if body.starts_with(b"{") || body.windows(8).any(|window| window == b"$ORIGIN") {
        *body = String::from_utf8_lossy(body)
            .replace("$ORIGIN", origin)
            .into_bytes();
    }
    let mut stream = stream;
    write!(
        stream,
        "HTTP/1.1 {status} Mock\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .unwrap();
    stream.write_all(body).unwrap();
}

fn definition() -> Value {
    json!({
        "code": 0,
        "data": {
            "webappName": "动作替换",
            "nodeInfoList": [
                {
                    "nodeId": "275",
                    "fieldName": "video",
                    "fieldType": "VIDEO",
                    "fieldValue": "old.mp4",
                    "description": "待替换视频"
                },
                {
                    "nodeId": "301",
                    "fieldName": "prompt",
                    "fieldType": "STRING",
                    "fieldValue": "default prompt",
                    "description": "提示词"
                }
            ]
        }
    })
}

fn rh(workspace: &Path, database: &Path, origin: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_rh"))
        .current_dir(workspace)
        .env("HOME", workspace.join("home"))
        .env("XDG_CONFIG_HOME", workspace.join("config"))
        .env("RH_CLI_TEST_API_ORIGIN", origin)
        .env("RH_CLI_TEST_POLL_DELAY_MS", "0")
        .env("NO_PROXY", "127.0.0.1,localhost")
        .env_remove("HTTP_PROXY")
        .env_remove("HTTPS_PROXY")
        .env_remove("RUNNINGHUB_API_KEY")
        .env_remove("RH_DATABASE_PATH")
        .env_remove("RH_OUTPUT_DIR")
        .arg("--database")
        .arg(database)
        .arg("--api-key")
        .arg(KEY)
        .args(args)
        .output()
        .unwrap()
}

fn assert_success(output: &Output) -> Value {
    assert!(
        output.status.success(),
        "stdout: {}\nstderr: {}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr)
    );
    serde_json::from_slice(&output.stdout).unwrap()
}

fn body(request: &str) -> Value {
    serde_json::from_str(request.split_once("\r\n\r\n").unwrap().1).unwrap()
}

#[test]
fn cli_imports_configures_runs_and_records_a_registered_app_synchronously() {
    let workspace = tempfile::tempdir().unwrap();
    let database = workspace.path().join("rh.sqlite3");
    let video = workspace.path().join("dance.mp4");
    fs::write(&video, b"local-video").unwrap();
    let (origin, requests) = serve(vec![
        json_reply(definition()),
        json_reply(definition()),
        json_reply(json!({
            "code": 0,
            "msg": "success",
            "data": {"fileName": "uploaded/video.mp4", "fileType": "input"}
        })),
        json_reply(json!({"code": 0, "data": {"taskId": "task-sync-1"}})),
        json_reply(json!({
            "status": "SUCCESS",
            "results": [{"url": "$ORIGIN/output.mp4", "outputType": "mp4"}],
            "usage": {"consumeMoney": "0.5", "taskCostTime": 8}
        })),
        (200, b"rendered-video".to_vec()),
    ]);

    assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &["registry", "import", APP_URL, "--json"],
    ));
    assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &[
            "registry",
            "set-default",
            "动作替换",
            "--param",
            "prompt=from-default",
            "--json",
        ],
    ));

    let video_arg = video.to_str().unwrap();
    let result = assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &[
            "app",
            "run",
            "动作替换",
            "--json-params",
            r#"{"prompt":"from-json"}"#,
            "--param",
            "prompt=from-cli",
            "--video",
            video_arg,
            "--json",
        ],
    ));

    let output = workspace
        .path()
        .join(".rh/outputs/动作替换/task-sync-1/app_result.mp4");
    assert_eq!(result["files"], json!([output.canonicalize().unwrap()]));
    assert_eq!(fs::read(&output).unwrap(), b"rendered-video");
    assert_eq!(result["cost"], "0.5");
    assert_eq!(result["duration"], 8);

    let import_definition = requests.recv_timeout(Duration::from_secs(2)).unwrap();
    let run_definition = requests.recv_timeout(Duration::from_secs(2)).unwrap();
    let upload = requests.recv_timeout(Duration::from_secs(2)).unwrap();
    let submit = requests.recv_timeout(Duration::from_secs(2)).unwrap();
    let query = requests.recv_timeout(Duration::from_secs(2)).unwrap();
    let _download = requests.recv_timeout(Duration::from_secs(2)).unwrap();
    assert!(import_definition.starts_with("GET /api/webapp/apiCallDemo?"));
    assert!(run_definition.starts_with("GET /api/webapp/apiCallDemo?"));
    assert!(upload.starts_with("POST /task/openapi/upload "));
    assert!(upload.contains("name=\"file\""));
    assert!(upload.contains("local-video"));
    assert!(submit.starts_with("POST /task/openapi/ai-app/run "));
    let submitted = body(&submit);
    let nodes = submitted["nodeInfoList"].as_array().unwrap();
    let prompt = nodes
        .iter()
        .find(|node| node["fieldName"] == "prompt")
        .unwrap();
    let submitted_video = nodes
        .iter()
        .find(|node| node["fieldName"] == "video")
        .unwrap();
    assert_eq!(prompt["fieldValue"], "from-cli");
    assert_eq!(submitted_video["fieldValue"], "uploaded/video.mp4");
    assert!(query.starts_with("POST /openapi/v2/query "));

    let history = assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &["registry", "history", "动作替换", "--json"],
    ));
    let record = &history[0];
    assert_eq!(record["status"], "succeeded");
    assert_eq!(record["task_id"], "task-sync-1");
    assert_eq!(record["cost"], "0.5");
    assert_eq!(record["outputs"], json!([output.canonicalize().unwrap()]));
    assert_eq!(
        record["input_parameters"]["nodes"][1]["fieldValue"],
        "from-cli"
    );
    let inputs = record["input_parameters"]["parameters"]
        .as_array()
        .expect("history must retain the raw registered inputs");
    let video_input = inputs
        .iter()
        .find(|input| input["name"] == "video")
        .unwrap();
    assert_eq!(video_input["value"], video_arg);
    assert_eq!(video_input["source"], "override");
    assert_eq!(
        video_input["local_file"]["path"],
        video.canonicalize().unwrap().to_str().unwrap()
    );
    assert_eq!(video_input["local_file"]["size_bytes"], 11);
}

#[test]
fn cli_submits_an_app_asynchronously_and_fetches_it_into_the_registered_layout() {
    let workspace = tempfile::tempdir().unwrap();
    let database = workspace.path().join("rh.sqlite3");
    let (origin, requests) = serve(vec![
        json_reply(definition()),
        json_reply(definition()),
        json_reply(json!({"code": 0, "data": {"taskId": "task-async-1"}})),
        json_reply(json!({"status": "RUNNING"})),
        json_reply(json!({
            "status": "SUCCESS",
            "results": [{"url": "$ORIGIN/output.mp4", "outputType": "mp4"}],
            "usage": {"consumeMoney": "0.75", "taskCostTime": 12}
        })),
        (200, b"async-video".to_vec()),
    ]);

    assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &["registry", "import", APP_URL, "--json"],
    ));
    let submitted = assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &[
            "app",
            "run",
            "动作替换",
            "--json-params",
            r#"{"prompt":"async prompt"}"#,
            "--async",
            "--json",
        ],
    ));
    assert_eq!(submitted["task_id"], "task-async-1");
    assert_eq!(submitted["status"], "submitted");

    let status = assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &["task", "status", "task-async-1", "--json"],
    ));
    assert_eq!(status["status"], "RUNNING");

    let fetched = assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &["task", "fetch", "task-async-1", "--json"],
    ));
    let output = workspace
        .path()
        .join(".rh/outputs/动作替换/task-async-1/app_result.mp4");
    assert_eq!(fetched["files"], json!([output.canonicalize().unwrap()]));
    assert_eq!(fs::read(&output).unwrap(), b"async-video");

    let requests = requests.try_iter().collect::<Vec<_>>();
    assert_eq!(requests.len(), 6, "unexpected request count: {requests:#?}");
    assert!(requests[2].starts_with("POST /task/openapi/ai-app/run "));
    assert!(requests[3].starts_with("POST /openapi/v2/query "));
    assert!(requests[4].starts_with("POST /openapi/v2/query "));
    assert!(requests[5].starts_with("GET /output.mp4 "));

    let history = assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &["registry", "history", "动作替换", "--json"],
    ));
    assert_eq!(history[0]["status"], "succeeded");
    assert_eq!(history[0]["cost"], "0.75");
    assert_eq!(
        history[0]["outputs"],
        json!([output.canonicalize().unwrap()])
    );
}

#[test]
fn cli_refreshes_remote_nodes_and_presists_the_reconciled_definition() {
    let workspace = tempfile::tempdir().unwrap();
    let database = workspace.path().join("rh.sqlite3");
    let (origin, requests) = serve(vec![
        json_reply(definition()),
        json_reply(json!({
            "code": 0,
            "data": {
                "webappName": "动作替换",
                "nodeInfoList": [
                    {
                        "nodeId": "299",
                        "fieldName": "image",
                        "fieldType": "IMAGE",
                        "fieldValue": "person.png",
                        "description": "人物参考图"
                    },
                    {
                        "nodeId": "301",
                        "fieldName": "prompt",
                        "fieldType": "STRING",
                        "fieldValue": "remote-new",
                        "description": "更新后的提示词"
                    }
                ]
            }
        })),
    ]);

    assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &["registry", "import", APP_URL, "--json"],
    ));
    assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &[
            "registry",
            "set-default",
            "动作替换",
            "--param",
            "prompt=local-default",
            "--json",
        ],
    ));

    let refreshed = assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &["registry", "refresh", "动作替换", "--json"],
    ));
    assert_eq!(refreshed["status"], "refreshed");
    assert_eq!(refreshed["refresh"]["added"], 1);
    assert_eq!(refreshed["refresh"]["disabled"], 1);
    assert_eq!(refreshed["refresh"]["reactivated"], 0);
    let parameters = refreshed["parameters"].as_array().unwrap();
    let video = parameters
        .iter()
        .find(|parameter| parameter["field_name"] == "video")
        .unwrap();
    assert_eq!(video["active"], false);
    assert_eq!(video["media_kind"], "video");
    let prompt = parameters
        .iter()
        .find(|parameter| parameter["field_name"] == "prompt")
        .unwrap();
    assert_eq!(prompt["default_value"], "local-default");
    assert_eq!(prompt["remote_default"], "remote-new");
    assert_eq!(prompt["description"], "更新后的提示词");

    let persisted = assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &["registry", "show", "动作替换", "--json"],
    ));
    let persisted_video = persisted["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|parameter| parameter["field_name"] == "video")
        .unwrap();
    assert_eq!(persisted_video["active"], false);
    let persisted_image = persisted["parameters"]
        .as_array()
        .unwrap()
        .iter()
        .find(|parameter| parameter["field_name"] == "image")
        .unwrap();
    assert_eq!(persisted_image["media_kind"], "image");

    let requests = requests.try_iter().collect::<Vec<_>>();
    assert_eq!(requests.len(), 2);
    assert!(
        requests
            .iter()
            .all(|request| request.starts_with("GET /api/webapp/apiCallDemo?"))
    );
}

#[test]
fn cli_set_param_enables_local_required_and_select_validation() {
    let workspace = tempfile::tempdir().unwrap();
    let database = workspace.path().join("rh.sqlite3");
    let definition = json!({
        "code": 0,
        "data": {
            "webappName": "动作替换",
            "nodeInfoList": [
                {
                    "nodeId": "301",
                    "fieldName": "prompt",
                    "fieldType": "STRING",
                    "description": "提示词"
                },
                {
                    "nodeId": "305",
                    "fieldName": "mode",
                    "fieldType": "LIST",
                    "fieldValue": "fast",
                    "description": "模式"
                }
            ]
        }
    });
    let (origin, requests) = serve(vec![
        json_reply(definition.clone()),
        json_reply(definition.clone()),
        json_reply(definition),
    ]);

    assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &["registry", "import", APP_URL, "--json"],
    ));
    let required = assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &[
            "registry",
            "set-param",
            "动作替换",
            "prompt",
            "--required",
            "true",
            "--json",
        ],
    ));
    assert_eq!(required["parameters"][0]["required"], true);
    let choices = assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &[
            "registry",
            "set-param",
            "动作替换",
            "mode",
            "--choice",
            "fast",
            "--choice",
            "slow",
            "--json",
        ],
    ));
    assert_eq!(
        choices["parameters"][1]["allowed_values"],
        json!(["fast", "slow"])
    );

    let missing = rh(
        workspace.path(),
        &database,
        &origin,
        &["app", "run", "动作替换", "--json"],
    );
    assert!(!missing.status.success());
    assert!(missing.stdout.is_empty());
    let missing_error: Value = serde_json::from_slice(&missing.stderr).unwrap();
    assert_eq!(missing_error["error"], "MISSING_PARAMETER");

    let invalid = rh(
        workspace.path(),
        &database,
        &origin,
        &[
            "app",
            "run",
            "动作替换",
            "--param",
            "prompt=ready",
            "--param",
            "mode=turbo",
            "--json",
        ],
    );
    assert!(!invalid.status.success());
    assert!(invalid.stdout.is_empty());
    let invalid_error: Value = serde_json::from_slice(&invalid.stderr).unwrap();
    assert_eq!(invalid_error["error"], "INVALID_PARAMETER");

    let requests = requests.try_iter().collect::<Vec<_>>();
    assert_eq!(requests.len(), 3);
    assert!(
        requests
            .iter()
            .all(|request| request.starts_with("GET /api/webapp/apiCallDemo?"))
    );
}

#[test]
fn cli_image_shortcut_never_uses_a_video_node() {
    let workspace = tempfile::tempdir().unwrap();
    let database = workspace.path().join("rh.sqlite3");
    let image = workspace.path().join("person.png");
    fs::write(&image, b"image").unwrap();
    let (origin, requests) = serve(vec![json_reply(definition()), json_reply(definition())]);

    assert_success(&rh(
        workspace.path(),
        &database,
        &origin,
        &["registry", "import", APP_URL, "--json"],
    ));
    let output = rh(
        workspace.path(),
        &database,
        &origin,
        &[
            "app",
            "run",
            "动作替换",
            "--image",
            image.to_str().unwrap(),
            "--json",
        ],
    );
    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let error: Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(error["error"], "SHORTCUT_PARAMETER_NOT_FOUND");

    let requests = requests.try_iter().collect::<Vec<_>>();
    assert_eq!(requests.len(), 2);
    assert!(
        requests
            .iter()
            .all(|request| request.starts_with("GET /api/webapp/apiCallDemo?"))
    );
}
