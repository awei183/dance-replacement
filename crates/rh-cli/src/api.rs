use std::fs::{self, File};
use std::io::{Read, Seek, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use base64::{Engine, engine::general_purpose::STANDARD};
use reqwest::blocking::{Client as Http, RequestBuilder, multipart::Form};
use reqwest::{Url, redirect::Policy};
use serde_json::{Value, json};
use std::{env, sync::RwLock};
use tempfile::NamedTempFile;

use crate::{Error, Result};

#[cfg(test)]
#[path = "api_tests.rs"]
mod tests;

const INLINE_LIMIT: u64 = 5 * 1024 * 1024;
const QUERY: &str = "/openapi/v2/query";

/// Blocking RunningHub API client with safe result downloads and secret redaction.
pub struct Client {
    http: Http,
    downloads: Http,
    origin: RwLock<String>,
    key: String,
    verbose: bool,
    sleep: fn(Duration),
    test_sleep: Option<Duration>,
}

/// Selects the RunningHub submission protocol and result-layout policy for a task.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TaskTarget<'a> {
    /// A standard model endpoint whose output kind selects the default extension.
    Model {
        /// Logical output kind such as `image`, `video`, `audio`, or `3d`.
        kind: &'a str,
    },
    /// A RunningHub AI application; default output is grouped by app and task ID.
    App {
        /// Local application name, or the remote ID when the app was not registered.
        app_name: &'a str,
    },
}

enum UploadEndpoint {
    Media,
    App,
}

impl Client {
    /// Create a RunningHub client, honoring the local test origin in debug builds.
    ///
    /// # Errors
    ///
    /// Returns `API_ERROR` when the HTTP client cannot be initialized.
    pub fn new(key: &str, verbose: bool) -> Result<Self> {
        #[cfg(debug_assertions)]
        if let Some(origin) = crate::config::ConfigStore::load()?.test_api_origin() {
            if !Url::parse(&origin).is_ok_and(|url| url.host_str() == Some("127.0.0.1")) {
                return Err(Error::new("API_ERROR", "测试地址必须指向 127.0.0.1。"));
            }
            return Self::new_with_origin(key, verbose, &origin);
        }
        Self::new_with_origin(key, verbose, "https://www.runninghub.cn")
    }

    /// Create a client that sends API requests to an explicit RunningHub-compatible origin.
    ///
    /// This is used by local HTTP mocks and compatible gateways; credentials are
    /// still redacted from errors and never included in result downloads.
    ///
    /// # Errors
    ///
    /// Returns `API_ERROR` for an invalid origin or HTTP client initialization failure.
    pub fn new_with_origin(key: &str, verbose: bool, origin: &str) -> Result<Self> {
        let origin = origin.trim_end_matches('/');
        let parsed = Url::parse(origin)
            .map_err(|_| Error::new("API_ERROR", "RunningHub API origin 无效。"))?;
        if !matches!(parsed.scheme(), "http" | "https")
            || !parsed.username().is_empty()
            || parsed.password().is_some()
        {
            return Err(Error::new("API_ERROR", "RunningHub API origin 无效。"));
        }
        let builder = || {
            let builder = Http::builder().timeout(Duration::from_secs(60));
            if cfg!(test) || parsed.host_str() == Some("127.0.0.1") {
                builder.no_proxy()
            } else {
                builder
            }
        };
        let init_error = |_| Error::new("API_ERROR", "无法初始化 HTTP 客户端。");
        // API requests can also contain credentials in the query or multipart body.
        let http = builder()
            .redirect(Policy::none())
            .build()
            .map_err(init_error)?;
        let downloads = builder().referer(false).build().map_err(init_error)?;
        #[cfg(debug_assertions)]
        let test_sleep = crate::config::ConfigStore::load()?
            .test_poll_delay_ms()
            .map(Duration::from_millis);
        #[cfg(not(debug_assertions))]
        let test_sleep = None;
        Ok(Self {
            http,
            downloads,
            origin: RwLock::new(origin.into()),
            key: key.into(),
            verbose,
            sleep: std::thread::sleep,
            test_sleep,
        })
    }

    #[cfg(test)]
    pub(crate) fn new_mock(key: &str, origin: &str) -> Result<Self> {
        Self::new_with_origin(key, false, origin)
    }

