use super::*;
use rh_cli::registry::{App, AppParameter, ExecutionStatus, MediaKind, ParameterType, Registry};
use std::{io::BufRead, net::TcpListener};

fn local_hub() -> (RunningHub, TcpListener) {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    let client = Client::new_with_origin("test-key", false, &origin).unwrap();
    (RunningHub { client }, listener)
}

#[test]
fn selects_registered_app_video_by_node() {
    let body = json!({"results":[
        {"nodeId":"1","url":"https://example.org/preview.mp4?token=1"},
        {"nodeId":2,"outputUrl":"https://example.org/final","outputType":"VIDEO"}
    ]});
    assert!(result_url(&body, None).is_err());
    assert_eq!(
        result_url(&body, Some("2")).unwrap(),
        "https://example.org/final"
    );
}

#[test]
fn submit_registered_rejects_names_and_unknown_ids() {
    let dir = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(dir.path().join("registry.db")).unwrap();
    let app = App::new("dance", "123");
    registry.upsert_app(&app).unwrap();
    let (hub, _listener) = local_hub();
    for id in ["dance", "456", ""] {
        let err = hub
            .submit_registered(&mut registry, id, "source.mp4", "person.png")
            .unwrap_err();
        assert!(
            matches!(err, Error::Invalid(msg) if msg.contains("未注册")),
            "{id:?}: {err}"
        );
    }
    assert!(registry.list_executions(&app.id).unwrap().is_empty());
}

fn mock_post(listener: &TcpListener, path: &str, data: Value) -> String {
    let (mut stream, _) = listener.accept().unwrap();
    let mut reader = io::BufReader::new(&stream);
    let mut lines = reader.by_ref().lines().map(Result::unwrap);
    assert_eq!(lines.next().unwrap(), format!("POST {path} HTTP/1.1"));
    let length = lines
        .take_while(|line| !line.is_empty())
        .filter_map(|line| {
            let (name, value) = line.split_once(':')?;
            name.eq_ignore_ascii_case("content-length")
                .then(|| value.trim().parse::<usize>().unwrap())
        })
        .last()
        .unwrap();
    let mut body = vec![0; length];
    reader.read_exact(&mut body).unwrap();
    let reply = json!({"code":0,"msg":"success","data":data}).to_string();
    write!(stream, "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{reply}", reply.len()).unwrap();
    String::from_utf8(body).unwrap()
}

#[test]
fn submit_registered_maps_uploads_and_records_task_for_both_ids() {
    let dir = tempfile::tempdir().unwrap();
    let video = dir.path().join("source.mp4");
    let image = dir.path().join("person.png");
    std::fs::write(&video, "video-content").unwrap();
    std::fs::write(&image, "image-content").unwrap();
    let mut app = App::new("dance", "123");
    for (name, node, kind) in [
        ("portrait", "42", MediaKind::Image),
        ("motion", "19", MediaKind::Video),
    ] {
        app.parameters.push(AppParameter {
            name: name.into(),
            node_id: node.into(),
            field_name: kind.as_str().into(),
            parameter_type: ParameterType::File,
            media_kind: Some(kind),
            required: true,
            default_value: None,
            remote_default: None,
            description: String::new(),
            allowed_values: vec![],
            active: true,
        });
    }
    for id in [&app.id, &app.remote_id] {
        let mut registry = Registry::open(dir.path().join(format!("{id}.db"))).unwrap();
        registry.upsert_app(&app).unwrap();
        let (hub, listener) = local_hub();
        let server = std::thread::spawn(move || {
            for (file, content) in [
                ("api/face.png", "image-content"),
                ("api/dance.mp4", "video-content"),
            ] {
                let body = mock_post(
                    &listener,
                    "/openapi/v2/media/upload/binary",
                    json!({"fileName":file}),
                );
                assert!(body.contains(content));
            }
            let body = mock_post(
                &listener,
                "/openapi/v2/run/ai-app/123",
                json!({"taskId":"987"}),
            );
            serde_json::from_str::<Value>(&body).unwrap()
        });
        let task = hub
            .submit_registered(
                &mut registry,
                id,
                video.to_str().unwrap(),
                image.to_str().unwrap(),
            )
            .unwrap();
        assert_eq!(task, "987");
        let request = server.join().unwrap();
        let nodes = json!([
            {"nodeId":"42","fieldName":"image","fieldValue":"api/face.png","description":""},
            {"nodeId":"19","fieldName":"video","fieldValue":"api/dance.mp4","description":""}
        ]);
        assert_eq!(request["nodeInfoList"], nodes);
        assert_eq!(request["instanceType"], "default");
        assert_eq!(request["usePersonalQueue"], "false");
        let records = registry.list_executions(&app.id).unwrap();
        assert_eq!(records.len(), 1);
        let record = &records[0];
        assert_eq!(record.app_id, app.id);
        assert_eq!(record.task_id.as_deref(), Some("987"));
        assert_eq!(record.status, ExecutionStatus::Submitted);
        assert!(record.started_at.is_some());
        assert_eq!(
            record.input_parameters,
            json!({"webappId":"123","nodes":nodes})
        );
    }
}

#[test]
fn maps_uploaded_files_to_workflow_inputs() {
    let workflow = Workflow {
        id: "123",
        video_node: "7",
        image_node: "10",
    };
    assert_eq!(
        workflow.nodes("api/source.mp4", "api/person.png"),
        json!([
            {"nodeId":"7","fieldName":"video","fieldValue":"api/source.mp4"},
            {"nodeId":"10","fieldName":"image","fieldValue":"api/person.png"}
        ])
    );
}

#[test]
fn selects_only_requested_video() {
    let body = json!({"code":0,"data":[{"nodeId":"1","fileType":"png"},{"nodeId":"2","fileType":"mp4","fileUrl":"https://example.com/preview.mp4"},{"nodeId":"3","fileType":"mp4","fileUrl":"https://example.com/final.mp4"}]});
    assert!(result_url(&body, None).is_err());
    assert_eq!(
        result_url(&body, Some("3")).unwrap(),
        "https://example.com/final.mp4"
    );
}

#[test]
fn rejects_html_and_never_overwrites_video() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("out.mp4");
    assert!(save(&b"<html>error</html>"[..], &path).is_err());
    let video = b"\0\0\0\x14ftypisom12345678";
    save(&video[..], &path).unwrap();
    assert!(save(&video[..], &path).is_err());
    assert_eq!(std::fs::read(path).unwrap(), video);
}
