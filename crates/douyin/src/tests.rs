use super::*;
use std::io::Cursor;

struct ChunkedReader {
    data: Cursor<Vec<u8>>,
    max_chunk: usize,
    reads: usize,
}

impl ChunkedReader {
    fn new(data: &[u8], max_chunk: usize) -> Self {
        Self {
            data: Cursor::new(data.to_vec()),
            max_chunk,
            reads: 0,
        }
    }
}

impl Read for ChunkedReader {
    fn read(&mut self, buffer: &mut [u8]) -> io::Result<usize> {
        self.reads += 1;
        let chunk_len = buffer.len().min(self.max_chunk);
        self.data.read(&mut buffer[..chunk_len])
    }
}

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
    let data = r#"{"loaderData":{"video_(id)/page":{"videoInfoRes":{"item_list":[{"video":{"download_addr":{"url_list":["https://v.douyinvod.com/download"]},"play_addr":{"url_list":["https://v.douyinvod.com/play"]}}}]}}}}"#;
    for prefix in [
        "<script id=\"_ROUTER_DATA\">",
        "<script>window._ROUTER_DATA = ",
    ] {
        let urls = playback(&format!("{prefix}{data};</script>"));
        assert_eq!(urls, [Url::parse("https://v.douyinvod.com/play").unwrap()]);
    }
}

#[test]
fn prefers_highest_bitrate_playback_format() {
    let data = r#"{"loaderData":{"page":{"videoInfoRes":{"item_list":[{"video":{"download_addr":{"url_list":["https://v.douyinvod.com/download"]},"bit_rate":[{"bit_rate":500000,"play_addr":{"url_list":["https://v.douyinvod.com/low"]}},{"bit_rate":1500000,"play_addr":{"url_list":["https://v.douyinvod.com/high"]}}]}}]}}}}"#;

    let urls = playback(&format!("<script id=\"_ROUTER_DATA\">{data}</script>"));

    assert_eq!(urls[0], Url::parse("https://v.douyinvod.com/high").unwrap());
}

#[test]
fn falls_back_to_play_addr_when_clean_source_is_missing() {
    let data = r#"{"loaderData":{"page":{"videoInfoRes":{"item_list":[{"video":{"play_addr":{"url_list":["https://v.douyinvod.com/watermarked"]}}}]}}}}"#;

    assert_eq!(
        playback(&format!("<script id=\"_ROUTER_DATA\">{data}</script>")),
        [Url::parse("https://v.douyinvod.com/watermarked").unwrap()]
    );
}

#[test]
fn decodes_escaped_play_addr() {
    let urls = playback(
        r#"playAddr: [{"src":"https:\u002F\u002Faweme.snssdk.com\u002Faweme\u002Fv1\u002Fplaywm\u002F?video_id=42"}]"#,
    );
    assert_eq!(
        urls[0].as_str(),
        "https://aweme.snssdk.com/aweme/v1/play/?video_id=42"
    );
}

