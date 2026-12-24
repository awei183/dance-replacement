use super::*;
use clap::Parser;

#[derive(Parser)]
struct Cli {
    #[command(subcommand)]
    command: App,
}

#[test]
fn parse_webapp_id_from_url() {
    assert_eq!(
        parse_webapp_id("https://www.runninghub.cn/ai-detail/1877265245566922800").unwrap(),
        "1877265245566922800"
    );
}

#[test]
fn webapp_id_uses_first_long_digit_run_without_losing_zeroes() {
    assert_eq!(
        parse_webapp_id("v2/000123456789?id=987654321012").unwrap(),
        "000123456789"
    );
    assert_eq!(
        parse_webapp_id("12345678901-2").unwrap_err().code,
        "INVALID_WEBAPP_ID"
    );
}

#[test]
fn invoke_example_requires_run_path_but_allows_short_ids() {
    assert_eq!(
        extract_webapp_id_from_invoke("/run/ai-app/x /run/ai-app/42?x=1"),
        Some("42")
    );
    assert_eq!(
        extract_webapp_id_from_invoke("/ai-detail/123456789012"),
        None
    );
}

#[test]
fn parse_node_arg_with_spaces() {
    assert_eq!(
        parse_node_arg("52:prompt=a girl dancing").unwrap(),
        ("52", "prompt", "a girl dancing")
    );
}

#[test]
fn node_value_preserves_delimiters_and_empty_strings() {
    assert_eq!(
        parse_node_arg("1:text=https://a?x=a=b").unwrap(),
        ("1", "text", "https://a?x=a=b")
    );
    assert_eq!(parse_node_arg("1:text=").unwrap(), ("1", "text", ""));
    for arg in ["1=x", "1:text", "1=x:y"] {
        assert_eq!(parse_node_arg(arg).unwrap_err().code, "INVALID_NODE_ARG");
    }
}

#[test]
fn list_defaults_and_hot_window_match_upstream() {
    let App::List {
        sort,
        size,
        page,
        days,
    } = Cli::parse_from(["app", "list"]).command
    else {
        panic!()
    };
    assert_eq!(days, 7);
    assert_eq!(
        list_body(&sort, size, page, days),
        json!({"current":1,"size":10,"sort":"RECOMMEND"})
    );
    let App::List {
        sort,
        size,
        page,
        days,
    } = Cli::parse_from([
        "app", "list", "--sort", "HOTTEST", "--size", "80", "--page", "2", "--days", "3",
    ])
    .command
    else {
        panic!()
    };
    assert_eq!(
        list_body(&sort, size, page, days),
        json!({"current":2,"size":50,"sort":"HOTTEST","days":3})
    );
    assert!(list_body("HOTTEST", 10, 1, 0).get("days").is_none());
}

#[test]
fn list_projects_records_and_converts_page_numbers() {
    let response = json!({"code":0,"data":{
        "current":"3", "size":"12", "pages":5, "total":"60", "hasNext":true,
        "records":[{"invokeExample":"POST /run/ai-app/321", "title":"标题", "description":"内容", "cover":"url", "extra":1}, {}]
    }});
    assert_eq!(
        list_result(response, "NEWEST", 10, 1).unwrap(),
        json!({
            "sort":"NEWEST", "page":3, "size":12, "pages":5, "total":60, "hasNext":true,
            "apps":[{"webappId":"321","title":"标题","description":"内容","cover":"url"},
                    {"webappId":null,"title":"","description":"","cover":""}]
        })
    );
    assert_eq!(
        list_result(json!({"code":0}), "HOTTEST", 60, 2).unwrap(),
        json!({
            "sort":"HOTTEST", "page":2, "size":60, "pages":0, "total":0, "hasNext":false, "apps":[]
        })
    );
}

#[test]
fn info_and_run_require_webapp_and_run_accepts_repeated_options() {
    for cmd in ["info", "run"] {
        assert!(Cli::try_parse_from(["app", cmd]).is_err());
    }
    let App::Run {
        node,
        file,
        instance_type,
        output,
        ..
    } = Cli::parse_from([
        "app",
        "run",
        "123456789012",
        "--node",
        "1:x=a",
        "--file",
        "1:y=b",
        "--node",
        "1:x=c",
        "--file",
        "2:y=d",
        "--instance-type",
        "plus",
        "-o",
        "out",
    ])
    .command
    else {
        panic!()
    };
    assert_eq!(node, ["1:x=a", "1:x=c"]);
    assert_eq!(file, ["1:y=b", "2:y=d"]);
    assert_eq!(instance_type, "plus");
    assert_eq!(output.as_deref(), Some("out"));
    let App::Run {
        node,
        file,
        instance_type,
        output,
        ..
    } = Cli::parse_from(["app", "run", "123456789012"]).command
    else {
        panic!()
    };
    assert!(node.is_empty() && file.is_empty() && output.is_none());
    assert_eq!(instance_type, "default");
}

#[test]
fn run_accepts_a_positive_per_invocation_concurrency_override() {
    let App::Run {
        max_concurrency, ..
    } = Cli::parse_from(["app", "run", "123456789012", "--max-concurrency", "2"]).command
    else {
        panic!()
    };

    assert_eq!(max_concurrency, Some(2));
    assert!(
        Cli::try_parse_from(["app", "run", "123456789012", "--max-concurrency", "0",]).is_err()
    );
}

