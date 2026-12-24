use axum::{
    Json, Router,
    body::Body,
    extract::{Multipart, Path, State},
    http::{HeaderMap, HeaderValue, StatusCode, header},
    response::Response,
    routing::{get, post},
};
use dance_replacement_core::{RunningHub, Workflow};
use rh_cli::{
    api::Client,
    app_import,
    registry::{App, Registry},
};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use std::{
    collections::HashMap,
    env,
    path::{Path as FsPath, PathBuf},
    sync::{Arc, Mutex},
    time::SystemTime,
};
use tokio::io::AsyncWriteExt;
use tokio::net::TcpListener;
use uuid::Uuid;

const MAX_UPLOAD_BYTES: usize = 512 * 1024 * 1024;
const INDEX: &str = include_str!("../frontend/dist/index.html");
const STYLES: &str = include_str!("../frontend/dist/styles.css");
const SCRIPT: &str = include_str!("../frontend/dist/app.js");
const VENDOR: &str = include_str!("../frontend/dist/vendor.js");
const STYLES_BR: &[u8] = include_bytes!("../frontend/dist/styles.css.br");
const SCRIPT_BR: &[u8] = include_bytes!("../frontend/dist/app.js.br");
const VENDOR_BR: &[u8] = include_bytes!("../frontend/dist/vendor.js.br");

#[derive(Clone)]
struct AppState {
    tasks: Arc<Mutex<HashMap<String, TaskRecord>>>,
    registry: Arc<Mutex<Registry>>,
    api_key: Option<String>,
    workflow: WorkflowConfig,
}

#[derive(Clone)]
struct WorkflowConfig {
    id: Option<String>,
    video_node: Option<String>,
    image_node: Option<String>,
}

#[derive(Clone, Serialize)]
struct TaskRecord {
    id: String,
    status: String,
    created_at: u64,
    message: String,
}

#[derive(Serialize)]
struct Health {
    status: &'static str,
    configured: bool,
}

#[derive(Deserialize)]
struct AddAppRequest {
    url: String,
    name: Option<String>,
    description: Option<String>,
}

#[derive(Debug)]
struct Uploads {
    video: Option<PathBuf>,
    image: Option<PathBuf>,
}

impl Drop for Uploads {
    fn drop(&mut self) {
        for path in [&self.video, &self.image].into_iter().flatten() {
            let _ = std::fs::remove_file(path);
        }
    }
}

pub async fn serve() {
    let database_path = rh_cli::registry::configured_database_path(None)
        .expect("无法解析 RunningHub 应用注册库路径");
    let state = AppState {
        tasks: Arc::new(Mutex::new(HashMap::new())),
        registry: Arc::new(Mutex::new(
            Registry::open(database_path).expect("无法打开 RunningHub 应用注册库"),
        )),
        api_key: env::var("RUNNINGHUB_API_KEY")
            .ok()
            .filter(|value| !value.trim().is_empty()),
        workflow: WorkflowConfig {
            id: env::var("RUNNINGHUB_WORKFLOW_ID").ok(),
            video_node: env::var("RUNNINGHUB_VIDEO_NODE").ok(),
            image_node: env::var("RUNNINGHUB_IMAGE_NODE").ok(),
        },
    };
    let address =
        env::var("DANCE_REPLACEMENT_WEB_ADDR").unwrap_or_else(|_| "127.0.0.1:8787".to_owned());
    let app = Router::new()
        .route("/", get(index))
        .route("/styles.css", get(styles))
        .route("/app.js", get(script))
        .route("/vendor.js", get(vendor))
        .route("/api/health", get(health))
        .route("/api/apps", get(apps).post(add_app))
        .route("/api/tasks", get(tasks))
        .route("/api/tasks", post(submit))
        .route("/api/tasks/{id}", get(task))
        .with_state(state)
        .layer(axum::extract::DefaultBodyLimit::max(MAX_UPLOAD_BYTES));
    let listener = TcpListener::bind(&address)
        .await
        .unwrap_or_else(|error| panic!("无法监听 {address}：{error}"));
    println!("舞台控制台已启动：http://{address}");
    axum::serve(listener, app).await.expect("Web 服务异常退出");
}

#[tokio::main]
#[allow(dead_code)]
async fn main() {
    serve().await;
}

async fn index() -> Response {
    asset_response(INDEX, "text/html; charset=utf-8")
}

async fn styles(headers: HeaderMap) -> Response {
    compressed_asset_response(&headers, STYLES, STYLES_BR, "text/css; charset=utf-8")
}

async fn script(headers: HeaderMap) -> Response {
    compressed_asset_response(
        &headers,
        SCRIPT,
        SCRIPT_BR,
        "text/javascript; charset=utf-8",
    )
}

