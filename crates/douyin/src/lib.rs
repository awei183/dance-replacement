//! 下载公开的抖音视频。

use regex::Regex;
use reqwest::{
    Url,
    blocking::{Client, Response},
    redirect::Policy,
};
use serde_json::Value;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tempfile::NamedTempFile;
use uuid::Uuid;

#[derive(Debug, thiserror::Error)]
pub enum Error {
    #[error("请提供抖音视频链接或分享短链")]
    InvalidLink,
    #[error("未找到公开的视频播放地址，请检查作品是否可访问")]
    Unavailable,
    #[error("返回内容不是 MP4 视频")]
    InvalidVideo,
    #[error("网络请求失败：{0}")]
    Http(#[from] reqwest::Error),
    #[error("读写失败：{0}")]
    Io(#[from] io::Error),
}

fn allowed(url: &Url, media: bool) -> bool {
    let host = url.host_str().unwrap_or_default();
    let matches = |domain: &str| {
        host == domain || host.strip_suffix(domain).is_some_and(|s| s.ends_with('.'))
    };
    url.scheme() == "https"
        && url.port().is_none()
        && url.username().is_empty()
        && url.password().is_none()
        && (matches("douyin.com")
            || matches("iesdouyin.com")
            || (media
                && [
                    "douyinvod.com",
                    "douyinpic.com",
                    "bytecdn.cn",
                    "byteimg.com",
                    "amemv.com",
                    "snssdk.com",
                ]
                .into_iter()
                .any(matches)))
}

fn client() -> Result<Client, Error> {
    Ok(Client::builder()
        .user_agent("Mozilla/5.0 (iPhone; CPU iPhone OS 16_6 like Mac OS X) AppleWebKit/605.1.15 Mobile/15E148 Safari/604.1")
        .connect_timeout(Duration::from_secs(10))
        .timeout(Duration::from_secs(300))
        .redirect(Policy::custom(|attempt| {
            if attempt.previous().len() > 5 || !allowed(attempt.url(), true) {
                attempt.error("重定向次数过多或目标域名不受支持")
            } else {
                attempt.follow()
            }
        }))
        .build()?)
}

fn share_url(input: &str) -> Result<Url, Error> {
    let mut url = input
        .split_whitespace()
        .find_map(|word| {
            let mut url = Url::parse(word).ok()?;
            if url.scheme() == "http" {
                url.set_scheme("https").ok()?;
            }
            allowed(&url, false).then_some(url)
        })
        .ok_or(Error::InvalidLink)?;
    url.set_fragment(None);
    Ok(url)
}

fn video_id(url: &Url, html: &str) -> Option<String> {
    if let Some(id) = url
        .path()
        .split_once("/video/")
        .and_then(|(_, tail)| tail.split('/').next())
        .filter(|id| !id.is_empty() && id.bytes().all(|b| b.is_ascii_digit()))
    {
        return Some(id.to_owned());
    }
    if let Some((_, id)) = url.query_pairs().find(|(key, id)| {
        matches!(key.as_ref(), "modal_id" | "item_id")
            && !id.is_empty()
            && id.bytes().all(|b| b.is_ascii_digit())
    }) {
        return Some(id.into_owned());
    }
    let pattern = Regex::new(r#"(?:item_id=|"itemId"\s*:\s*")([0-9]+)"#).ok()?;
    Some(pattern.captures(html)?[1].to_owned())
}

fn media_urls(raw: &str) -> Option<Vec<Url>> {
    let mut url = Url::parse(raw).ok()?;
    if url.scheme() == "http" {
        url.set_scheme("https").ok()?;
    }
    if url.path().contains("/playwm/") {
        let path = url.path().replace("/playwm/", "/play/");
        url.set_path(&path);
    }
    if !allowed(&url, true) {
        return None;
    }
    let mut urls = Vec::with_capacity(4);
    if let Some(query) = url.query()
        && query
            .split('&')
            .any(|pair| pair.split_once('=').is_some_and(|(key, _)| key == "ratio"))
    {
        for ratio in ["4k", "2k", "1080p"] {
            let mut candidate = url.clone();
            let candidate_query = query
                .split('&')
                .map(|pair| {
                    pair.split_once('=')
                        .filter(|(key, _)| *key == "ratio")
                        .map_or_else(|| pair.to_owned(), |_| format!("ratio={ratio}"))
                })
                .collect::<Vec<String>>()
                .join("&");
            candidate.set_query(Some(&candidate_query));
            if candidate != url {
                urls.push(candidate);
            }
        }
    }
    urls.push(url);
    Some(urls)
}

fn playback(html: &str) -> Vec<Url> {
    for marker in [
        "window._ROUTER_DATA",
        "id=\"_ROUTER_DATA\"",
        "id='_ROUTER_DATA'",
    ] {
        let Some((_, tail)) = html.split_once(marker) else {
            continue;
        };
        let Some((script, _)) = tail.split_once("</script>") else {
            continue;
        };
        let Some(start) = script.find('{') else {
            continue;
        };
        let Some(Ok(data)) = serde_json::Deserializer::from_str(&script[start..])
            .into_iter::<Value>()
            .next()
        else {
            continue;
        };
        let Some(routes) = data["loaderData"].as_object() else {
            continue;
        };
        for route in routes.values() {
            let video = route.pointer("/videoInfoRes/item_list/0/video");
            let Some(video) = video else {
                continue;
            };
            let mut addresses = Vec::new();
            for field in ["play_addr", "play_addr_h264", "play_addr_bytevc1"] {
                if let Some(address) = video.get(field) {
                    addresses.push(address);
                }
            }
            let mut bit_rates: Vec<_> = video
                .get("bit_rate")
                .and_then(Value::as_array)
                .into_iter()
                .flatten()
                .collect();
            bit_rates.sort_by_key(|rate| {
                std::cmp::Reverse(
                    rate.get("bit_rate")
                        .and_then(Value::as_u64)
                        .unwrap_or_default(),
                )
            });
            addresses.extend(
                bit_rates
                    .into_iter()
                    .filter_map(|rate| rate.get("play_addr")),
            );
            if let Some(address) = video.get("download_addr") {
                addresses.push(address);
            }
            for address in addresses {
                let Some(list) = address.get("url_list").and_then(Value::as_array) else {
                    continue;
                };
                let urls: Vec<_> = list
                    .iter()
                    .filter_map(Value::as_str)
                    .filter_map(media_urls)
                    .flatten()
                    .collect();
                if !urls.is_empty() {
                    return urls;
                }
            }
        }
    }
    let fallback = || {
        let pattern = Regex::new(r#"\bplayAddr"?\s*:\s*\[\s*\{\s*"src"\s*:\s*("[^"\n]+")"#).ok()?;
        let raw = serde_json::from_str::<String>(&pattern.captures(html)?[1]).ok()?;
        media_urls(&raw)
    };
    fallback().unwrap_or_default()
}

fn metadata(html: &str) -> Value {
    for marker in [
        "window._ROUTER_DATA",
        "id=\"_ROUTER_DATA\"",
        "id='_ROUTER_DATA'",
    ] {
        let Some((_, tail)) = html.split_once(marker) else {
            continue;
        };
        let Some((script, _)) = tail.split_once("</script>") else {
            continue;
        };
        let Some(start) = script.find('{') else {
            continue;
        };
        let Some(Ok(data)) = serde_json::Deserializer::from_str(&script[start..])
            .into_iter::<Value>()
            .next()
        else {
            continue;
        };
        let Some(routes) = data["loaderData"].as_object() else {
            continue;
        };
        for route in routes.values() {
            if let Some(item) = route.pointer("/videoInfoRes/item_list/0") {
                return item.clone();
            }
        }
    }
    Value::Null
}

fn page(client: &Client, url: Url) -> Result<(Url, String), Error> {
    let response = client
        .get(url)
        .timeout(Duration::from_secs(25))
        .send()?
        .error_for_status()?;
    let final_url = response.url().clone();
    let mut html = String::new();
    response.take(8 * 1024 * 1024).read_to_string(&mut html)?;
    Ok((final_url, html))
}

fn mp4_header(source: &mut impl Read) -> Result<[u8; 12], Error> {
    let mut header = [0; 12];
    let mut offset = 0;
    while offset < header.len() {
        match source.read(&mut header[offset..]) {
            Ok(0) => return Err(Error::InvalidVideo),
            Ok(bytes) => offset += bytes,
            Err(err) => return Err(Error::Io(err)),
        }
    }
    if &header[4..8] != b"ftyp" {
        return Err(Error::InvalidVideo);
    }
    Ok(header)
}

/// 可分块读取、不会将整个视频载入内存的抖音视频流。
pub struct VideoStream<R = Response> {
    response: R,
    header: [u8; 12],
    header_offset: usize,
    video_id: String,
    metadata: Value,
}

impl<R> VideoStream<R> {
    /// 返回抖音作品 ID。
    pub fn video_id(&self) -> &str {
        &self.video_id
    }

    /// 返回抖音页面提供的作品元数据。
    pub fn metadata(&self) -> &Value {
        &self.metadata
    }
}

impl<R: Read> Read for VideoStream<R> {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        if buffer.is_empty() {
            return Ok(0);
        }
        if self.header_offset < self.header.len() {
            let remaining = &self.header[self.header_offset..];
            let bytes = remaining.len().min(buffer.len());
            buffer[..bytes].copy_from_slice(&remaining[..bytes]);
            self.header_offset += bytes;
            return Ok(bytes);
        }
        self.response.read(buffer)
    }
}

fn video_sources(client: &Client, url: Url) -> Result<(String, String, Vec<Url>, Value), Error> {
    let (id, mut urls, mut item) = if let Some(id) = video_id(&url, "") {
        (id, Vec::new(), Value::Null)
    } else {
        let (resolved, html) = page(client, url)?;
        (
            video_id(&resolved, &html).ok_or(Error::InvalidLink)?,
            playback(&html),
            metadata(&html),
        )
    };
    let share = format!("https://www.iesdouyin.com/share/video/{id}/");
    if urls.is_empty() {
        let url = Url::parse(&share).map_err(|_| Error::InvalidLink)?;
        let html = page(client, url)?.1;
        urls = playback(&html);
        item = metadata(&html);
    }
    Ok((id, share, urls, item))
}

/// 打开公开视频并返回流式读取器，调用方可用 [`Read`] 分块处理视频。
///
/// # Examples
///
/// ```no_run
/// use std::io::Read;
///
/// let mut video = dance_replacement_douyin::open_video(
///     "https://www.douyin.com/video/123456",
/// )?;
/// let mut chunk = [0; 64 * 1024];
/// let bytes = video.read(&mut chunk)?;
/// println!("视频 {}，读取到 {bytes} 字节", video.video_id());
/// # Ok::<(), Box<dyn std::error::Error>>(())
/// ```
pub fn open_video(input: &str) -> Result<VideoStream, Error> {
    let url = share_url(input)?;
    let client = client()?;
    let (id, share, urls, metadata) = video_sources(&client, url)?;
    let mut last = Error::Unavailable;
    for url in urls {
        let response = client
            .get(url)
            .header("Referer", &share)
            .send()
            .and_then(|response| response.error_for_status());
        match response {
            Err(err) => last = Error::Http(err.without_url()),
            Ok(mut response) => match mp4_header(&mut response) {
                Ok(header) => {
                    return Ok(VideoStream {
                        response,
                        header,
                        header_offset: 0,
                        video_id: id,
                        metadata,
                    });
                }
                Err(Error::InvalidVideo) => last = Error::InvalidVideo,
                Err(err) => return Err(err),
            },
        }
    }
    Err(last)
}

/// 同步下载完成后的视频文件和元数据详情。
#[derive(Debug, Clone, PartialEq)]
pub struct DownloadedVideo {
    pub directory_id: Option<String>,
    pub video_id: String,
    pub video_path: PathBuf,
    pub metadata_path: Option<PathBuf>,
    pub size_bytes: u64,
    pub metadata: Value,
}

fn save(mut source: impl Read, path: &Path) -> Result<u64, Error> {
    let header = mp4_header(&mut source)?;
    let parent = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut file = NamedTempFile::new_in(parent)?;
    file.write_all(&header)?;
    let copied = io::copy(&mut source, &mut file)?;
    if copied == 0 {
        return Err(Error::InvalidVideo);
    }
    file.flush()?;
    file.persist_noclobber(path).map_err(|err| err.error)?;
    Ok(header.len() as u64 + copied)
}

fn persist_download(
    source: impl Read,
    video_id: &str,
    metadata: &Value,
    output: Option<&Path>,
    root: &Path,
) -> Result<DownloadedVideo, Error> {
    let (directory_id, path, metadata_path) = match output {
        Some(path) => (None, PathBuf::from(path), None),
        None => {
            let id = Uuid::new_v4().to_string();
            let directory = root.join(&id);
            (
                Some(id),
                directory.join("video.mp4"),
                Some(directory.join("meta.json")),
            )
        }
    };
    if let Some(parent) = path.parent().filter(|p| !p.as_os_str().is_empty()) {
        std::fs::create_dir_all(parent)?;
    }
    if path.try_exists()? {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "目标文件已存在").into());
    }
    let size_bytes = save(source, &path)?;
    if let Some(metadata_path) = &metadata_path {
        let encoded = serde_json::to_vec_pretty(metadata)
            .map_err(|err| io::Error::new(io::ErrorKind::InvalidData, err))?;
        std::fs::write(metadata_path, encoded)?;
    }
    Ok(DownloadedVideo {
        directory_id,
        video_id: video_id.to_owned(),
        video_path: path,
        metadata_path,
        size_bytes,
        metadata: metadata.clone(),
    })
}

#[cfg(test)]
fn default_output() -> (PathBuf, PathBuf) {
    let directory = download_root().join(Uuid::new_v4().to_string());
    (directory.join("video.mp4"), directory.join("meta.json"))
}

/// 返回下载记录的默认根目录。CLI 自行传入配置中的目录。
pub fn download_root() -> PathBuf {
    PathBuf::from("downloads/douyin")
}

/// 同步下载视频和元数据，默认保存为
/// `downloads/douyin/<UUID>/video.mp4` 与 `meta.json`，不覆盖已有文件。
pub fn download(input: &str, output: Option<&Path>) -> Result<PathBuf, Error> {
    download_with_root(input, output, &download_root())
}

/// 使用指定下载根目录同步下载视频和元数据。
pub fn download_with_root(
    input: &str,
    output: Option<&Path>,
    root: &Path,
) -> Result<PathBuf, Error> {
    Ok(download_details_with_root(input, output, root)?.video_path)
}

/// 使用指定下载根目录同步下载视频和元数据，并返回完整下载详情。
pub fn download_details_with_root(
    input: &str,
    output: Option<&Path>,
    root: &Path,
) -> Result<DownloadedVideo, Error> {
    let mut video = open_video(input)?;
    let video_id = video.video_id().to_owned();
    let metadata = video.metadata().clone();
    persist_download(&mut video, &video_id, &metadata, output, root)
}

#[cfg(test)]
mod tests;