    pub fn guard_registry(&self, registry: &mut crate::registry::Registry) {
        registry.forbid_secret(&self.key);
    }

    fn origin(&self) -> String {
        self.origin
            .read()
            .expect("RunningHub origin lock poisoned")
            .clone()
    }

    fn redact(&self, text: &str) -> String {
        if self.key.is_empty() {
            text.to_owned()
        } else {
            text.replace(&self.key, "****")
        }
    }

    fn with_detail(&self, code: &'static str, message: &str, mut detail: Value) -> Error {
        fn scrub(client: &Client, value: &mut Value) {
            match value {
                Value::String(s) => *s = client.redact(s),
                Value::Array(items) => items.iter_mut().for_each(|v| scrub(client, v)),
                Value::Object(map) => {
                    for (k, v) in map {
                        match k.to_ascii_lowercase().as_str() {
                            "apikey" | "api_key" | "api-key" | "authorization" | "token" => {
                                *v = json!("****")
                            }
                            _ => scrub(client, v),
                        }
                    }
                }
                _ => {}
            }
        }
        scrub(self, &mut detail);
        let mut error = Error::new(code, self.redact(message));
        error.detail = detail;
        error
    }

    fn send(&self, build: impl Fn(&str) -> Result<RequestBuilder>, upload: bool) -> Result<Value> {
        let origin = self.origin();
        let response = self.send_once(build(&origin)?, upload);
        if !matches!(response, Err(ref error) if error.code == "AUTH_FAILED") {
            return response;
        }
        let Some(fallback) = alternate_origin(&origin) else {
            return response;
        };
        let response = self.send_once(build(fallback)?, upload);
        if response.is_ok() {
            *self
                .origin
                .write()
                .expect("RunningHub origin lock poisoned") = fallback.to_owned();
        }
        response
    }

    fn send_once(&self, request: RequestBuilder, upload: bool) -> Result<Value> {
        let network_error = |e: reqwest::Error| {
            let reason = if e.is_timeout() {
                "请求超时"
            } else {
                "网络请求失败"
            };
            Error::new(if upload { "UPLOAD_FAILED" } else { "API_ERROR" }, reason)
        };
        let response = request.send().map_err(network_error)?;
        let status = response.status();
        if self.verbose {
            eprintln!("RunningHub HTTP {status}");
        }
        let bytes = response.bytes().map_err(network_error)?;
        let body = serde_json::from_slice::<Value>(&bytes);
        if !status.is_success() {
            let data = body.unwrap_or_default();
            let raw = String::from_utf8_lossy(&bytes);
            let message = string_field(&data, &["msg", "message"]).unwrap_or(&raw);
            let combined = format!("{status} {} {message}", data["code"]).to_ascii_lowercase();
            let msg = self.redact(message);
            if ["auth", "401", "403", "token", "key"]
                .iter()
                .any(|s| combined.contains(*s))
            {
                return Err(self.with_detail(
                    "AUTH_FAILED",
                    &format!("API key 验证失败：{msg}"),
                    json!({"manage_url":"https://www.runninghub.cn/enterprise-api/sharedApi"}),
                ));
            }
            if insufficient(&combined) {
                return Err(self.with_detail(
                    "INSUFFICIENT_BALANCE",
                    &format!("账户余额不足：{msg}"),
                    json!({"recharge_url":"https://www.runninghub.cn/vip-rights/4"}),
                ));
            }
            return Err(Error::new(
                "API_ERROR",
                format!("RunningHub API 请求失败：{msg}"),
            ));
        }
        let body = body.map_err(|_| Error::new("API_ERROR", "RunningHub 返回了无效 JSON。"))?;
        if let Some(message) = auth_message(&body) {
            return Err(self.with_detail(
                "AUTH_FAILED",
                &format!("API key 验证失败：{message}"),
                json!({"manage_url":"https://www.runninghub.cn/enterprise-api/sharedApi"}),
            ));
        }
        Ok(body)
    }

    /// Upload a workflow input and return its RunningHub file name.
    ///
    /// # Errors
    ///
    /// Returns file, upload, or response parsing errors.
    pub fn workflow_input(&self, path: &Path) -> Result<String> {
        let data = self.upload_file(path, UploadEndpoint::Media)?;
        string_field(&data, &["fileName"])
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
            .ok_or_else(|| Error::new("UPLOAD_FAILED", "上传响应缺少文件名"))
    }

