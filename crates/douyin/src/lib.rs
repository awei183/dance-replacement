//! 下载公开的抖音视频。

use regex::Regex;
use reqwest::{Url, blocking::Client, redirect::Policy};
use serde_json::Value;
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;
use tempfile::NamedTempFile;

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

fn media_url(raw: &str) -> Option<Url> {
    let mut url = Url::parse(raw).ok()?;
    if url.scheme() == "http" {
        url.set_scheme("https").ok()?;
    }
    allowed(&url, true).then_some(url)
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
            if let Some(list) = route
                .pointer("/videoInfoRes/item_list/0/video/play_addr/url_list")
                .and_then(Value::as_array)
            {
                let urls: Vec<_> = list
                    .iter()
                    .filter_map(Value::as_str)
                    .filter_map(media_url)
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
        media_url(&raw)
    };
    fallback().into_iter().collect()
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

fn save(mut source: impl Read, path: &Path) -> Result<(), Error> {
    let mut header = [0; 12];
    source.read_exact(&mut header)?;
    if &header[4..8] != b"ftyp" {
        return Err(Error::InvalidVideo);
    }
    let mut file = NamedTempFile::new_in(path.parent().unwrap_or(Path::new(".")))?;
    file.write_all(&header)?;
    if io::copy(&mut source, &mut file)? == 0 {
        return Err(Error::InvalidVideo);
    }
    file.flush()?;
    file.persist_noclobber(path).map_err(|err| err.error)?;
    Ok(())
}

/// 同步下载视频，默认保存为当前目录下的 `<视频 ID>.mp4`，不覆盖已有文件。
pub fn download(input: &str, output: Option<&Path>) -> Result<PathBuf, Error> {
    let url = share_url(input)?;
    let client = client()?;
    let (id, mut urls) = if let Some(id) = video_id(&url, "") {
        (id, Vec::new())
    } else {
        let (resolved, html) = page(&client, url)?;
        (
            video_id(&resolved, &html).ok_or(Error::InvalidLink)?,
            playback(&html),
        )
    };
    let path = output
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from(format!("{id}.mp4")));
    if path.try_exists()? {
        return Err(io::Error::new(io::ErrorKind::AlreadyExists, "目标文件已存在").into());
    }
    let share = format!("https://www.iesdouyin.com/share/video/{id}/");
    if urls.is_empty() {
        let url = Url::parse(&share).map_err(|_| Error::InvalidLink)?;
        urls = playback(&page(&client, url)?.1);
    }
    let mut last = Error::Unavailable;
    for url in urls {
        let response = client
            .get(url)
            .header("Referer", &share)
            .send()
            .and_then(|r| r.error_for_status());
        match response {
            Err(err) => last = Error::Http(err.without_url()),
            Ok(body) => match save(body, &path) {
                Ok(()) => return Ok(path),
                Err(Error::InvalidVideo) => last = Error::InvalidVideo,
                Err(err) => return Err(err),
            },
        }
    }
    Err(last)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn accepts_share_text_and_video_links() {
        let short = share_url("复制 https://v.douyin.com/abc/ 打开抖音").unwrap();
        assert_eq!(
            video_id(&short, r#"{"itemId":"42"}"#).as_deref(),
            Some("42")
        );
        let long = share_url("https://www.douyin.com/video/123?x=1").unwrap();
        assert_eq!(video_id(&long, "").as_deref(), Some("123"));
        assert!(share_url("https://notdouyin.com/video/123").is_err());
    }

    #[test]
    fn extracts_router_data_in_both_formats() {
        let data = r#"{"loaderData":{"video_(id)/page":{"videoInfoRes":{"item_list":[{"video":{"play_addr":{"url_list":["https://bad.example/a","https://v.douyinvod.com/a"]}}}]}}}}"#;
        for prefix in [
            "<script id=\"_ROUTER_DATA\">",
            "<script>window._ROUTER_DATA = ",
        ] {
            let urls = playback(&format!("{prefix}{data};</script>"));
            assert_eq!(urls, [Url::parse("https://v.douyinvod.com/a").unwrap()]);
        }
    }

    #[test]
    fn decodes_escaped_play_addr() {
        let urls = playback(r#"playAddr: [{"src":"https:\u002F\u002Fv.douyinvod.com/a"}]"#);
        assert_eq!(urls[0].as_str(), "https://v.douyinvod.com/a");
    }

    #[test]
    fn rejects_html_and_preserves_existing_files() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("video.mp4");
        assert!(save(&b"<html>error</html>"[..], &path).is_err());
        assert!(!path.exists());
        let bytes = b"\0\0\0\x14ftypisom12345678";
        save(&bytes[..], &path).unwrap();
        assert!(save(&b"\0\0\0\x14ftypisom87654321"[..], &path).is_err());
        assert_eq!(std::fs::read(path).unwrap(), bytes);
    }
}