async fn vendor(headers: HeaderMap) -> Response {
    compressed_asset_response(
        &headers,
        VENDOR,
        VENDOR_BR,
        "text/javascript; charset=utf-8",
    )
}

fn asset_response(content: &str, content_type: &'static str) -> Response {
    Response::builder()
        .header(header::CONTENT_TYPE, HeaderValue::from_static(content_type))
        .header(header::CACHE_CONTROL, HeaderValue::from_static("no-store"))
        .body(Body::from(content.to_owned()))
        .expect("静态资源响应必须有效")
}

fn compressed_asset_response(
    headers: &HeaderMap,
    content: &str,
    compressed: &[u8],
    content_type: &'static str,
) -> Response {
    let accepts_brotli = headers
        .get(header::ACCEPT_ENCODING)
        .and_then(|value| value.to_str().ok())
        .is_some_and(|value| {
            value
                .split(',')
                .any(|encoding| encoding.trim().starts_with("br"))
        });
    let mut response = Response::builder()
        .header(header::CONTENT_TYPE, HeaderValue::from_static(content_type))
        .header(header::VARY, HeaderValue::from_static("Accept-Encoding"));
    response = response.header(header::CACHE_CONTROL, HeaderValue::from_static("no-store"));
    if accepts_brotli {
        response = response.header(header::CONTENT_ENCODING, HeaderValue::from_static("br"));
        response
            .body(Body::from(compressed.to_vec()))
            .expect("Brotli 静态资源响应必须有效")
    } else {
        response
            .body(Body::from(content.to_owned()))
            .expect("静态资源响应必须有效")
    }
}

async fn health(State(state): State<AppState>) -> Json<Health> {
    Json(Health {
        status: "ready",
        configured: state.api_key.is_some() && state.workflow.is_ready(),
    })
}

async fn apps(State(state): State<AppState>) -> Result<Json<Vec<App>>, (StatusCode, Json<Value>)> {
    let registry = state.registry.lock().expect("注册库锁不应中毒");
    registry
        .list_apps()
        .map(Json)
        .map_err(|error| api_error(StatusCode::INTERNAL_SERVER_ERROR, &error.to_string()))
}

async fn add_app(
    State(state): State<AppState>,
    Json(request): Json<AddAppRequest>,
) -> Result<Json<App>, (StatusCode, Json<Value>)> {
    let key = state.api_key.clone().ok_or_else(|| {
        api_error(
            StatusCode::PRECONDITION_FAILED,
            "请先设置 RUNNINGHUB_API_KEY",
        )
    })?;
    if request.url.trim().is_empty() {
        return Err(api_error(
            StatusCode::BAD_REQUEST,
            "请输入 RunningHub 应用链接",
        ));
    }
    let client = Client::new(&key, false)
        .map_err(|error| api_error(StatusCode::BAD_GATEWAY, &error.to_string()))?;
    let registry = state.registry.clone();
    let url = request.url;
    let name = request.name;
    let description = request.description;
    tokio::task::spawn_blocking(move || {
        let mut registry = registry.lock().expect("注册库锁不应中毒");
        app_import::import_app(
            &mut registry,
            &client,
            &key,
            &url,
            name.as_deref(),
            description.as_deref(),
        )
        .map(|(app, _)| Json(app))
        .map_err(|error| api_error(StatusCode::BAD_GATEWAY, &error.to_string()))
    })
    .await
    .map_err(|_| api_error(StatusCode::BAD_GATEWAY, "应用导入线程异常"))?
}

async fn tasks(State(state): State<AppState>) -> Json<Vec<TaskRecord>> {
    let mut records = state
        .tasks
        .lock()
        .expect("任务锁不应中毒")
        .values()
        .cloned()
        .collect::<Vec<_>>();
    records.sort_by_key(|task| std::cmp::Reverse(task.created_at));
    Json(records)
}

async fn task(
    State(state): State<AppState>,
    Path(id): Path<String>,
) -> Result<Json<TaskRecord>, (StatusCode, Json<Value>)> {
    let record = state
        .tasks
        .lock()
        .expect("任务锁不应中毒")
        .get(&id)
        .cloned()
        .ok_or_else(|| api_error(StatusCode::NOT_FOUND, "找不到这个任务"))?;

    let Some(key) = state.api_key.clone() else {
        return Ok(Json(record));
    };
    let client = rh_cli::api::Client::new(&key, false)
        .map_err(|error| api_error(StatusCode::BAD_GATEWAY, &error.to_string()))?;
    let response = tokio::task::spawn_blocking(move || client.task_status(&id))
        .await
        .map_err(|_| api_error(StatusCode::BAD_GATEWAY, "状态查询线程异常"))?
        .map_err(|error| api_error(StatusCode::BAD_GATEWAY, &error.to_string()))?;
    let mut current = record;
    current.status = remote_status(&response).to_owned();
    current.message = response["errorMessage"]
        .as_str()
        .unwrap_or("RunningHub 已返回最新状态")
        .to_owned();
    state
        .tasks
        .lock()
        .expect("任务锁不应中毒")
        .insert(current.id.clone(), current.clone());
    Ok(Json(current))
}

