use super::*;
use std::io::{BufRead, BufReader};
use std::net::TcpListener;
use std::sync::mpsc::{self, Receiver};
use tempfile::tempdir;

const KEY: &str = "mock-secret-8492";

#[test]
fn alternate_origin_supports_both_runninghub_sites() {
    assert_eq!(
        super::alternate_origin("https://www.runninghub.cn"),
        Some("https://www.runninghub.ai")
    );
    assert_eq!(
        super::alternate_origin("https://www.runninghub.ai"),
        Some("https://www.runninghub.cn")
    );
    assert_eq!(super::alternate_origin("http://127.0.0.1:8788"), None);
}

#[test]
fn successful_http_auth_errors_are_detected() {
    assert_eq!(
        super::auth_message(&json!({"code":401,"msg":"ApiKey verification failed"})),
        Some("ApiKey verification failed")
    );
    assert_eq!(
        super::auth_message(&json!({"code":0,"msg":"success"})),
        None
    );
}

#[test]
fn empty_node_errors_are_not_failures() {
    assert!(!super::has_node_errors(r#"{"node_errors":{}}"#));
    assert!(super::has_node_errors(
        r#"{"node_errors":{"275":"invalid"}}"#
    ));
    assert!(super::has_node_errors("node_errors"));
}

#[test]
fn origin_host_matches_the_selected_site() {
    assert_eq!(
        super::origin_host("https://www.runninghub.ai"),
        "www.runninghub.ai"
    );
    assert_eq!(super::origin_host("http://127.0.0.1:8788"), "127.0.0.1");
}

fn mock(replies: Vec<(u16, Vec<u8>)>) -> (Client, Receiver<String>) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let mut client = Client::new(KEY, true).unwrap();
    *client.origin.write().unwrap() = format!("http://{}", listener.local_addr().unwrap());
    client.sleep = |_| {};
    let (tx, rx) = mpsc::channel();
    std::thread::spawn(move || {
        for (status, body) in replies {
            let (mut stream, _) = listener.accept().unwrap();
            stream
                .set_read_timeout(Some(Duration::from_secs(5)))
                .unwrap();
            let mut reader = BufReader::new(&stream);
            let mut headers = String::new();
            while !headers.ends_with("\r\n\r\n") {
                assert_ne!(reader.read_line(&mut headers).unwrap(), 0);
            }
            let size = headers
                .lines()
                .filter_map(|s| s.split_once(':'))
                .find(|(name, _)| name.eq_ignore_ascii_case("content-length"))
                .map_or(0, |(_, n)| n.trim().parse().unwrap());
            let mut bytes = vec![0; size];
            reader.read_exact(&mut bytes).unwrap();
            headers.push_str(&String::from_utf8_lossy(&bytes));
            tx.send(headers).unwrap();
            let body = if body.starts_with(b"{") {
                String::from_utf8(body)
                    .unwrap()
                    .replace(
                        "$ORIGIN",
                        &format!("http://{}", listener.local_addr().unwrap()),
                    )
                    .into_bytes()
            } else {
                body
            };
            write!(
                stream,
                "HTTP/1.1 {status} Mock\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(&body).unwrap();
        }
    });
    (client, rx)
}

fn ok(body: Value) -> (u16, Vec<u8>) {
    (200, serde_json::to_vec(&body).unwrap())
}

fn next(rx: &Receiver<String>) -> String {
    rx.recv_timeout(Duration::from_secs(2)).unwrap()
}

#[test]
fn async_submit_returns_task_id_without_polling_and_status_queries_once() {
    let (client, rx) = mock(vec![
        ok(json!({"code":0,"data":{"taskId":"async-42"}})),
        ok(json!({"taskId":"async-42","status":"RUNNING"})),
    ]);
    let id = client
        .submit_async("/openapi/v2/model", &json!({"prompt":"test"}))
        .unwrap();
    assert_eq!(id, "async-42");
    let submit = next(&rx);
    assert!(submit.starts_with("POST /openapi/v2/model "));
    assert!(submit.ends_with(r#"{"prompt":"test"}"#));
    assert_eq!(client.task_status(&id).unwrap()["status"], "RUNNING");
    let status = next(&rx);
    assert!(status.starts_with("POST /openapi/v2/query "));
    assert!(status.ends_with(r#"{"taskId":"async-42"}"#));
}

#[test]
fn async_submit_rejects_response_without_task_id() {
    let (client, _rx) = mock(vec![ok(json!({"code": 0, "data": {}}))]);
    let error = client
        .submit_async("/openapi/v2/model", &json!({}))
        .unwrap_err();
    assert_eq!(error.code, "SUBMIT_FAILED");
}

#[test]
fn workflow_uploads_submits_once_and_polls_existing_task() {
    let (client, rx) = mock(vec![
        ok(json!({"code":0,"data":{"fileName":"api/source.mp4"}})),
        ok(json!({"code":0,"data":{"taskId":"42"}})),
        ok(json!({"code":813})),
        ok(json!({"code":804})),
        ok(json!({"code":0,"data":[]})),
        ok(json!({"code":805})),
    ]);
    let dir = tempdir().unwrap();
    let file = dir.path().join("source.mp4");
    fs::write(&file, b"video").unwrap();
    let name = client.workflow_input(&file).unwrap();
    assert_eq!(name, "api/source.mp4");
    assert!(next(&rx).starts_with("POST /openapi/v2/media/upload/binary "));
    let nodes = json!([{"nodeId":"7","fieldName":"video","fieldValue":name}]);
    let id = client.submit_workflow("123", nodes.clone()).unwrap();
    let request = next(&rx);
    assert!(request.starts_with("POST /task/openapi/create "));
    assert_eq!(
        serde_json::from_str::<Value>(request.split_once("\r\n\r\n").unwrap().1).unwrap(),
        json!({"apiKey":KEY,"workflowId":"123","nodeInfoList":nodes})
    );
    assert_eq!(client.workflow_outputs(&id).unwrap()["data"], json!([]));
    assert_eq!(
        client.workflow_outputs(&id).unwrap_err().code,
        "TASK_FAILED"
    );
    for _ in 0..4 {
        let request = next(&rx);
        assert!(request.starts_with("POST /task/openapi/outputs "));
        assert!(request.contains(r#""taskId":"42""#));
    }
    assert!(
        client
            .download_workflow_output("http://example.com/file")
            .is_err()
    );
}

#[test]
fn model_submit_retries_polls_and_downloads_without_auth() {
    let dir = tempdir().unwrap();
    let (client, rx) = mock(vec![
        ok(json!({"data":{"task_id":42}})),
        (503, b"busy".to_vec()),
        ok(json!({"status":"RUNNING"})),
        ok(
            json!({"status":"SUCCESS", "results":[{"content":"done"},{"outputUrl":"$ORIGIN/video"}],
            "usage":{"consumeMoney":0,"thirdPartyConsumeMoney":1.25,"taskCostTime":7}}),
        ),
        (200, b"\0\0\0\x18ftypqt  1234abcdefghpayload".to_vec()),
    ]);
    let submit = client
        .post("/openapi/v2/model", &json!({"prompt":"test"}))
        .unwrap();
    assert_eq!(submit, json!({"data":{"task_id":42}}));
    let result = client
        .finish(
            submit,
            None,
            dir.path(),
            TaskTarget::Model { kind: "video" },
        )
        .unwrap();
    let file = dir.path().join("result_1.mp4");
    assert_eq!(
        fs::read(&file).unwrap(),
        b"\0\0\0\x18ftypisom1234isomiso2payload"
    );
    assert_eq!(
        result,
        json!({"files":[file.canonicalize().unwrap()],"texts":["done"],"cost":"1.25","duration":7,"task_id":"42"})
    );
    let submit = next(&rx);
    assert!(submit.starts_with("POST /openapi/v2/model "));
    assert!(submit.contains(&format!("Bearer {KEY}")));
    assert!(submit.ends_with(r#"{"prompt":"test"}"#));
    for _ in 0..3 {
        let query = next(&rx);
        assert!(query.starts_with("POST /openapi/v2/query "));
        assert!(query.ends_with(r#"{"taskId":"42"}"#));
        assert!(query.contains(&format!("Bearer {KEY}")));
    }
    let download = next(&rx);
    assert!(download.starts_with("GET /video "));
    assert!(!download.to_ascii_lowercase().contains("authorization:"));
    assert!(!download.contains(KEY));
}

#[test]
fn app_upload_and_poll_preserve_data_and_number_only_files() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("input.JPG");
    fs::write(&path, b"abc").unwrap();
    let data = json!({"fileName":"input/remote.jpg","fileType":"input"});
    let (client, rx) = mock(vec![
        ok(json!({"code":0,"msg":"success","data":data})),
        ok(
            json!({"status":"SUCCESS","results":[{"url":"$ORIGIN/media.JPG?x=1"},{"output":"caption"}]}),
        ),
        (200, b"image".to_vec()),
    ]);
    assert_eq!(
        client.media(path.to_str().unwrap()).unwrap(),
        "data:image/jpeg;base64,YWJj"
    );
    assert_eq!(client.upload(&path).unwrap(), data);
    let upload = next(&rx);
    assert!(upload.starts_with("POST /openapi/v2/media/upload/binary "));
    for field in [KEY, "name=\"file\"", "abc"] {
        assert!(upload.contains(field));
    }
    let result = client
        .finish(
            json!({"code":0,"data":{"taskId":"app"}}),
            Some(dir.path().to_str().unwrap()),
            dir.path(),
            TaskTarget::App { app_name: "app" },
        )
        .unwrap();
    assert_eq!(result["texts"], json!(["caption"]));
    assert_eq!(
        fs::read(dir.path().join("app_result.jpg")).unwrap(),
        b"image"
    );
    assert!(next(&rx).ends_with(r#"{"taskId":"app"}"#));
    assert!(!next(&rx).contains(KEY));
}

#[test]
fn large_media_uses_binary_endpoint() {
    let dir = tempdir().unwrap();
    let path = dir.path().join("big.mp4");
    File::create(&path)
        .unwrap()
        .set_len(INLINE_LIMIT + 1)
        .unwrap();
    let (client, rx) = mock(vec![ok(
        json!({"code":0,"data":{"download_url":"$ORIGIN/input"}}),
    )]);
    assert_eq!(
        client.media(path.to_str().unwrap()).unwrap(),
        format!("{}/input", client.origin())
    );
    let request = next(&rx);
    assert!(request.starts_with("POST /openapi/v2/media/upload/binary "));
    assert!(request.contains(&format!("Bearer {KEY}")));
    assert!(request.len() > INLINE_LIMIT as usize);
}

#[test]
fn failures_are_classified_and_secrets_redacted() {
    let (client, rx) = mock(vec![
        (403, format!(r#"{{"msg":"Bearer {KEY}"}}"#).into_bytes()),
        (200, b"not json".to_vec()),
        ok(json!({
            "status":"FAILED",
            "errorCode":"NO_CREDIT",
            "errorMessage":"workflow failed",
            "failedReason":{"exception_type":"torch.OutOfMemoryError","node_name":"WanVideoSampler"}
        })),
    ]);
    let auth = client.get("/info", &[("webappId", "a b")]).unwrap_err();
    assert!(next(&rx).starts_with("GET /info?webappId=a+b "));
    assert_eq!(auth.code, "AUTH_FAILED");
    assert!(!auth.message.contains(KEY));
    assert!(auth.detail["manage_url"].is_string());
    assert_eq!(
        client.post("/bad", &json!({})).unwrap_err().code,
        "API_ERROR"
    );
    let balance = client.poll("1").unwrap_err();
    assert_eq!(balance.code, "INSUFFICIENT_BALANCE");
    assert_eq!(
        balance.detail["failedReason"]["exception_type"],
        "torch.OutOfMemoryError"
    );
    let submit = client
        .finish(
            json!({"apiKey":KEY}),
            None,
            Path::new("."),
            TaskTarget::Model { kind: "" },
        )
        .unwrap_err();
    assert_eq!(submit.code, "SUBMIT_FAILED");
    assert!(!submit.detail.to_string().contains(KEY));
    let nodes = client
        .finish(
            json!({"code":0,"data":{"taskId":"1","promptTips":"node_errors"}}),
            None,
            Path::new("."),
            TaskTarget::App { app_name: "app" },
        )
        .unwrap_err();
    assert_eq!(nodes.code, "NODE_ERRORS");
}

#[test]
fn app_definition_fetches_the_remote_name_and_nodes_with_its_id() {
    let response = json!({"code":0,"data":{"webappName":"动作迁移","nodeInfoList":[
        {"nodeId":"275","fieldName":"video","fieldType":"IMAGE","fieldValue":"old.mp4","description":"视频"}
    ]}});
    let (client, rx) = mock(vec![ok(response.clone())]);

    assert_eq!(
        client
            .app_definition("2079168949203304450", "mock browser")
            .unwrap(),
        response
    );
    let request = next(&rx);
    assert!(request.starts_with(
        "GET /api/webapp/apiCallDemo?apiKey=mock+browser&webappId=2079168949203304450 "
    ));
}

#[test]
fn poll_stops_after_five_failed_rounds() {
    let (client, rx) = mock(vec![(500, vec![]); 15]);
    assert_eq!(client.poll("2").unwrap_err().code, "API_ERROR");
    assert_eq!(rx.try_iter().count(), 15);
}

#[test]
fn immediate_result_download_failure_preserves_existing_file() {
    let dir = tempdir().unwrap();
    let file = dir.path().join("custom.png");
    fs::write(&file, b"old").unwrap();
    let (client, rx) = mock(vec![(404, vec![])]);
    let response = json!({"taskId":"1","status":"SUCCESS","results":[{"url":format!("{}/missing", client.origin())}]});
    let output = dir.path().join("custom.jpg");
    let error = client
        .finish(
            response,
            output.to_str(),
            dir.path(),
            TaskTarget::Model { kind: "image" },
        )
        .unwrap_err();
    assert_eq!(error.code, "DOWNLOAD_FAILED");
    assert!(next(&rx).starts_with("GET /missing "));
    assert_eq!(fs::read(file).unwrap(), b"old");
}

#[test]
fn registered_app_results_use_app_and_task_directories_by_default() {
    let dir = tempdir().unwrap();
    let (client, rx) = mock(vec![
        ok(json!({"status":"SUCCESS","results":[{"url":"$ORIGIN/media.JPG?x=1"}],"usage":{}})),
        (200, b"image".to_vec()),
    ]);

    let result = client
        .finish(
            json!({"code":0,"data":{"taskId":"task-42"}}),
            None,
            dir.path(),
            TaskTarget::App {
                app_name: "动作替换",
            },
        )
        .unwrap();

    let expected = dir.path().join("动作替换/task-42/app_result.jpg");
    assert_eq!(result["files"], json!([expected.canonicalize().unwrap()]));
    assert!(expected.is_file());
    assert!(next(&rx).ends_with(r#"{"taskId":"task-42"}"#));
}
