use super::*;
use crate::registry::{ParameterType, Registry};
use serde_json::json;
use std::{
    io::{BufRead, BufReader, Write},
    net::TcpListener,
};

const KEY: &str = "import-secret-7391";
const URL: &str = "https://www.runninghub.cn/openapi/v2/run/ai-app/2079168949203304450";

fn serve(response: Value) -> String {
    serve_many(vec![response])
}

fn serve_many(responses: Vec<Value>) -> String {
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    std::thread::spawn(move || {
        for response in responses {
            let body = serde_json::to_vec(&response).unwrap();
            let (mut stream, _) = listener.accept().unwrap();
            let mut reader = BufReader::new(&stream);
            let mut request = String::new();
            while !request.ends_with("\r\n\r\n") {
                assert_ne!(reader.read_line(&mut request).unwrap(), 0);
            }
            assert!(request.starts_with(
                "GET /api/webapp/apiCallDemo?apiKey=import-secret-7391&webappId=2079168949203304450 "
            ));
            write!(
                stream,
                "HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                body.len()
            )
            .unwrap();
            stream.write_all(&body).unwrap();
        }
    });
    origin
}

#[test]
fn importing_an_api_url_persists_the_app_and_all_node_metadata() {
    let origin = serve(json!({"code":0,"data":{
        "webappName":"远程动作迁移",
        "nodeInfoList":[
            {"nodeId":"275","fieldName":"video","fieldType":"VIDEO","fieldValue":"old.mp4","description":"待替换视频"},
            {"nodeId":"299","fieldName":"image","fieldType":"IMAGE","fieldValue":"person.png","description":"人物参考图"},
            {"nodeId":"301","fieldName":"prompt","fieldType":"STRING","fieldValue":"dance","description":"提示词"},
            {"nodeId":"302","fieldName":"steps","fieldType":"INT","fieldValue":"28","description":"步数"},
            {"nodeId":"303","fieldName":"strength","fieldType":"FLOAT","fieldValue":"0.75","description":"强度"},
            {"nodeId":"304","fieldName":"loop","fieldType":"BOOLEAN","fieldValue":"false","description":"循环"},
            {"nodeId":"305","fieldName":"mode","fieldType":"LIST","fieldValue":"fast","description":"模式"}
        ]
    }}));
    let client = Client::new_mock(KEY, &origin).unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();

    let (app, created) = import_app(
        &mut registry,
        &client,
        KEY,
        URL,
        Some("动作替换"),
        Some("本地描述"),
    )
    .unwrap();

    assert!(created);
    assert_eq!(app.name, "动作替换");
    assert_eq!(app.remote_id, "2079168949203304450");
    assert_eq!(app.source_url, URL);
    assert_eq!(app.description, "本地描述");
    assert_eq!(registry.app(&app.id).unwrap(), Some(app.clone()));
    let parameters = app
        .parameters
        .iter()
        .map(|parameter| {
            (
                parameter.node_id.as_str(),
                parameter.field_name.as_str(),
                parameter.parameter_type,
                parameter.media_kind,
                parameter.default_value.clone(),
                parameter.remote_default.clone(),
                parameter.description.as_str(),
            )
        })
        .collect::<Vec<_>>();
    assert_eq!(
        parameters,
        [
            (
                "275",
                "video",
                ParameterType::File,
                Some(crate::registry::MediaKind::Video),
                None,
                Some(json!("old.mp4")),
                "待替换视频"
            ),
            (
                "299",
                "image",
                ParameterType::File,
                Some(crate::registry::MediaKind::Image),
                None,
                Some(json!("person.png")),
                "人物参考图"
            ),
            (
                "301",
                "prompt",
                ParameterType::String,
                None,
                None,
                Some(json!("dance")),
                "提示词"
            ),
            (
                "302",
                "steps",
                ParameterType::Integer,
                None,
                None,
                Some(json!(28)),
                "步数"
            ),
            (
                "303",
                "strength",
                ParameterType::Float,
                None,
                None,
                Some(json!(0.75)),
                "强度"
            ),
            (
                "304",
                "loop",
                ParameterType::Boolean,
                None,
                None,
                Some(json!(false)),
                "循环"
            ),
            (
                "305",
                "mode",
                ParameterType::Select,
                None,
                None,
                Some(json!("fast")),
                "模式"
            ),
        ]
    );
}

