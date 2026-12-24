use super::*;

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
