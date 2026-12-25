use rh_cli::api::Client;
use serde_json::json;

async fn server(fail: bool) -> String {
    let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
    let origin = format!("http://{}", listener.local_addr().unwrap());
    tokio::spawn(rh_mock::serve(listener, fail));
    origin
}

#[tokio::test]
async fn app_upload_and_workflow_have_independent_tasks() {
    let origin = server(false).await;
    let other = server(false).await;
    tokio::task::spawn_blocking(move || {
        let client = Client::new_with_origin("test-key", false, &origin).unwrap();
        assert!(
            client
                .download_workflow_output(&format!("{other}/sample.mp4"))
                .is_err()
        );
        let video = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/sample.mp4");
        let upload = client.upload(&video).unwrap();
        let nodes = json!([{"nodeId":"275", "fieldName":"video", "fieldValue":upload["fileName"]}]);
        let app = client
            .submit_app(2079168949203304450, nodes.as_array().unwrap().clone())
            .unwrap();
        let workflow = client.submit_workflow("demo", nodes).unwrap();
        assert_ne!(app, workflow);
        for id in [&app, &workflow] {
            assert_eq!(client.task_status(id).unwrap()["status"], "RUNNING");
        }
        let result = client.task_status(&app).unwrap();
        assert_eq!(result["status"], "SUCCESS");
        assert_eq!(client.task_status(&app).unwrap(), result);
        let files = client.workflow_outputs(&workflow).unwrap();
        assert_eq!(files["data"][0]["fileUrl"], format!("{origin}/sample.mp4"));
        #[cfg(debug_assertions)]
        {
            use std::io::Read;
            let mut bytes = Vec::new();
            client
                .download_workflow_output(files["data"][0]["fileUrl"].as_str().unwrap())
                .unwrap()
                .read_to_end(&mut bytes)
                .unwrap();
            assert_eq!(bytes, std::fs::read(video).unwrap());
        }
    })
    .await
    .unwrap();
}

#[tokio::test]
async fn failed_and_unknown_tasks_never_produce_a_result() {
    let origin = server(true).await;
    tokio::task::spawn_blocking(move || {
        let client = Client::new_with_origin("test-key", false, &origin).unwrap();
        let id = client
            .submit_async(
                "/openapi/v2/rhart-image-n-pro/text-to-image",
                &json!({"prompt":"test"}),
            )
            .unwrap();
        assert_eq!(client.task_status(&id).unwrap()["status"], "RUNNING");
        for task in [&id[..], "unknown"] {
            let result = client.task_status(task).unwrap();
            assert_eq!(result["status"], "FAILED");
            assert!(result["results"].is_null());
            assert_eq!(
                client.workflow_outputs(task).unwrap_err().code,
                "TASK_FAILED"
            );
        }
    })
    .await
    .unwrap();
}