    pub fn submit_app(&self, id: u64, nodes: Vec<Value>) -> Result<String> {
        let body = json!({
            "nodeInfoList": nodes,
            "instanceType": "default",
            "usePersonalQueue": "false",
        });
        let response = self.post(&format!("/openapi/v2/run/ai-app/{id}"), &body)?;
        if response["code"].as_i64().is_some_and(|code| code != 0) {
            let message = response["msg"]
                .as_str()
                .or_else(|| response["message"].as_str())
                .or_else(|| response["errorMessage"].as_str())
                .unwrap_or("提交 AI 应用失败。");
            return Err(self.with_detail("SUBMIT_FAILED", message, response.clone()));
        }
        let data = &response["data"];
        let Some(id) = scalar(&response["taskId"])
            .or_else(|| scalar(&data["taskId"]))
            .filter(|id| !id.trim().is_empty() && id != "0")
        else {
            return Err(self.with_detail(
                "SUBMIT_FAILED",
                "提交成功但响应中没有 taskId。",
                response,
            ));
        };
        let tips = response["promptTips"]
            .as_str()
            .or_else(|| data["promptTips"].as_str());
        if let Some(tips) = tips.filter(|s| has_node_errors(s)) {
            if env::var_os("DANCE_REPLACEMENT_DEBUG_UPLOAD").is_some() {
                eprintln!("RunningHub node validation response: {}", self.redact(tips));
            }
            return Err(self.with_detail("NODE_ERRORS", "工作流节点校验失败。", tips.into()));
        }
        Ok(id)
    }

    /// Submit a RunningHub workflow and return its remote task ID.
    ///
    /// # Errors
    ///
    /// Returns request, remote rejection, or missing-task-ID errors.
    pub fn submit_workflow(&self, id: &str, nodes: Value) -> Result<String> {
        let body = self.post(
            "/task/openapi/create",
            &json!({"apiKey":self.key,"workflowId":id,"nodeInfoList":nodes}),
        )?;
        let code = body["code"]
            .as_i64()
            .ok_or_else(|| Error::new("API_ERROR", "工作流响应缺少状态码"))?;
        if code != 0 {
            return Err(Error::new(
                "SUBMIT_FAILED",
                format!("提交工作流失败，错误码：{code}"),
            ));
        }
        string_field(&body["data"], &["taskId"])
            .filter(|s| !s.trim().is_empty())
            .map(str::to_owned)
            .ok_or_else(|| Error::new("SUBMIT_FAILED", "工作流响应缺少任务 ID"))
    }

    /// Poll a RunningHub workflow until it succeeds or fails.
    ///
    /// # Errors
    ///
    /// Returns request, remote task, timeout, or response parsing errors.
    pub fn workflow_outputs(&self, id: &str) -> Result<Value> {
        let start = std::time::Instant::now();
        loop {
            let body = self.post(
                "/task/openapi/outputs",
                &json!({"apiKey":self.key,"taskId":id}),
            )?;
            match body["code"].as_i64() {
                Some(0) => return Ok(body),
                Some(804 | 813) => (),
                Some(code) => {
                    return Err(Error::new(
                        "TASK_FAILED",
                        format!("工作流任务失败，错误码：{code}"),
                    ));
                }
                None => return Err(Error::new("API_ERROR", "工作流响应缺少状态码")),
            }
            if start.elapsed() >= Duration::from_secs(3600) {
                return Err(Error::new("TIMEOUT", "等待超时，请用 fetch 继续查询"));
            }
            self.wait(Duration::from_secs(5));
        }
    }

    /// Download a workflow result without API credentials. Debug mocks may use same-origin loopback HTTP.
    ///
    /// # Errors
    ///
    /// Returns `DOWNLOAD_FAILED` for disallowed URLs or unsuccessful responses.
    pub fn download_workflow_output(&self, raw: &str) -> Result<impl Read> {
        let invalid = || Error::new("DOWNLOAD_FAILED", "无效的结果链接");
        let url = Url::parse(raw).map_err(|_| invalid())?;
        if !url.username().is_empty() || url.password().is_some() {
            return Err(invalid());
        }
        let client = match url.scheme() {
            "https" => &self.downloads,
            // 调试用 HTTP 下载只能访问同一个本机服务，禁止重定向。
            #[cfg(debug_assertions)]
            "http"
                if url.host_str() == Some("127.0.0.1")
                    && url.origin().ascii_serialization() == self.origin() =>
            {
                &self.http
            }
            _ => return Err(invalid()),
        };
        client
            .get(url)
            .timeout(Duration::from_secs(600))
            .send()
            .and_then(|r| r.error_for_status())
            .map_err(|_| Error::new("DOWNLOAD_FAILED", "工作流结果下载失败"))
    }