#[test]
fn legacy_app_run_keeps_accepting_remote_ids_and_application_urls() {
    for webapp in [
        "2079168949203304450",
        "https://www.runninghub.cn/ai-detail/2079168949203304450",
        "https://www.runninghub.cn/openapi/v2/run/ai-app/2079168949203304450",
    ] {
        let App::Run { webapp: parsed, .. } =
            Cli::parse_from(["app", "run", webapp, "--node", "1:text=dance"]).command
        else {
            panic!()
        };
        assert_eq!(parsed, webapp);
        assert_eq!(parse_webapp_id(&parsed).unwrap(), "2079168949203304450");
    }
}

#[test]
fn only_definitive_errors_release_a_registered_concurrency_slot() {
    for code in ["API_ERROR", "TASK_TIMEOUT"] {
        assert!(!execution_error_is_definitive(&Error::new(
            code,
            "uncertain"
        )));
    }
    for code in [
        "SUBMIT_FAILED",
        "TASK_FAILED",
        "DOWNLOAD_FAILED",
        "INSUFFICIENT_BALANCE",
    ] {
        assert!(execution_error_is_definitive(&Error::new(code, "finished")));
    }
}

#[test]
fn submitted_response_records_the_task_id_before_waiting_for_results() {
    let workspace = tempfile::tempdir().unwrap();
    let mut registry =
        rh_cli::registry::Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let app = rh_cli::registry::App::new("动作迁移", "123456789012");
    registry.upsert_app(&app).unwrap();
    let mut execution = Some(rh_cli::registry::Execution::new(&app.id, json!({})));

    record_submitted_task(
        &mut registry,
        &mut execution,
        &json!({"code":0,"data":{"taskId":42}}),
    )
    .unwrap();

    let stored = registry
        .execution(&execution.as_ref().unwrap().id)
        .unwrap()
        .unwrap();
    assert_eq!(stored.task_id.as_deref(), Some("42"));
    assert_eq!(stored.status, "running");
}

#[test]
fn upsert_preserves_metadata_and_updates_only_first_matching_pair() {
    let mut nodes = node_list(json!({"code":0,"data":{"nodeInfoList":[
        {"nodeId":52,"fieldName":"prompt","fieldType":"STRING","fieldValue":"old"},
        {"nodeId":"52","fieldName":"prompt","fieldValue":"second"}
    ]}}))
    .unwrap();
    apply_modifications(
        &mut nodes,
        &[
            "52:prompt=a".into(),
            "52:prompt=b".into(),
            "52:seed=123".into(),
        ],
        &[],
        |_| panic!(),
    )
    .unwrap();
    assert_eq!(
        Value::Array(nodes),
        json!([
            {"nodeId":52,"fieldName":"prompt","fieldType":"STRING","fieldValue":"b"},
            {"nodeId":"52","fieldName":"prompt","fieldValue":"second"},
            {"nodeId":"52","fieldName":"seed","fieldValue":"123"}
        ])
    );
}

#[test]
fn file_overrides_literal_and_requires_uploaded_name() {
    let temp = tempfile::NamedTempFile::new().unwrap();
    let files = [format!("1:image={}", temp.path().display())];
    let mut nodes = Vec::new();
    apply_modifications(&mut nodes, &["1:image=old".into()], &files, |path| {
        assert_eq!(path, temp.path());
        Ok(json!({"fileName":"remote.png"}))
    })
    .unwrap();
    assert_eq!(
        Value::Array(nodes),
        json!([{"nodeId":"1","fieldName":"image","fieldValue":"remote.png"}])
    );
    let err = apply_modifications(&mut vec![], &[], &files, |_| Ok(json!({}))).unwrap_err();
    assert_eq!(err.code, "UPLOAD_FAILED");
    temp.close().unwrap();
    let err = apply_modifications(&mut vec![], &[], &files, |_| panic!()).unwrap_err();
    assert_eq!(err.code, "FILE_NOT_FOUND");
}

#[test]
fn missing_or_empty_node_lists_are_rejected() {
    for data in [json!({}), json!({"nodeInfoList":[]}), Value::Null] {
        assert_eq!(
            node_list(json!({"code":0,"data":data})).unwrap_err().code,
            "NO_NODES"
        );
    }
}

#[test]
fn submit_uses_integer_id_and_omits_default_instance() {
    for instance in ["", "default"] {
        assert_eq!(
            submit_body(
                "key",
                1877265245566922800,
                vec![json!({"nodeId":"1"})],
                instance
            ),
            json!({"apiKey":"key","webappId":1877265245566922800_u64,"nodeInfoList":[{"nodeId":"1"}]})
        );
    }
    assert_eq!(
        submit_body("key", 1, vec![], "plus")["instanceType"],
        "plus"
    );
}

#[test]
fn api_failures_keep_server_message_and_detail() {
    let response = json!({"code":1,"msg":"failed"});
    for (err, code) in [
        (
            list_result(response.clone(), "NEWEST", 1, 1).unwrap_err(),
            "LIST_FAILED",
        ),
        (node_list(response.clone()).unwrap_err(), "APP_INFO_FAILED"),
        (check_submit(&response).unwrap_err(), "SUBMIT_FAILED"),
    ] {
        assert_eq!(err.code, code);
        assert_eq!(err.message, "failed");
        assert_eq!(err.detail, response);
    }
}

#[test]
fn submit_checks_task_id_before_node_errors() {
    let mut response = json!({"code":0,"data":{"promptTips":"bad node_errors"}});
    let err = check_submit(&response).unwrap_err();
    assert_eq!(err.code, "SUBMIT_FAILED");
    assert_eq!(err.detail, response);
    response["data"]["taskId"] = json!(123);
    let err = check_submit(&response).unwrap_err();
    assert_eq!(err.code, "NODE_ERRORS");
    assert_eq!(err.detail, "bad node_errors");
    response["data"]["promptTips"] = json!({"node_errors":{}});
    assert!(check_submit(&response).is_ok());
}
