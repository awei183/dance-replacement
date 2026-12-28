use axum::{
    Json, Router,
    extract::{DefaultBodyLimit, Multipart, Path, State},
    http::{StatusCode, header},
    routing::{get, post},
};
use serde::Deserialize;
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};
use tokio::net::TcpListener;
use uuid::Uuid;

const APP_ID: &str = "2079168949203304450";
const APP_NAME: &str = "本地人物替换";
const VIDEO: &[u8] = include_bytes!("../fixtures/sample.mp4");
const IMAGE: &[u8] = include_bytes!("../fixtures/sample.png");

struct Mock {
    origin: String,
    fail: bool,
    models: HashMap<String, String>,
    tasks: Mutex<HashMap<String, Task>>,
}

struct Task {
    polled: bool,
    result: Value,
}

#[derive(Deserialize)]
struct Catalog {
    endpoints: Vec<Endpoint>,
}

#[derive(Deserialize)]
struct Endpoint {
    endpoint: String,
    output_type: String,
}

/// Serve an isolated set of tasks on a bound listener. Tests can bind port 0.
pub async fn serve(listener: TcpListener, fail: bool) -> std::io::Result<()> {
    let catalog: Catalog = serde_json::from_str(include_str!("../../rh-cli/capabilities.json"))?;
    let models = catalog
        .endpoints
        .into_iter()
        .map(|item| (item.endpoint, item.output_type))
        .collect();
    let state = Arc::new(Mock {
        origin: format!("http://{}", listener.local_addr()?),
        fail,
        models,
        tasks: Mutex::default(),
    });
    let app = Router::new()
        .route("/uc/openapi/accountStatus", post(account))
        .route("/openapi/v2/aiapp/list", post(app_list))
        .route("/api/webapp/apiCallDemo", get(definition))
        .route("/task/openapi/upload", post(upload))
        .route("/openapi/v2/media/upload/binary", post(upload))
        .route("/task/openapi/ai-app/run", post(submit))
        .route("/openapi/v2/run/ai-app/{id}", post(submit_ai_app))
        .route("/task/openapi/create", post(submit))
        .route("/openapi/v2/{*endpoint}", post(model))
        .route("/openapi/v2/query", post(query))
        .route("/task/openapi/outputs", post(outputs))
        .route(
            "/sample.mp4",
            get(async || ([(header::CONTENT_TYPE, "video/mp4")], VIDEO)),
        )
        .route(
            "/sample.png",
            get(async || ([(header::CONTENT_TYPE, "image/png")], IMAGE)),
        )
        .layer(DefaultBodyLimit::max(512 * 1024 * 1024))
        .with_state(state);
    axum::serve(listener, app).await
}

fn success(data: Value) -> Json<Value> {
    Json(json!({"code": 0, "msg": "success", "data": data}))
}

async fn account() -> Json<Value> {
    success(json!({"remainMoney":"100.00", "currency":"CNY", "apiType":"MOCK"}))
}

async fn app_list(Json(body): Json<Value>) -> Json<Value> {
    let mut records = Vec::new();
    if body["current"].as_i64().unwrap_or(1) == 1 {
        records.push(json!({"title": APP_NAME, "invokeExample":format!("POST /openapi/v2/run/ai-app/{APP_ID}")}));
    }
    success(json!({"records":records, "total":1, "pages":1, "hasNext":false}))
}

async fn definition() -> Json<Value> {
    success(json!({"webappName": APP_NAME, "nodeInfoList":[
        {"nodeId":"275", "fieldName":"video", "fieldType":"VIDEO", "fieldValue":"sample.mp4"},
        {"nodeId":"39", "fieldName":"image", "fieldType":"IMAGE", "fieldValue":"sample.png"},
        {"nodeId":"52", "fieldName":"prompt", "fieldType":"STRING", "fieldValue":"dance"}
    ]}))
}