#[test]
fn importing_rejects_remote_metadata_containing_the_active_api_key() {
    let origin = serve(json!({"code":0,"data":{
        "webappName":"动作迁移",
        "nodeInfoList":[
            {"nodeId":"301","fieldName":"prompt","fieldType":"STRING","fieldValue":KEY,"description":"提示词"}
        ]
    }}));
    let client = Client::new_mock(KEY, &origin).unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();

    let error = import_app(&mut registry, &client, KEY, URL, None, None).unwrap_err();

    assert_eq!(error.code, "API_KEY_FORBIDDEN");
    assert!(registry.list_apps().unwrap().is_empty());
}

#[test]
fn repeated_remote_field_names_get_distinct_local_parameter_names() {
    let origin = serve(json!({"code":0,"data":{
        "webappName":"多图应用",
        "nodeInfoList":[
            {"nodeId":"10","fieldName":"image","fieldType":"IMAGE","fieldValue":"one.png","description":"主图"},
            {"nodeId":"20","fieldName":"image","fieldType":"IMAGE","fieldValue":"two.png","description":"参考图"}
        ]
    }}));
    let client = Client::new_mock(KEY, &origin).unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();

    let (app, _) = import_app(&mut registry, &client, KEY, URL, None, None).unwrap();

    assert_eq!(app.name, "多图应用");
    assert_eq!(
        app.parameters
            .iter()
            .map(|parameter| parameter.name.as_str())
            .collect::<Vec<_>>(),
        ["image", "image-20"]
    );
    assert_eq!(app.parameters[1].node_id, "20");
    assert_eq!(app.parameters[1].field_name, "image");
}

#[test]
fn importing_the_same_url_again_updates_metadata_and_nodes_in_place() {
    let origin = serve_many(vec![
        json!({"code":0,"data":{
            "webappName":"动作迁移",
            "nodeInfoList":[
                {"nodeId":"275","fieldName":"video","fieldType":"VIDEO","fieldValue":"old.mp4","description":"旧视频"}
            ]
        }}),
        json!({"code":0,"data":{
            "webappName":"动作迁移增强",
            "nodeInfoList":[
                {"nodeId":"275","fieldName":"video","fieldType":"VIDEO","fieldValue":"new.mp4","description":"新视频"},
                {"nodeId":"299","fieldName":"image","fieldType":"IMAGE","fieldValue":"person.png","description":"人物"}
            ]
        }}),
    ]);
    let client = Client::new_mock(KEY, &origin).unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();

    let (first, first_created) =
        import_app(&mut registry, &client, KEY, URL, None, Some("旧说明")).unwrap();
    let (second, second_created) =
        import_app(&mut registry, &client, KEY, URL, None, Some("新说明")).unwrap();

    assert!(first_created);
    assert!(!second_created);
    assert_eq!(second.id, first.id);
    assert_eq!(second.name, "动作迁移增强");
    assert_eq!(second.description, "新说明");
    assert_eq!(second.parameters.len(), 2);
    assert_eq!(second.parameters[0].default_value, None);
    assert_eq!(second.parameters[0].remote_default, Some(json!("new.mp4")));
    assert_eq!(registry.list_apps().unwrap().len(), 1);
}