    /// Submit an asynchronous task and return its remote task ID without waiting.
    ///
    /// # Errors
    ///
    /// Returns the remote request error or `SUBMIT_FAILED` when no task ID is present.
    pub fn submit_async(&self, path: &str, body: &Value) -> Result<String> {
        let response = self.post(path, body)?;
        task_id_from_response(&response).ok_or_else(|| {
            self.with_detail("SUBMIT_FAILED", "提交成功但响应中没有 taskId。", response)
        })
    }

    /// Query the current remote status of an asynchronous task.
    ///
    /// # Errors
    ///
    /// Returns the remote request or response parsing error.
    pub fn task_status(&self, id: &str) -> Result<Value> {
        self.post(QUERY, &json!({"taskId": id}))
    }

    /// Wait for an asynchronous task and download/collect its result.
    ///
    /// # Errors
    ///
    /// Returns polling, task failure, download, or output-path errors.
    pub fn fetch_task(
        &self,
        id: &str,
        output: Option<&str>,
        output_dir: &Path,
        target: TaskTarget<'_>,
    ) -> Result<Value> {
        let result = self.poll(id)?;
        self.collect_result(result, id, output, output_dir, target)
    }

    /// Send a JSON POST request to a RunningHub API path.
    ///
    /// # Errors
    ///
    /// Returns network, authentication, balance, or response parsing errors.
    pub fn post(&self, path: &str, body: &Value) -> Result<Value> {
        self.send(
            |origin| {
                let mut request = self
                    .http
                    .post(format!("{origin}{path}"))
                    .header("Host", origin_host(origin))
                    .bearer_auth(&self.key)
                    .json(body);
                if matches!(path, QUERY | "/task/openapi/outputs") {
                    request = request.timeout(Duration::from_secs(30));
                }
                Ok(request)
            },
            false,
        )
    }

    /// Send a GET request to a RunningHub API path.
    ///
    /// # Errors
    ///
    /// Returns network, authentication, balance, or response parsing errors.
    pub fn get(&self, path: &str, params: &[(&str, &str)]) -> Result<Value> {
        self.send(
            |origin| {
                Ok(self
                    .http
                    .get(format!("{origin}{path}"))
                    .header("Host", origin_host(origin))
                    .query(params))
            },
            false,
        )
    }

    /// Fetch the public application definition used to discover editable nodes.
    ///
    /// # Errors
    ///
    /// Returns the remote request or response parsing error.
    pub fn app_definition(&self, id: &str, key: &str) -> Result<Value> {
        self.get(
            "/api/webapp/apiCallDemo",
            &[("apiKey", key), ("webappId", id)],
        )
    }

    /// Encode or upload a model media input for submission.
    ///
    /// # Errors
    ///
    /// Returns file, upload, or media encoding errors.
    pub fn media(&self, input: &str) -> Result<String> {
        self.media_with_upload(input, false)
    }

