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
    let video = nodes
        .iter()
        .find(|node| node["fieldName"] == "video")
        .unwrap();
    assert_eq!(prompt["fieldValue"], "from-cli");
    assert_eq!(video["fieldValue"], "uploaded/video.mp4");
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
