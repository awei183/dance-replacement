use super::*;
use clap::CommandFactory;
use rh_cli::registry::{App, Execution, ExecutionStatus};
use std::io::{self, Write};

struct ClosedPipe;

impl Write for ClosedPipe {
    fn write(&mut self, _buffer: &[u8]) -> io::Result<usize> {
        Err(io::ErrorKind::BrokenPipe.into())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

#[test]
fn cli_exposes_all_upstream_command_groups() {
    let command = Cli::command();
    for name in ["check", "auth", "model", "image", "video", "app"] {
        assert!(command.find_subcommand(name).is_some(), "missing {name}");
    }
}

#[test]
fn globals_parse_before_or_after_a_subcommand() {
    let before = Cli::try_parse_from([
        "rh",
        "--json",
        "--api-key",
        "secret",
        "model",
        "list",
        "--type",
        "video",
    ])
    .unwrap();
    assert!(before.json);
    assert_eq!(before.api_key.as_deref(), Some("secret"));

    let after = Cli::try_parse_from(["rh", "app", "list", "--json"]).unwrap();
    assert!(after.json);
}

#[test]
fn registry_path_accepts_the_global_database_override() {
    let before = Cli::try_parse_from([
        "rh",
        "--database",
        "custom.sqlite3",
        "registry",
        "path",
        "--json",
    ])
    .unwrap();
    assert_eq!(before.database, Some(PathBuf::from("custom.sqlite3")));
    assert!(before.json);
    assert!(matches!(
        before.command,
        Command::Registry(registry_command::RegistryCommand::Path)
    ));

    let after =
        Cli::try_parse_from(["rh", "registry", "path", "--database", "custom.sqlite3"]).unwrap();
    assert_eq!(after.database, Some(PathBuf::from("custom.sqlite3")));
}

#[test]
fn registry_import_accepts_an_api_url_and_optional_local_metadata() {
    let parsed = Cli::try_parse_from([
        "rh",
        "registry",
        "import",
        "https://www.runninghub.cn/openapi/v2/run/ai-app/2079168949203304450",
        "--name",
        "动作替换",
        "--description",
        "本地描述",
        "--json",
    ])
    .unwrap();

    assert!(parsed.json);
    assert!(matches!(
        parsed.command,
        Command::Registry(registry_command::RegistryCommand::Import {
            ref url,
            name: Some(ref name),
            description: Some(ref description),
        }) if url.ends_with("/2079168949203304450")
            && name == "动作替换"
            && description == "本地描述"
    ));
}

#[test]
fn registry_lifecycle_commands_parse_app_selectors_and_concurrency_limits() {
    let refresh = Cli::try_parse_from(["rh", "registry", "refresh", "动作替换", "--json"]).unwrap();
    assert!(matches!(
        refresh.command,
        Command::Registry(registry_command::RegistryCommand::Refresh { ref app })
            if app == "动作替换"
    ));

    let delete = Cli::try_parse_from(["rh", "registry", "delete", "动作替换"]).unwrap();
    assert!(matches!(
        delete.command,
        Command::Registry(registry_command::RegistryCommand::Delete { ref app })
            if app == "动作替换"
    ));

    let restore = Cli::try_parse_from(["rh", "registry", "restore", "动作替换"]).unwrap();
    assert!(matches!(
        restore.command,
        Command::Registry(registry_command::RegistryCommand::Restore { ref app })
            if app == "动作替换"
    ));

    let limit = Cli::try_parse_from([
        "rh",
        "registry",
        "set-concurrency",
        "动作替换",
        "--max-concurrency",
        "3",
    ])
    .unwrap();
    assert!(matches!(
        limit.command,
        Command::Registry(registry_command::RegistryCommand::SetConcurrency {
            ref app,
            max_concurrency: 3
        }) if app == "动作替换"
    ));
    assert!(
        Cli::try_parse_from([
            "rh",
            "registry",
            "set-concurrency",
            "动作替换",
            "--max-concurrency",
            "0",
        ])
        .is_err()
    );
}

#[test]
fn registry_set_param_parses_required_flag_and_select_choices() {
    let parsed = Cli::try_parse_from([
        "rh",
        "registry",
        "set-param",
        "动作替换",
        "mode",
        "--required",
        "true",
        "--choice",
        "fast",
        "--choice",
        "slow",
        "--json",
    ])
    .unwrap();

    assert!(matches!(
        parsed.command,
        Command::Registry(registry_command::RegistryCommand::SetParam {
            ref app,
            ref name,
            required: Some(true),
            ref choice,
            clear_choices: false,
        }) if app == "动作替换" && name == "mode" && choice == &["fast", "slow"]
    ));
}

#[test]
fn task_status_updates_registered_execution_and_releases_concurrency_capacity() {
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let app = App::new("动作迁移", "123456789012");
    registry.upsert_app(&app).unwrap();
    let mut execution = Execution::new(&app.id, json!({}));
    execution.task_id = Some("task-42".into());
    execution.status = ExecutionStatus::Submitted;
    registry.upsert_execution(&execution).unwrap();

    sync_execution_status(&mut registry, "task-42", &json!({"status":"SUCCESS"})).unwrap();
    sync_execution_status(&mut registry, "task-42", &json!({"status":"RUNNING"})).unwrap();

    assert_eq!(
        registry.execution(&execution.id).unwrap().unwrap().status,
        ExecutionStatus::Succeeded
    );
    registry
        .reserve_execution(&Execution::new(&app.id, json!({})), None)
        .unwrap();
}

#[test]
fn failed_task_status_records_the_remote_error_and_releases_capacity() {
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let app = App::new("动作迁移", "123456789012");
    registry.upsert_app(&app).unwrap();
    let mut execution = Execution::new(&app.id, json!({}));
    execution.task_id = Some("task-43".into());
    execution.status = ExecutionStatus::Running;
    registry.upsert_execution(&execution).unwrap();

    sync_execution_status(
        &mut registry,
        "task-43",
        &json!({"status":"FAILED","errorMessage":"remote failed"}),
    )
    .unwrap();

    let failed = registry.execution(&execution.id).unwrap().unwrap();
    assert_eq!(failed.status, ExecutionStatus::Failed);
    assert_eq!(failed.error.as_deref(), Some("remote failed"));
    registry
        .reserve_execution(&Execution::new(&app.id, json!({})), None)
        .unwrap();
}

#[test]
fn display_writes_json_and_reports_broken_pipes_without_panicking() {
    let mut output = Vec::new();
    display(&json!({"status":"ready"}), true, &mut output).unwrap();
    assert_eq!(output, b"{\"status\":\"ready\"}\n");

    let error = display(&json!({"status":"ready"}), true, ClosedPipe).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
}