    /// Encode or upload a model media input, optionally forcing upload.
    ///
    /// # Errors
    ///
    /// Returns file, upload, or media encoding errors.
    pub fn media_with_upload(&self, input: &str, force: bool) -> Result<String> {
        if input.starts_with("http://") || input.starts_with("https://") {
            return Ok(input.into());
        }
        let path = expand_home(Path::new(input));
        let size = fs::metadata(&path).map_err(|_| file_error(&path))?.len();
        if force || size > INLINE_LIMIT {
            let data = self.upload_file(&path, UploadEndpoint::Media)?;
            return string_field(&data, &["download_url"])
                .map(str::to_owned)
                .ok_or_else(|| Error::new("UPLOAD_FAILED", "上传成功但响应中没有 download_url。"));
        }
        let bytes = fs::read(&path).map_err(|_| file_error(&path))?;
        let ext = path
            .extension()
            .unwrap_or_default()
            .to_string_lossy()
            .to_ascii_lowercase();
        let mime = match ext.as_str() {
            "jpg" | "jpeg" | "jpe" => "image/jpeg",
            "webp" => "image/webp",
            "gif" => "image/gif",
            "bmp" => "image/bmp",
            "tiff" | "tif" => "image/tiff",
            "avif" => "image/avif",
            "heic" => "image/heic",
            "svg" => "image/svg+xml",
            "mp4" => "video/mp4",
            "mov" => "video/quicktime",
            "webm" => "video/webm",
            "mkv" => "video/x-matroska",
            "avi" => "video/x-msvideo",
            "mp3" => "audio/mpeg",
            "m4a" => "audio/mp4",
            "wav" => "audio/x-wav",
            "flac" => "audio/flac",
            "ogg" => "audio/ogg",
            "aac" => "audio/aac",
            "txt" => "text/plain",
            "glb" => "model/gltf-binary",
            _ => "image/png",
        };
        Ok(format!("data:{mime};base64,{}", STANDARD.encode(bytes)))
    }

    /// Upload a local file through RunningHub's AI-application upload endpoint.
    ///
    /// # Errors
    ///
    /// Returns file, upload, or response parsing errors.
    pub fn upload(&self, path: &Path) -> Result<Value> {
        self.upload_file(&expand_home(path), UploadEndpoint::App)
    }

    fn upload_file(&self, path: &Path, endpoint: UploadEndpoint) -> Result<Value> {
        let is_app = matches!(endpoint, UploadEndpoint::App);
        let mut response = self.send(
            |origin| {
                let form = Form::new()
                    .file("file", path)
                    .map_err(|_| file_error(path))?;
                if env::var_os("DANCE_REPLACEMENT_DEBUG_UPLOAD").is_some() {
                    let size = fs::metadata(path)
                        .map(|meta| meta.len())
                        .unwrap_or_default();
                    eprintln!(
                        "RunningHub upload request: POST {origin}/openapi/v2/media/upload/binary \
                         Host={host} file={} size={size} bytes Authorization=Bearer:<redacted>",
                        path.display(),
                        host = origin_host(origin),
                    );
                }
                let request = self
                    .http
                    .post(format!("{origin}/openapi/v2/media/upload/binary"))
                    .header("Host", origin_host(origin))
                    .bearer_auth(&self.key)
                    .multipart(form);
                Ok(request.timeout(Duration::from_secs(120)))
            },
            true,
        )?;
        if response["code"] != 0 || (is_app && response["msg"] != "success") {
            let msg = string_field(&response, &["msg", "message"]).unwrap_or("无错误信息");
            return Err(Error::new(
                "UPLOAD_FAILED",
                format!("上传失败：{}", self.redact(msg)),
            ));
        }
        if is_app && string_field(&response["data"], &["fileName"]).is_none() {
            return Err(Error::new(
                "UPLOAD_FAILED",
                "上传成功但响应中没有 fileName。",
            ));
        }
        Ok(response["data"].take())
    }

    pub fn poll(&self, id: &str) -> Result<Value> {
        let body = json!({"taskId":id});
        let mut failures = 0;
        for elapsed in (5..=1200).step_by(5) {
            self.wait(Duration::from_secs(5));
            let response = (0..3).find_map(|attempt| {
                if attempt > 0 {
                    self.wait(Duration::from_secs(2));
                }
                self.post(QUERY, &body).ok()
            });
            let Some(response) = response else {
                failures += 1;
                if self.verbose {
                    eprintln!("{elapsed}s NETWORK_RETRY");
                }
                if failures >= 5 {
                    return Err(Error::new("API_ERROR", "连续多次轮询失败，任务状态未知。"));
                }
                continue;
            };
            failures = 0;
            let status = response["status"].as_str().unwrap_or("UNKNOWN");
            if self.verbose {
                eprintln!("{elapsed}s {}", self.redact(status));
            }
            match status {
                "SUCCESS" => return Ok(response),
                "FAILED" => {
                    let msg =
                        self.redact(response["errorMessage"].as_str().unwrap_or("Unknown error"));
                    let code = scalar(&response["errorCode"]).unwrap_or_default();
                    if insufficient(&format!("{msg} {code}").to_ascii_lowercase()) {
                        return Err(self.with_detail(
                            "INSUFFICIENT_BALANCE",
                            &format!("任务失败：{msg}"),
                            response,
                        ));
                    }
                    let summary = format!(
                        "任务失败：[{}] {}{}",
                        self.redact(&code),
                        msg,
                        failure_reason_summary(&response)
                    );
                    return Err(self.with_detail("TASK_FAILED", &summary, response));
                }
                _ => {}
            }
        }
        Err(Error::new("TASK_TIMEOUT", "任务超过 1200s 仍未完成。"))
    }