#[test]
fn tries_high_quality_ratio_before_original_url() {
    let urls =
        media_urls("https://aweme.snssdk.com/aweme/v1/playwm/?video_id=42&ratio=720p&line=0")
            .unwrap();

    assert_eq!(urls.len(), 4);
    assert_eq!(
        urls[0].as_str(),
        "https://aweme.snssdk.com/aweme/v1/play/?video_id=42&ratio=4k&line=0"
    );
    assert_eq!(
        urls[1].as_str(),
        "https://aweme.snssdk.com/aweme/v1/play/?video_id=42&ratio=2k&line=0"
    );
    assert_eq!(
        urls[2].as_str(),
        "https://aweme.snssdk.com/aweme/v1/play/?video_id=42&ratio=1080p&line=0"
    );
    assert_eq!(
        urls[3].as_str(),
        "https://aweme.snssdk.com/aweme/v1/play/?video_id=42&ratio=720p&line=0"
    );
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

#[test]
fn default_output_uses_douyin_directory_and_uuid_filename() {
    let (path, metadata) = default_output();

    assert_eq!(
        path.parent().unwrap().parent().unwrap(),
        Path::new("downloads/douyin")
    );
    assert_eq!(
        path.file_name().and_then(|name| name.to_str()),
        Some("video.mp4")
    );
    assert_eq!(
        metadata.file_name().and_then(|name| name.to_str()),
        Some("meta.json")
    );
    let name = path
        .parent()
        .unwrap()
        .file_name()
        .unwrap()
        .to_str()
        .unwrap();
    assert!(Uuid::parse_str(name).is_ok());
}

#[test]
fn mp4_header_handles_partial_reads() {
    let mut source = ChunkedReader::new(b"\0\0\0\x14ftypisombody", 3);

    let header = mp4_header(&mut source).unwrap();

    assert_eq!(&header, b"\0\0\0\x14ftypisom");
    assert_eq!(source.reads, 4);
}

#[test]
fn mp4_header_rejects_truncated_input() {
    let mut source = Cursor::new(b"\0\0\0\x14ftyp".to_vec());

    let error = mp4_header(&mut source).unwrap_err();

    assert!(matches!(error, Error::InvalidVideo));
}

#[test]
fn video_stream_yields_prefetched_header_then_reads_body_incrementally() {
    let mut stream = VideoStream {
        response: ChunkedReader::new(b"body-data", 4),
        header: *b"\0\0\0\x14ftypisom",
        header_offset: 0,
        video_id: "123456".to_owned(),
        metadata: Value::Null,
    };
    let mut output = Vec::new();
    let mut chunk = [0; 5];

    assert_eq!(stream.video_id(), "123456");
    assert_eq!(stream.read(&mut chunk).unwrap(), 5);
    output.extend_from_slice(&chunk);
    assert_eq!(stream.response.reads, 0);

    assert_eq!(stream.read(&mut chunk).unwrap(), 5);
    output.extend_from_slice(&chunk);
    assert_eq!(stream.response.reads, 0);

    let bytes = stream.read(&mut chunk).unwrap();
    assert_eq!(bytes, 2);
    output.extend_from_slice(&chunk[..bytes]);
    assert_eq!(stream.response.reads, 0);

    let bytes = stream.read(&mut chunk).unwrap();
    assert_eq!(bytes, 4);
    output.extend_from_slice(&chunk[..bytes]);
    assert_eq!(stream.response.reads, 1);

    stream.read_to_end(&mut output).unwrap();
    assert_eq!(output, b"\0\0\0\x14ftypisombody-data");
}

#[test]
fn persist_download_saves_metadata_in_default_directory() {
    let root = tempfile::tempdir().unwrap();
    let bytes = b"\0\0\0\x14ftypisom12345678";
    let metadata = serde_json::json!({"aweme_id": "123", "desc": "舞蹈"});

    let downloaded = persist_download(&bytes[..], "123", &metadata, None, root.path()).unwrap();

    let directory_id = downloaded.directory_id.as_deref().unwrap();
    assert!(Uuid::parse_str(directory_id).is_ok());
    assert_eq!(downloaded.video_id, "123");
    assert_eq!(downloaded.size_bytes, bytes.len() as u64);
    assert_eq!(
        downloaded.video_path,
        root.path().join(directory_id).join("video.mp4")
    );
    let metadata_path = downloaded.metadata_path.unwrap();
    assert_eq!(
        metadata_path,
        root.path().join(directory_id).join("meta.json")
    );
    assert_eq!(std::fs::read(&downloaded.video_path).unwrap(), bytes);
    let saved_meta: Value =
        serde_json::from_slice(&std::fs::read(&metadata_path).unwrap()).unwrap();
    assert_eq!(saved_meta, metadata);
}

#[test]
fn persist_download_writes_explicit_output_without_metadata_and_protects_existing() {
    let dir = tempfile::tempdir().unwrap();
    let root = dir.path().join("downloads");
    let output = dir.path().join("out.mp4");
    let bytes = b"\0\0\0\x14ftypisom12345678";
    let metadata = serde_json::json!({"aweme_id": "456"});

    let downloaded = persist_download(&bytes[..], "456", &metadata, Some(&output), &root).unwrap();

    assert!(downloaded.directory_id.is_none());
    assert!(downloaded.metadata_path.is_none());
    assert_eq!(downloaded.video_id, "456");
    assert_eq!(downloaded.video_path, output);
    assert_eq!(downloaded.size_bytes, bytes.len() as u64);
    assert_eq!(downloaded.metadata, metadata);
    assert_eq!(std::fs::read(&output).unwrap(), bytes);
    assert!(!root.exists());
    assert!(
        persist_download(
            &b"\0\0\0\x14ftypisom87654321"[..],
            "456",
            &metadata,
            Some(&output),
            &root,
        )
        .is_err()
    );
    assert_eq!(std::fs::read(&output).unwrap(), bytes);
}