async fn submit(
    State(state): State<AppState>,
    multipart: Multipart,
) -> Result<Json<TaskRecord>, (StatusCode, Json<Value>)> {
    let uploads = save_uploads(multipart).await?;
    let video = uploads
        .video
        .clone()
        .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, "请先选择原视频"))?;
    let image = uploads
        .image
        .clone()
        .ok_or_else(|| api_error(StatusCode::BAD_REQUEST, "请先选择人物参考图"))?;
    if !state.workflow.is_ready() || state.api_key.is_none() {
        return Err(api_error(
            StatusCode::PRECONDITION_FAILED,
            "服务尚未配置 RunningHub 工作流或 API Key",
        ));
    }
    let config = state.workflow.clone();
    let key = state.api_key.clone().expect("已检查 API Key");
    let submission = tokio::task::spawn_blocking(move || {
        let hub = RunningHub::new(key)?;
        let workflow = Workflow {
            id: config.id.as_deref().expect("已检查工作流 ID"),
            video_node: config.video_node.as_deref().expect("已检查视频节点"),
            image_node: config.image_node.as_deref().expect("已检查图片节点"),
        };
        hub.submit(&workflow, &video, &image)
    })
    .await;
    let remote_id = submission
        .map_err(|_| api_error(StatusCode::BAD_GATEWAY, "提交线程异常"))?
        .map_err(|error| api_error(StatusCode::BAD_GATEWAY, &error.to_string()))?;
    let record = TaskRecord {
        id: remote_id,
        status: "submitted".to_owned(),
        created_at: now(),
        message: "素材已上传，任务进入 RunningHub 队列".to_owned(),
    };
    state
        .tasks
        .lock()
        .expect("任务锁不应中毒")
        .insert(record.id.clone(), record.clone());
    Ok(Json(record))
}

async fn save_uploads(mut multipart: Multipart) -> Result<Uploads, (StatusCode, Json<Value>)> {
    let root = env::temp_dir().join("dance-replacement-web");
    tokio::fs::create_dir_all(&root)
        .await
        .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "无法创建临时目录"))?;
    let mut uploads = Uploads {
        video: None,
        image: None,
    };
    while let Some(field) = multipart
        .next_field()
        .await
        .map_err(|_| api_error(StatusCode::BAD_REQUEST, "上传内容无法读取"))?
    {
        let Some(name) = field.name().map(str::to_owned) else {
            continue;
        };
        if name != "video" && name != "image" {
            continue;
        }
        let extension = field
            .file_name()
            .and_then(|file| FsPath::new(file).extension())
            .and_then(|ext| ext.to_str())
            .unwrap_or("bin");
        let path = root.join(format!("{}-{name}.{extension}", Uuid::new_v4()));
        let slot = if name == "video" {
            &mut uploads.video
        } else {
            &mut uploads.image
        };
        if let Some(previous) = slot.replace(path.clone()) {
            let _ = tokio::fs::remove_file(previous).await;
        }
        let mut output = tokio::fs::File::create(&path)
            .await
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "无法保存上传文件"))?;
        let mut size = 0;
        let mut field = field;
        while let Some(chunk) = field
            .chunk()
            .await
            .map_err(|_| api_error(StatusCode::BAD_REQUEST, "上传文件无法读取"))?
        {
            size += chunk.len();
            output
                .write_all(&chunk)
                .await
                .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "无法保存上传文件"))?;
        }
        if size == 0 {
            return Err(api_error(StatusCode::BAD_REQUEST, "上传文件不能为空"));
        }
        output
            .flush()
            .await
            .map_err(|_| api_error(StatusCode::INTERNAL_SERVER_ERROR, "无法保存上传文件"))?;
    }
    Ok(uploads)
}

impl WorkflowConfig {
    fn is_ready(&self) -> bool {
        [&self.id, &self.video_node, &self.image_node]
            .into_iter()
            .all(|value| {
                value
                    .as_deref()
                    .is_some_and(|value| !value.trim().is_empty())
            })
    }
}

fn remote_status(response: &Value) -> String {
    response["status"]
        .as_str()
        .or_else(|| response["data"]["status"].as_str())
        .unwrap_or("submitted")
        .to_ascii_lowercase()
}

fn api_error(status: StatusCode, message: &str) -> (StatusCode, Json<Value>) {
    (status, Json(json!({ "error": message })))
}

fn now() -> u64 {
    SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .map(|duration| duration.as_secs())
        .unwrap_or_default()
}