    fn wait(&self, duration: Duration) {
        if let Some(test_sleep) = self.test_sleep {
            std::thread::sleep(test_sleep);
        } else {
            (self.sleep)(duration);
        }
    }

    /// Poll a submitted task and download its outputs for the selected target.
    ///
    /// # Errors
    ///
    /// Returns submission, polling, task failure, download, or output-path errors.
    pub fn finish(
        &self,
        response: Value,
        output: Option<&str>,
        output_dir: &Path,
        target: TaskTarget<'_>,
    ) -> Result<Value> {
        let data = &response["data"];
        let is_app = matches!(target, TaskTarget::App { .. });
        if is_app && response["code"].as_i64().is_some_and(|code| code != 0) {
            let msg = response["msg"]
                .as_str()
                .unwrap_or("提交 AI 应用失败。")
                .to_owned();
            return Err(self.with_detail("SUBMIT_FAILED", &msg, response));
        }
        let id = if is_app {
            scalar(&response["taskId"]).or_else(|| scalar(&data["taskId"]))
        } else {
            [
                &response["taskId"],
                &response["task_id"],
                &data["taskId"],
                &data["task_id"],
            ]
            .into_iter()
            .find_map(scalar)
        };
        let Some(id) = id else {
            return Err(self.with_detail(
                "SUBMIT_FAILED",
                "提交成功但响应中没有 taskId。",
                response,
            ));
        };
        if is_app
            && response["promptTips"]
                .as_str()
                .or_else(|| data["promptTips"].as_str())
                .is_some_and(has_node_errors)
        {
            return Err(self.with_detail(
                "NODE_ERRORS",
                "工作流节点校验失败。",
                response["promptTips"]
                    .as_str()
                    .map(Value::from)
                    .unwrap_or_else(|| data["promptTips"].clone()),
            ));
        }
        let result = if !is_app
            && response["status"] == "SUCCESS"
            && response["results"]
                .as_array()
                .is_some_and(|a| !a.is_empty())
        {
            response
        } else {
            self.poll(&id)?
        };
        self.collect_result(result, &id, output, output_dir, target)
    }

    fn collect_result(
        &self,
        result: Value,
        id: &str,
        output: Option<&str>,
        output_dir: &Path,
        target: TaskTarget<'_>,
    ) -> Result<Value> {
        let is_app = matches!(target, TaskTarget::App { .. });
        let Some(items) = result["results"].as_array().filter(|a| !a.is_empty()) else {
            return Err(self.with_detail("TASK_FAILED", "任务完成但没有返回结果。", result));
        };
        let mut urls = Vec::new();
        let mut texts = Vec::new();
        for item in items {
            if let Some(url) = string_field(item, &["url", "outputUrl"]) {
                urls.push((url, string_field(item, &["outputType"])));
            } else if let Some(text) = ["text", "content", "output"]
                .iter()
                .find_map(|k| scalar(&item[*k]))
            {
                texts.push(text);
            }
        }
        if !is_app && urls.is_empty() && texts.is_empty() {
            return Err(self.with_detail(
                "TASK_FAILED",
                "结果中没有可下载文件或文本。",
                result["results"].clone(),
            ));
        }
        let numbered = if is_app {
            urls.len() > 1
        } else {
            items.len() > 1
        };
        let mut files = Vec::new();
        for (i, (url, ext)) in urls.into_iter().enumerate() {
            let ext = ext
                .map(str::to_owned)
                .unwrap_or_else(|| guess_ext(url, target));
            let path = output_path(
                output,
                output_dir,
                target,
                id,
                &ext,
                numbered.then_some(i + 1),
            )?;
            self.download(url, &path)?;
            files.push(path.canonicalize()?.to_string_lossy().into_owned());
        }
        let usage = &result["usage"];
        let cost = scalar(&usage["consumeMoney"]).or_else(|| {
            let value = &usage["thirdPartyConsumeMoney"];
            (!value.is_null()).then(|| {
                value
                    .as_str()
                    .map(str::to_owned)
                    .unwrap_or_else(|| value.to_string())
            })
        });
        Ok(json!({
            "files": files,
            "texts": texts,
            "cost": cost,
            "duration": usage["taskCostTime"],
            "task_id": id,
        }))
    }