async fn upload(
    State(mock): State<Arc<Mock>>,
    mut form: Multipart,
) -> Result<Json<Value>, StatusCode> {
    let mut file = None;
    while let Some(mut field) = form.next_field().await.map_err(|e| e.status())? {
        if field.name() == Some("file") {
            let sample = match field.content_type() {
                Some(kind) if kind.starts_with("video/") => "sample.mp4",
                _ => "sample.png",
            };
            while let Some(chunk) = field.chunk().await.map_err(|e| e.status())? {
                if !chunk.is_empty() {
                    file = Some(sample);
                }
            }
        }
    }
    let file = file.ok_or(StatusCode::BAD_REQUEST)?;
    Ok(success(
        json!({"fileName":file, "download_url":format!("{}/{file}",mock.origin)}),
    ))
}

impl Mock {
    fn start(&self, result: Value) -> String {
        let id = Uuid::new_v4().to_string();
        self.tasks.lock().unwrap().insert(
            id.clone(),
            Task {
                polled: false,
                result,
            },
        );
        id
    }

    fn poll(&self, id: &str) -> Result<Option<Value>, &'static str> {
        let mut tasks = self.tasks.lock().unwrap();
        let task = tasks.get_mut(id).ok_or("未知的模拟任务 ID")?;
        if !task.polled {
            task.polled = true;
            return Ok(None);
        }
        if self.fail {
            return Err("模拟任务失败");
        }
        Ok(Some(task.result.clone()))
    }

    fn media(&self, ext: &str) -> Value {
        json!({"nodeId":"1", "url":format!("{}/sample.{ext}",self.origin), "outputType":ext})
    }
}

async fn submit(State(mock): State<Arc<Mock>>, Json(body): Json<Value>) -> Json<Value> {
    if !body["nodeInfoList"].is_array()
        || (body["webappId"].is_null() && body["workflowId"].is_null())
    {
        return Json(json!({"code":400, "msg":"缺少应用或工作流 ID 或节点列表"}));
    }
    success(json!({"taskId": mock.start(mock.media("mp4"))}))
}

async fn submit_ai_app(
    State(mock): State<Arc<Mock>>,
    Path(id): Path<String>,
    Json(mut body): Json<Value>,
) -> Json<Value> {
    body["webappId"] = id.into();
    submit(State(mock), Json(body)).await
}

async fn model(
    State(mock): State<Arc<Mock>>,
    Path(endpoint): Path<String>,
    Json(_): Json<Value>,
) -> Result<Json<Value>, StatusCode> {
    let result = match mock.models.get(&endpoint).map(String::as_str) {
        Some("image") => mock.media("png"),
        Some("video") => mock.media("mp4"),
        Some("text") => json!({"text":"mock result"}),
        Some(_) => return Err(StatusCode::NOT_IMPLEMENTED),
        None => return Err(StatusCode::NOT_FOUND),
    };
    Ok(Json(
        json!({"taskId":mock.start(result), "status":"QUEUED"}),
    ))
}

async fn query(State(mock): State<Arc<Mock>>, Json(body): Json<Value>) -> Json<Value> {
    let id = body["taskId"].as_str().unwrap_or_default();
    Json(match mock.poll(id) {
        Ok(None) => json!({"taskId":id, "status":"RUNNING"}),
        Ok(Some(result)) => {
            json!({"taskId":id, "status":"SUCCESS", "results":[result], "usage":{"consumeMoney":"0", "taskCostTime":1}})
        }
        Err(msg) => json!({"taskId":id, "status":"FAILED", "errorCode":805, "errorMessage":msg}),
    })
}

async fn outputs(State(mock): State<Arc<Mock>>, Json(body): Json<Value>) -> Json<Value> {
    match mock.poll(body["taskId"].as_str().unwrap_or_default()) {
        Ok(None) => Json(json!({"code":804, "msg":"RUNNING"})),
        Ok(Some(result)) => success(
            json!([{"nodeId":result["nodeId"],"fileUrl":result["url"],"fileType":result["outputType"]}]),
        ),
        Err(msg) => Json(json!({"code":805, "msg":msg})),
    }
}
