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