    fn download(&self, url: &str, path: &Path) -> Result<()> {
        let failed = || Error::new("DOWNLOAD_FAILED", "下载失败。");
        let url = Url::parse(url).map_err(|_| failed())?;
        if !matches!(url.scheme(), "http" | "https")
            || !url.username().is_empty()
            || url.password().is_some()
        {
            return Err(failed());
        }
        let mut response = self
            .downloads
            .get(url)
            .timeout(Duration::from_secs(300))
            .send()
            .map_err(|_| failed())?;
        if !response.status().is_success() {
            return Err(Error::new(
                "DOWNLOAD_FAILED",
                format!("下载失败：HTTP {}", response.status()),
            ));
        }
        let parent = path
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let write_error = |_| {
            Error::new(
                "DOWNLOAD_FAILED",
                format!("写入文件失败：{}", path.display()),
            )
        };
        fs::create_dir_all(parent).map_err(write_error)?;
        let mut tmp = NamedTempFile::new_in(parent).map_err(write_error)?;
        response.copy_to(tmp.as_file_mut()).map_err(|_| failed())?;
        patch_mov(tmp.as_file_mut()).map_err(write_error)?;
        tmp.persist(path).map_err(|e| write_error(e.error))?;
        Ok(())
    }
}

fn alternate_origin(origin: &str) -> Option<&'static str> {
    match origin {
        "https://www.runninghub.cn" => Some("https://www.runninghub.ai"),
        "https://www.runninghub.ai" => Some("https://www.runninghub.cn"),
        _ => None,
    }
}

fn origin_host(origin: &str) -> String {
    Url::parse(origin)
        .ok()
        .and_then(|url| url.host_str().map(str::to_owned))
        .unwrap_or_else(|| origin.to_owned())
}

fn auth_message(body: &Value) -> Option<&str> {
    let message = string_field(body, &["msg", "message"])?;
    let combined = format!("{} {message}", body["code"]).to_ascii_lowercase();
    ["auth", "401", "403", "token", "key", "verification"]
        .iter()
        .any(|term| combined.contains(term))
        .then_some(message)
}

fn failure_reason_summary(response: &Value) -> String {
    let reason = &response["failedReason"];
    let mut details = Vec::new();
    for (label, key) in [
        ("异常", "exception_type"),
        ("节点", "node_name"),
        ("说明", "exception_message"),
    ] {
        if let Some(value) = reason[key].as_str().filter(|value| !value.is_empty()) {
            details.push(format!("{label}：{value}"));
        }
    }
    if details.is_empty() {
        String::new()
    } else {
        format!("（{}）", details.join("；"))
    }
}

pub(crate) fn has_node_errors(tips: &str) -> bool {
    serde_json::from_str::<Value>(tips)
        .ok()
        .and_then(|value| value.get("node_errors").cloned())
        .map_or_else(
            || tips.contains("node_errors"),
            |errors| errors.as_object().is_none_or(|object| !object.is_empty()),
        )
}

fn string_field<'a>(value: &'a Value, names: &[&str]) -> Option<&'a str> {
    names
        .iter()
        .find_map(|name| value[*name].as_str().filter(|s| !s.is_empty()))
}

/// Extract a task ID from the response shapes used by RunningHub endpoints.
///
/// Both top-level and `data`-nested `taskId`/`task_id` values are recognized,
/// including non-zero numeric IDs.
pub fn task_id_from_response(value: &Value) -> Option<String> {
    [
        &value["taskId"],
        &value["task_id"],
        &value["data"]["taskId"],
        &value["data"]["task_id"],
    ]
    .into_iter()
    .find_map(scalar)
}