#[test]
fn refreshing_updates_remote_nodes_and_disables_removed_nodes_without_losing_history() {
    let origin = serve_many(vec![
        json!({"code":0,"data":{
            "webappName":"动作迁移",
            "nodeInfoList":[
                {"nodeId":"275","fieldName":"video","fieldType":"VIDEO","fieldValue":"old.mp4","description":"旧视频"},
                {"nodeId":"299","fieldName":"image","fieldType":"IMAGE","fieldValue":"person.png","description":"人物"}
            ]
        }}),
        json!({"code":0,"data":{
            "webappName":"动作迁移",
            "nodeInfoList":[
                {"nodeId":"299","fieldName":"image","fieldType":"IMAGE","fieldValue":"new-person.png","description":"新人物说明"},
                {"nodeId":"301","fieldName":"seed","fieldType":"INT","fieldValue":"42","description":"随机种子"}
            ]
        }}),
    ]);
    let client = Client::new_mock(KEY, &origin).unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let (mut app, _) = import_app(&mut registry, &client, KEY, URL, None, None).unwrap();
    app.parameters[1].default_value = Some(json!("custom-person.png"));
    registry.upsert_app(&app).unwrap();
    let history = crate::registry::Execution::new(&app.id, json!({"video":"old.mp4"}));
    registry.upsert_execution(&history).unwrap();

    let (refreshed, summary) = refresh_app(&mut registry, &client, KEY, &app).unwrap();

    assert_eq!(refreshed.id, app.id);
    assert_eq!(summary.added, 1);
    assert_eq!(summary.disabled, 1);
    assert_eq!(summary.reactivated, 0);
    let video = refreshed
        .parameters
        .iter()
        .find(|parameter| parameter.field_name == "video")
        .unwrap();
    assert!(!video.active);
    assert_eq!(video.default_value, None);
    assert_eq!(video.remote_default, Some(json!("old.mp4")));
    let image = refreshed
        .parameters
        .iter()
        .find(|parameter| parameter.field_name == "image")
        .unwrap();
    assert!(image.active);
    assert_eq!(image.description, "新人物说明");
    assert_eq!(image.default_value, Some(json!("custom-person.png")));
    assert_eq!(image.remote_default, Some(json!("new-person.png")));
    let seed = refreshed
        .parameters
        .iter()
        .find(|parameter| parameter.field_name == "seed")
        .unwrap();
    assert!(seed.active);
    assert_eq!(seed.default_value, None);
    assert_eq!(seed.remote_default, Some(json!(42)));
    assert_eq!(registry.list_executions(&app.id).unwrap(), vec![history]);
}

#[test]
fn refreshing_reactivates_returning_nodes_with_their_local_name_and_default() {
    let origin = serve_many(vec![
        json!({"code":0,"data":{"nodeInfoList":[
            {"nodeId":"275","fieldName":"video","fieldType":"VIDEO","fieldValue":"old.mp4","description":"旧视频"}
        ]}}),
        json!({"code":0,"data":{"nodeInfoList":[
            {"nodeId":"299","fieldName":"image","fieldType":"IMAGE","fieldValue":"person.png","description":"人物"}
        ]}}),
        json!({"code":0,"data":{"nodeInfoList":[
            {"nodeId":"275","fieldName":"video","fieldType":"VIDEO","fieldValue":"new.mp4","description":"新视频"}
        ]}}),
    ]);
    let client = Client::new_mock(KEY, &origin).unwrap();
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let (mut app, _) = import_app(&mut registry, &client, KEY, URL, None, None).unwrap();
    app.parameters[0].name = "source".into();
    app.parameters[0].default_value = Some(json!("custom.mp4"));
    registry.upsert_app(&app).unwrap();

    let (without_video, _) = refresh_app(&mut registry, &client, KEY, &app).unwrap();
    let (restored, summary) = refresh_app(&mut registry, &client, KEY, &without_video).unwrap();

    assert_eq!(summary.reactivated, 1);
    assert_eq!(summary.disabled, 1);
    let video = restored
        .parameters
        .iter()
        .find(|parameter| parameter.field_name == "video")
        .unwrap();
    assert!(video.active);
    assert_eq!(video.name, "source");
    assert_eq!(video.default_value, Some(json!("custom.mp4")));
    assert_eq!(video.remote_default, Some(json!("new.mp4")));
    assert_eq!(video.description, "新视频");
}