fn scalar(value: &Value) -> Option<String> {
    match value {
        Value::String(s) if !s.is_empty() => Some(s.clone()),
        Value::Number(n) if n.as_f64() != Some(0.0) => Some(n.to_string()),
        _ => None,
    }
}

fn insufficient(text: &str) -> bool {
    ["balance", "insufficient", "余额", "credit"]
        .iter()
        .any(|s| text.contains(*s))
}

fn file_error(path: &Path) -> Error {
    Error::new(
        "FILE_NOT_FOUND",
        format!("文件读取失败：{}", path.display()),
    )
}

fn expand_home(path: &Path) -> PathBuf {
    if let (Ok(rest), Some(home)) = (path.strip_prefix("~"), std::env::var_os("HOME")) {
        return PathBuf::from(home).join(rest);
    }
    path.to_owned()
}

fn guess_ext(url: &str, target: TaskTarget<'_>) -> String {
    if matches!(target, TaskTarget::App { .. }) {
        return url
            .split(['?', '#'])
            .next()
            .and_then(|s| s.rsplit('/').next())
            .and_then(|s| s.rsplit_once('.'))
            .map_or_else(|| "png".into(), |(_, ext)| ext.to_ascii_lowercase());
    }
    let kind = match target {
        TaskTarget::Model { kind } => kind,
        TaskTarget::App { .. } => unreachable!("app targets return before reading model kind"),
    };
    match kind {
        "image" => "png",
        "video" => "mp4",
        "audio" => "mp3",
        "3d" => "glb",
        "string" => "txt",
        _ => "bin",
    }
    .into()
}

fn output_path(
    output: Option<&str>,
    dir: &Path,
    target: TaskTarget<'_>,
    task_id: &str,
    ext: &str,
    index: Option<usize>,
) -> Result<PathBuf> {
    if ext.is_empty()
        || !ext
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'_' | b'-'))
    {
        return Err(Error::new("DOWNLOAD_FAILED", "无效的输出文件扩展名。"));
    }
    let default = if matches!(target, TaskTarget::App { .. }) {
        "app_result"
    } else {
        "result"
    };
    let mut path = match output.filter(|s| !s.is_empty()) {
        Some(s) => {
            let path = expand_home(Path::new(s));
            if path.is_dir() || s.ends_with(['/', '\\']) {
                path.join(default)
            } else {
                path
            }
        }
        None => match target {
            TaskTarget::Model { .. } => dir.join(default),
            TaskTarget::App { app_name } => dir
                .join(path_segment(app_name, "app"))
                .join(path_segment(task_id, "task"))
                .join(default),
        },
    };
    let suffix = path
        .extension()
        .and_then(|s| s.to_str())
        .filter(|s| s.eq_ignore_ascii_case(ext))
        .unwrap_or(ext);
    let stem = path
        .file_stem()
        .ok_or_else(|| Error::new("DOWNLOAD_FAILED", "无效的输出路径。"))?
        .to_string_lossy();
    let name = match index {
        Some(i) => format!("{stem}_{i}.{suffix}"),
        None => format!("{stem}.{suffix}"),
    };
    path.set_file_name(name);
    Ok(path)
}

fn path_segment(value: &str, fallback: &str) -> String {
    let segment = value
        .chars()
        .map(|character| {
            if character.is_alphanumeric() || matches!(character, '-' | '_') {
                character
            } else {
                '_'
            }
        })
        .collect::<String>();
    let segment = segment.trim_matches('_');
    if segment.is_empty() {
        fallback.to_owned()
    } else {
        segment.to_owned()
    }
}

fn patch_mov(file: &mut File) -> std::io::Result<()> {
    file.rewind()?;
    let mut header = Vec::with_capacity(64);
    (&mut *file).take(64).read_to_end(&mut header)?;
    if header.len() < 16 || &header[4..12] != b"ftypqt  " {
        return Ok(());
    }
    let size = u32::from_be_bytes([header[0], header[1], header[2], header[3]]) as usize;
    if !(16..=header.len()).contains(&size) {
        return Ok(());
    }
    header[8..12].copy_from_slice(b"isom");
    let brands = b"isomiso2avc1mp41";
    let count = ((size - 16) / 4 * 4).min(brands.len());
    header[16..16 + count].copy_from_slice(&brands[..count]);
    header[16 + count..size].fill(0);
    file.rewind()?;
    file.write_all(&header[..size])
}
