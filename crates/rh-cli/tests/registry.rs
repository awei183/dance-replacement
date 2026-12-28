use rh_cli::registry::{App, AppParameter, Execution, ExecutionStatus, ParameterType, Registry};
use serde_json::json;
use std::{
    path::PathBuf,
    process::Command,
    sync::{Arc, Barrier},
};

#[test]
fn opening_registry_creates_parent_directory_and_wal_database() {
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().join(".rh/rh.sqlite3");

    let registry = Registry::open(&path).unwrap();

    assert_eq!(registry.path(), path);
    assert!(path.is_file());
    let connection = rusqlite::Connection::open(&path).unwrap();
    let journal_mode: String = connection
        .query_row("PRAGMA journal_mode", [], |row| row.get(0))
        .unwrap();
    assert_eq!(journal_mode, "wal");
}

#[test]
fn fresh_registry_applies_each_numbered_migration_once() {
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().join("rh.sqlite3");

    drop(Registry::open(&path).unwrap());
    drop(Registry::open(&path).unwrap());

    let connection = rusqlite::Connection::open(&path).unwrap();
    let mut statement = connection
        .prepare("SELECT version FROM schema_migrations ORDER BY version")
        .unwrap();
    let versions = statement
        .query_map([], |row| row.get::<_, i64>(0))
        .unwrap()
        .collect::<std::result::Result<Vec<_>, _>>()
        .unwrap();
    assert_eq!(versions, [1, 2, 3]);
}

#[test]
fn app_and_parameters_round_trip_together() {
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().join("rh.sqlite3");
    let mut registry = Registry::open(&path).unwrap();
    let mut app = App::new("动作迁移", "1877265245566922800");
    app.parameters.push(AppParameter {
        name: "video".into(),
        node_id: "275".into(),
        field_name: "video".into(),
        parameter_type: ParameterType::File,
        media_kind: Some(rh_cli::registry::MediaKind::Video),
        required: true,
        default_value: None,
        remote_default: None,
        description: "待替换的视频".into(),
        allowed_values: vec![],
        active: true,
    });

    registry.upsert_app(&app).unwrap();

    assert_eq!(registry.app(&app.id).unwrap(), Some(app));
}

#[test]
fn registered_apps_can_be_selected_by_uuid_name_or_remote_id() {
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let app = App::new("动作替换", "2079168949203304450");
    registry.upsert_app(&app).unwrap();

    for selector in [app.id.as_str(), app.name.as_str(), app.remote_id.as_str()] {
        assert_eq!(registry.find_app(selector).unwrap(), app);
    }
    assert_eq!(
        registry.find_app("missing").unwrap_err().code,
        "APP_NOT_FOUND"
    );
}

#[test]
fn configuring_required_and_select_parameters_enables_local_validation() {
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let mut app = App::new("动作替换", "remote-app");
    app.parameters.push(AppParameter {
        name: "mode".into(),
        node_id: "305".into(),
        field_name: "mode".into(),
        parameter_type: ParameterType::Select,
        media_kind: None,
        required: false,
        default_value: None,
        remote_default: None,
        description: "模式".into(),
        allowed_values: vec![],
        active: true,
    });
    registry.upsert_app(&app).unwrap();

    let configured = registry
        .configure_parameter(
            &app.id,
            "mode",
            Some(true),
            Some(vec![json!("fast"), json!("slow")]),
        )
        .unwrap();

    assert!(configured.parameters[0].required);
    assert_eq!(
        configured.parameters[0].allowed_values,
        [json!("fast"), json!("slow")]
    );
    assert_eq!(
        configured.resolve_parameters(&[]).unwrap_err().code,
        "MISSING_PARAMETER"
    );
    assert_eq!(
        configured
            .resolve_parameters(&[("mode".into(), json!("invalid"))])
            .unwrap_err()
            .code,
        "INVALID_PARAMETER"
    );
    assert_eq!(
        configured
            .resolve_parameters(&[("mode".into(), json!("fast"))])
            .unwrap()[0]
            .value,
        json!("fast")
    );
}

#[test]
fn inactive_parameters_are_ignored_by_defaults_and_rejected_as_overrides() {
    let workspace = tempfile::tempdir().unwrap();
    let _registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let mut app = App::new("动作迁移", "remote-app");
    app.parameters.push(AppParameter {
        name: "video".into(),
        node_id: "275".into(),
        field_name: "video".into(),
        parameter_type: ParameterType::String,
        media_kind: None,
        required: true,
        default_value: Some(json!("removed.mp4")),
        remote_default: None,
        description: "已从远端删除".into(),
        allowed_values: vec![],
        active: false,
    });

    assert!(app.resolve_parameters(&[]).unwrap().is_empty());
    assert_eq!(
        app.resolve_parameters(&[("video".into(), json!("override.mp4"))])
            .unwrap_err()
            .code,
        "INACTIVE_PARAMETER"
    );
}

#[test]
fn remote_file_defaults_are_preserved_while_local_overrides_must_exist() {
    let workspace = tempfile::tempdir().unwrap();
    let local = workspace.path().join("dance.mp4");
    std::fs::write(&local, b"video").unwrap();
    let mut app = App::new("动作迁移", "remote-app");
    app.parameters.push(AppParameter {
        name: "video".into(),
        node_id: "275".into(),
        field_name: "video".into(),
        parameter_type: ParameterType::File,
        media_kind: Some(rh_cli::registry::MediaKind::Video),
        required: true,
        default_value: None,
        remote_default: Some(json!("old.mp4")),
        description: "待替换视频".into(),
        allowed_values: vec![],
        active: true,
    });

    let default = &app.resolve_parameters(&[]).unwrap()[0];
    assert_eq!(default.value, json!("old.mp4"));
    assert_eq!(
        default.source,
        rh_cli::registry::ParameterValueSource::RemoteDefault
    );

    let override_value = json!(local.to_str().unwrap());
    let resolved = &app
        .resolve_parameters(&[("video".into(), override_value.clone())])
        .unwrap()[0];
    assert_eq!(resolved.value, override_value);
    assert_eq!(
        resolved.source,
        rh_cli::registry::ParameterValueSource::Override
    );

    assert_eq!(
        app.resolve_parameters(&[("video".into(), json!("missing.mp4"))])
            .unwrap_err()
            .code,
        "FILE_NOT_FOUND"
    );
}

#[test]
fn application_defaults_outrank_remote_defaults_and_can_fall_back_after_removal() {
    let workspace = tempfile::tempdir().unwrap();
    let local = workspace.path().join("dance.mp4");
    std::fs::write(&local, b"video").unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let mut app = App::new("动作迁移", "remote-app");
    app.parameters.push(AppParameter {
        name: "video".into(),
        node_id: "275".into(),
        field_name: "video".into(),
        parameter_type: ParameterType::File,
        media_kind: Some(rh_cli::registry::MediaKind::Video),
        required: true,
        default_value: None,
        remote_default: Some(json!("old.mp4")),
        description: String::new(),
        allowed_values: vec![],
        active: true,
    });
    registry.upsert_app(&app).unwrap();

    registry
        .set_defaults(&app.id, &[("video".into(), json!(local.to_str().unwrap()))])
        .unwrap();
    let configured = registry.app(&app.id).unwrap().unwrap();
    let resolved = configured.resolve_parameters(&[]).unwrap();
    assert_eq!(resolved[0].value, json!(local.to_str().unwrap()));
    assert_eq!(
        resolved[0].source,
        rh_cli::registry::ParameterValueSource::ApplicationDefault
    );

    std::fs::remove_file(&local).unwrap();
    assert_eq!(
        configured.resolve_parameters(&[]).unwrap_err().code,
        "FILE_NOT_FOUND"
    );

    registry
        .set_defaults(&app.id, &[("video".into(), serde_json::Value::Null)])
        .unwrap();
    let cleared = registry.app(&app.id).unwrap().unwrap();
    let resolved = cleared.resolve_parameters(&[]).unwrap();
    assert_eq!(resolved[0].value, json!("old.mp4"));
    assert_eq!(
        resolved[0].source,
        rh_cli::registry::ParameterValueSource::RemoteDefault
    );
}

#[test]
fn importing_the_same_remote_app_updates_it_without_changing_the_local_id() {
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let mut first = App::new("动作迁移", "2079168949203304450");
    first.source_url = "https://www.runninghub.cn/ai-detail/2079168949203304450".into();
    first.description = "旧描述".into();
    let (imported, created) = registry.import_app(first).unwrap();

    let mut replacement = App::new("动作替换", "2079168949203304450");
    replacement.source_url =
        "https://www.runninghub.cn/openapi/v2/run/ai-app/2079168949203304450".into();
    replacement.description = "新描述".into();
    let (updated, created_again) = registry.import_app(replacement).unwrap();

    assert!(created);
    assert!(!created_again);
    assert_eq!(updated.id, imported.id);
    assert_eq!(updated.name, "动作替换");
    assert_eq!(updated.description, "新描述");
    assert_eq!(registry.list_apps().unwrap().len(), 1);
}

#[test]
fn failed_app_update_rolls_back_the_app_and_all_parameters() {
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let mut app = App::new("动作迁移", "remote-app");
    app.parameters.push(AppParameter {
        name: "video".into(),
        node_id: "1".into(),
        field_name: "video".into(),
        parameter_type: ParameterType::File,
        media_kind: Some(rh_cli::registry::MediaKind::Video),
        required: true,
        default_value: None,
        remote_default: None,
        description: String::new(),
        allowed_values: vec![],
        active: true,
    });
    registry.upsert_app(&app).unwrap();

    let mut invalid_update = app.clone();
    invalid_update.description = "must roll back".into();
    invalid_update.parameters.push(app.parameters[0].clone());
    assert!(registry.upsert_app(&invalid_update).is_err());

    assert_eq!(registry.app(&app.id).unwrap(), Some(app));
}

#[test]
fn upgrading_a_version_one_database_preserves_app_data() {
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().join("rh.sqlite3");
    let app = App::new("动作迁移", "remote-app");
    {
        let mut registry = Registry::open(&path).unwrap();
        registry.upsert_app(&app).unwrap();
    }
    {
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection
            .execute_batch(
                "DROP TABLE execution_outputs;
                 DROP TABLE executions;
                 DELETE FROM schema_migrations WHERE version = 2;",
            )
            .unwrap();
    }

    let registry = Registry::open(&path).unwrap();

    assert_eq!(registry.app(&app.id).unwrap(), Some(app));
    let connection = rusqlite::Connection::open(&path).unwrap();
    let version: i64 = connection
        .query_row(
            "SELECT version FROM schema_migrations WHERE name = 'executions'",
            [],
            |row| row.get(0),
        )
        .unwrap();
    assert_eq!(version, 2);
}

#[test]
fn upgrading_a_version_two_database_separates_remote_and_local_file_defaults() {
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().join("rh.sqlite3");
    let local = workspace.path().join("local.png");
    std::fs::write(&local, b"image").unwrap();
    let mut app = App::new("动作迁移", "remote-app");
    app.parameters = vec![
        AppParameter {
            name: "video".into(),
            node_id: "275".into(),
            field_name: "video".into(),
            parameter_type: ParameterType::File,
            media_kind: Some(rh_cli::registry::MediaKind::Video),
            required: false,
            default_value: None,
            remote_default: Some(json!("old.mp4")),
            description: String::new(),
            allowed_values: vec![],
            active: true,
        },
        AppParameter {
            name: "image".into(),
            node_id: "299".into(),
            field_name: "image".into(),
            parameter_type: ParameterType::File,
            media_kind: Some(rh_cli::registry::MediaKind::Image),
            required: false,
            default_value: Some(json!(local.to_str().unwrap())),
            remote_default: None,
            description: String::new(),
            allowed_values: vec![],
            active: true,
        },
    ];
    Registry::open(&path).unwrap().upsert_app(&app).unwrap();
    {
        let connection = rusqlite::Connection::open(&path).unwrap();
        connection
            .execute_batch(
                r#"
                ALTER TABLE app_parameters RENAME TO app_parameters_v3;
                CREATE TABLE app_parameters (
                    app_id TEXT NOT NULL REFERENCES apps(id) ON DELETE CASCADE,
                    ordinal INTEGER NOT NULL CHECK (ordinal >= 0),
                    name TEXT NOT NULL COLLATE NOCASE CHECK (length(trim(name)) > 0),
                    node_id TEXT NOT NULL CHECK (length(trim(node_id)) > 0),
                    field_name TEXT NOT NULL CHECK (length(trim(field_name)) > 0),
                    parameter_type TEXT NOT NULL CHECK (
                        parameter_type IN ('file', 'string', 'integer', 'float', 'boolean', 'select')
                    ),
                    required INTEGER NOT NULL CHECK (required IN (0, 1)),
                    default_value TEXT CHECK (
                        default_value IS NULL OR json_valid(default_value)
                    ),
                    description TEXT NOT NULL DEFAULT '',
                    allowed_values TEXT NOT NULL DEFAULT '[]' CHECK (
                        json_valid(allowed_values) AND json_type(allowed_values) = 'array'
                    ),
                    active INTEGER NOT NULL DEFAULT 1 CHECK (active IN (0, 1)),
                    PRIMARY KEY (app_id, ordinal),
                    UNIQUE (app_id, name),
                    UNIQUE (app_id, node_id, field_name)
                );
                INSERT INTO app_parameters (
                    app_id, ordinal, name, node_id, field_name, parameter_type,
                    required, default_value, description, allowed_values, active
                )
                SELECT app_id, ordinal, name, node_id, field_name, parameter_type,
                       required,
                       CASE WHEN parameter_type = 'file'
                            THEN COALESCE(default_value, remote_default)
                            ELSE default_value
                       END,
                       description, allowed_values, active
                FROM app_parameters_v3;
                DROP TABLE app_parameters_v3;
                DELETE FROM schema_migrations WHERE version = 3;
                "#,
            )
            .unwrap();
    }

    let registry = Registry::open(&path).unwrap();
    let migrated = registry.app(&app.id).unwrap().unwrap();
    assert_eq!(
        migrated.parameters[0].media_kind,
        Some(rh_cli::registry::MediaKind::Video)
    );
    assert_eq!(migrated.parameters[0].default_value, None);
    assert_eq!(
        migrated.parameters[0].remote_default,
        Some(json!("old.mp4"))
    );
    assert_eq!(
        migrated.parameters[1].media_kind,
        Some(rh_cli::registry::MediaKind::Image)
    );
    assert_eq!(
        migrated.parameters[1].default_value,
        Some(json!(local.to_str().unwrap()))
    );
    assert_eq!(migrated.parameters[1].remote_default, None);
}

#[test]
fn execution_and_outputs_round_trip_together() {
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let app = App::new("动作迁移", "remote-app");
    registry.upsert_app(&app).unwrap();
    let mut execution = Execution::new(&app.id, json!({"video": "./dance.mp4"}));
    execution.task_id = Some("task-42".into());
    execution.status = ExecutionStatus::Succeeded;
    execution.cost = Some("1.25".into());
    execution.duration_ms = Some(5_200);
    execution.outputs = vec!["rh-output/dance/task-42/video.mp4".into()];

    registry.upsert_execution(&execution).unwrap();

    assert_eq!(registry.execution(&execution.id).unwrap(), Some(execution));
}

#[test]
fn execution_history_lists_an_apps_runs_newest_first() {
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let app = App::new("动作迁移", "remote-app");
    registry.upsert_app(&app).unwrap();
    let other = App::new("其他应用", "other-app");
    registry.upsert_app(&other).unwrap();

    let mut older = Execution::new(&app.id, json!({"video": "old.mp4"}));
    older.status = ExecutionStatus::Succeeded;
    let mut newest = Execution::new(&app.id, json!({"video": "new.mp4"}));
    newest.status = ExecutionStatus::Failed;
    let unrelated = Execution::new(&other.id, json!({}));
    registry.upsert_execution(&older).unwrap();
    registry.upsert_execution(&newest).unwrap();
    registry.upsert_execution(&unrelated).unwrap();

    let history = registry.list_executions(&app.id).unwrap();

    assert_eq!(history, vec![newest, older]);
}

#[test]
fn soft_deleting_and_restoring_an_app_preserves_configuration_and_history() {
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let mut app = App::new("动作迁移", "remote-app");
    app.parameters.push(AppParameter {
        name: "video".into(),
        node_id: "275".into(),
        field_name: "video".into(),
        parameter_type: ParameterType::File,
        media_kind: Some(rh_cli::registry::MediaKind::Video),
        required: false,
        default_value: Some(json!("dance.mp4")),
        remote_default: None,
        description: "待替换视频".into(),
        allowed_values: vec![],
        active: true,
    });
    registry.upsert_app(&app).unwrap();
    let execution = Execution::new(&app.id, json!({"video": "dance.mp4"}));
    registry.upsert_execution(&execution).unwrap();

    let deleted = registry.set_app_active(&app.id, false).unwrap();

    assert!(!deleted.active);
    assert_eq!(registry.app(&app.id).unwrap(), Some(deleted));
    assert_eq!(registry.list_executions(&app.id).unwrap(), vec![execution]);

    let restored = registry.set_app_active(&app.id, true).unwrap();
    assert!(restored.active);
    assert_eq!(restored.parameters, app.parameters);
}

#[test]
fn setting_app_max_concurrency_persists_value_and_rejects_zero() {
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let app = App::new("动作迁移", "remote-app");
    registry.upsert_app(&app).unwrap();

    let updated = registry.set_max_concurrency(&app.id, 3).unwrap();

    assert_eq!(updated.max_concurrency, 3);
    assert_eq!(registry.app(&app.id).unwrap().unwrap().max_concurrency, 3);
    assert_eq!(
        registry.set_max_concurrency(&app.id, 0).unwrap_err().code,
        "INVALID_CONCURRENCY"
    );
}

#[test]
fn execution_reservation_enforces_the_app_limit_and_allows_an_explicit_override() {
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let app = App::new("动作迁移", "remote-app");
    registry.upsert_app(&app).unwrap();
    let mut first = Execution::new(&app.id, json!({}));
    first.status = ExecutionStatus::Pending;
    registry.reserve_execution(&first, None).unwrap();
    let mut second = Execution::new(&app.id, json!({}));
    second.status = ExecutionStatus::Pending;

    assert_eq!(
        registry.reserve_execution(&second, None).unwrap_err().code,
        "CONCURRENCY_LIMIT"
    );
    assert_eq!(registry.execution(&second.id).unwrap(), None);

    registry.reserve_execution(&second, Some(2)).unwrap();
    first.status = ExecutionStatus::Succeeded;
    second.status = ExecutionStatus::Succeeded;
    registry.upsert_execution(&first).unwrap();
    registry.upsert_execution(&second).unwrap();
    let mut third = Execution::new(&app.id, json!({}));
    third.status = ExecutionStatus::Pending;
    registry.reserve_execution(&third, None).unwrap();
}

#[test]
fn inactive_apps_cannot_reserve_execution_capacity() {
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let app = App::new("动作迁移", "remote-app");
    registry.upsert_app(&app).unwrap();
    registry.set_app_active(&app.id, false).unwrap();
    let execution = Execution::new(&app.id, json!({}));

    assert_eq!(
        registry
            .reserve_execution(&execution, None)
            .unwrap_err()
            .code,
        "APP_INACTIVE"
    );
    assert_eq!(registry.execution(&execution.id).unwrap(), None);
}

#[test]
fn concurrent_reservations_cannot_exceed_the_app_limit() {
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().join("rh.sqlite3");
    let mut registry = Registry::open(&path).unwrap();
    let app = App::new("动作迁移", "remote-app");
    registry.upsert_app(&app).unwrap();
    drop(registry);
    let barrier = Arc::new(Barrier::new(3));
    let workers = (0..2)
        .map(|_| {
            let path = path.clone();
            let app_id = app.id.clone();
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                let mut registry = Registry::open(path).unwrap();
                let execution = Execution::new(app_id, json!({}));
                barrier.wait();
                registry.reserve_execution(&execution, None).is_ok()
            })
        })
        .collect::<Vec<_>>();
    barrier.wait();
    let successes = workers
        .into_iter()
        .map(|worker| worker.join().unwrap())
        .filter(|success| *success)
        .count();

    assert_eq!(successes, 1);
}

#[test]
fn execution_for_missing_app_is_rejected_by_foreign_key() {
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let execution = Execution::new("missing-app", json!({}));

    assert!(registry.upsert_execution(&execution).is_err());
    assert_eq!(registry.execution(&execution.id).unwrap(), None);
}

#[test]
fn failed_output_insert_rolls_back_the_execution_record() {
    let workspace = tempfile::tempdir().unwrap();
    let mut registry = Registry::open(workspace.path().join("rh.sqlite3")).unwrap();
    let app = App::new("动作迁移", "remote-app");
    registry.upsert_app(&app).unwrap();
    let mut execution = Execution::new(&app.id, json!({}));
    execution.outputs.push(String::new());

    assert!(registry.upsert_execution(&execution).is_err());
    assert_eq!(registry.execution(&execution.id).unwrap(), None);
}

#[test]
fn api_key_fields_are_rejected_before_anything_is_written() {
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().join("rh.sqlite3");
    let mut registry = Registry::open(&path).unwrap();
    let app = App::new("动作迁移", "remote-app");
    registry.upsert_app(&app).unwrap();
    let secret = "secret-that-must-never-reach-sqlite";
    let execution = Execution::new(
        &app.id,
        json!({"prompt": "dance", "nested": {"api_key": secret}}),
    );

    let error = registry.upsert_execution(&execution).unwrap_err();

    assert_eq!(error.code, "API_KEY_FORBIDDEN");
    assert_eq!(registry.execution(&execution.id).unwrap(), None);
    drop(registry);
    let mut database_files = Vec::new();
    for suffix in ["", "-wal", "-shm"] {
        let candidate = PathBuf::from(format!("{}{suffix}", path.display()));
        if candidate.is_file() {
            database_files.extend(std::fs::read(candidate).unwrap());
        }
    }
    assert!(
        !database_files
            .windows(secret.len())
            .any(|window| window == secret.as_bytes())
    );
}

#[test]
fn cli_rejects_the_active_api_key_as_a_persisted_parameter_value() {
    let workspace = tempfile::tempdir().unwrap();
    let database = workspace.path().join("rh.sqlite3");
    let secret = "cli-secret-value-that-must-not-enter-sqlite";
    let mut app = App::new("动作迁移", "remote-app");
    app.parameters.push(AppParameter {
        name: "prompt".into(),
        node_id: "10".into(),
        field_name: "prompt".into(),
        parameter_type: ParameterType::String,
        media_kind: None,
        required: false,
        default_value: None,
        remote_default: None,
        description: String::new(),
        allowed_values: vec![],
        active: true,
    });
    Registry::open(&database).unwrap().upsert_app(&app).unwrap();

    let output = Command::new(env!("CARGO_BIN_EXE_rh"))
        .args(["--database"])
        .arg(&database)
        .args([
            "--api-key",
            secret,
            "registry",
            "set-default",
            "动作迁移",
            "--param",
        ])
        .arg(format!("prompt={secret}"))
        .arg("--json")
        .output()
        .unwrap();

    assert!(!output.status.success());
    assert!(output.stdout.is_empty());
    let error: serde_json::Value = serde_json::from_slice(&output.stderr).unwrap();
    assert_eq!(error["error"], "API_KEY_FORBIDDEN");
    drop(app);
    for suffix in ["", "-wal", "-shm"] {
        let candidate = PathBuf::from(format!("{}{suffix}", database.display()));
        if candidate.is_file() {
            assert!(
                !std::fs::read(candidate)
                    .unwrap()
                    .windows(secret.len())
                    .any(|window| window == secret.as_bytes())
            );
        }
    }
}

#[test]
fn cli_reports_and_creates_the_default_database_without_storing_its_api_key() {
    let workspace = tempfile::tempdir().unwrap();
    let secret = "cli-secret-that-must-not-be-stored";
    let output = Command::new(env!("CARGO_BIN_EXE_rh"))
        .current_dir(workspace.path())
        .args(["--api-key", secret, "registry", "path", "--json"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let response: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    let expected = workspace
        .path()
        .canonicalize()
        .unwrap()
        .join(".rh/rh.sqlite3");
    assert_eq!(
        response["database_path"],
        expected.to_string_lossy().as_ref()
    );
    assert!(expected.is_file());
    for suffix in ["", "-wal", "-shm"] {
        let candidate = PathBuf::from(format!("{}{suffix}", expected.display()));
        if candidate.is_file() {
            assert!(
                !std::fs::read(candidate)
                    .unwrap()
                    .windows(secret.len())
                    .any(|window| window == secret.as_bytes())
            );
        }
    }
}

#[test]
fn existing_cli_commands_initialize_the_registry_without_changing_their_output() {
    let workspace = tempfile::tempdir().unwrap();
    let database = workspace.path().join(".rh/rh.sqlite3");
    let output = Command::new(env!("CARGO_BIN_EXE_rh"))
        .current_dir(workspace.path())
        .args(["model", "list", "--type", "image", "--json"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let response: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert!(response["endpoints"].is_array());
    assert!(database.is_file());
}

#[test]
fn cli_lists_registered_apps_and_shows_their_node_metadata() {
    let workspace = tempfile::tempdir().unwrap();
    let database = workspace.path().join("rh.sqlite3");
    let mut app = App::new("动作迁移", "2079168949203304450");
    app.source_url = "https://www.runninghub.cn/ai-detail/2079168949203304450".into();
    app.description = "把原视频中的人物替换成参考图人物".into();
    app.parameters.push(AppParameter {
        name: "video".into(),
        node_id: "275".into(),
        field_name: "video".into(),
        parameter_type: ParameterType::File,
        media_kind: Some(rh_cli::registry::MediaKind::Video),
        required: false,
        default_value: None,
        remote_default: Some(json!("old.mp4")),
        description: "待替换视频".into(),
        allowed_values: vec![],
        active: true,
    });
    Registry::open(&database).unwrap().upsert_app(&app).unwrap();

    let list = Command::new(env!("CARGO_BIN_EXE_rh"))
        .args(["--database"])
        .arg(&database)
        .args(["registry", "list", "--json"])
        .output()
        .unwrap();
    assert!(
        list.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&list.stderr)
    );
    let listed: serde_json::Value = serde_json::from_slice(&list.stdout).unwrap();
    assert_eq!(
        listed,
        json!([{
            "id": app.id,
            "name": "动作迁移",
            "remote_id": "2079168949203304450",
            "source_url": "https://www.runninghub.cn/ai-detail/2079168949203304450",
            "description": "把原视频中的人物替换成参考图人物",
            "active": true,
            "max_concurrency": 1,
            "node_count": 1
        }])
    );

    let show = Command::new(env!("CARGO_BIN_EXE_rh"))
        .args(["--database"])
        .arg(&database)
        .args(["registry", "show", "动作迁移", "--json"])
        .output()
        .unwrap();
    assert!(
        show.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&show.stderr)
    );
    let shown: serde_json::Value = serde_json::from_slice(&show.stdout).unwrap();
    assert_eq!(shown["id"], app.id);
    assert_eq!(shown["remote_id"], "2079168949203304450");
    assert_eq!(shown["parameters"][0]["node_id"], "275");
    assert_eq!(shown["parameters"][0]["field_name"], "video");
    assert_eq!(shown["parameters"][0]["parameter_type"], "file");
    assert_eq!(shown["parameters"][0]["media_kind"], "video");
    assert!(shown["parameters"][0]["default_value"].is_null());
    assert_eq!(shown["parameters"][0]["remote_default"], "old.mp4");
    assert_eq!(shown["parameters"][0]["description"], "待替换视频");
}

#[test]
fn cli_database_path_prefers_the_option_over_the_config_file() {
    let workspace = tempfile::tempdir().unwrap();
    let from_config = workspace.path().join("configured.sqlite3");
    let from_option = workspace.path().join("explicit.sqlite3");
    std::fs::write(
        workspace.path().join(".dance-replacement.toml"),
        "database_path = 'configured.sqlite3'\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rh"))
        .current_dir(workspace.path())
        .arg("--database")
        .arg(&from_option)
        .args(["registry", "path", "--json"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let response: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        PathBuf::from(response["database_path"].as_str().unwrap()),
        std::path::absolute(&from_option).unwrap()
    );
    assert!(from_option.is_file());
    assert!(!from_config.exists());
}

#[test]
fn cli_database_path_uses_the_config_file_instead_of_the_old_environment_override() {
    let workspace = tempfile::tempdir().unwrap();
    let from_config = workspace.path().join("configured.sqlite3");
    let from_environment = workspace.path().join("environment.sqlite3");
    std::fs::write(
        workspace.path().join(".dance-replacement.toml"),
        "database_path = 'configured.sqlite3'\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_rh"))
        .current_dir(workspace.path())
        .env("RH_DATABASE_PATH", &from_environment)
        .args(["registry", "path", "--json"])
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&output.stderr)
    );
    let response: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(
        PathBuf::from(response["database_path"].as_str().unwrap()),
        from_config.canonicalize().unwrap()
    );
    assert!(from_config.is_file());
    assert!(!from_environment.exists());
}

#[test]
fn cli_soft_deletes_and_restores_an_app_while_keeping_history() {
    let workspace = tempfile::tempdir().unwrap();
    let database = workspace.path().join("rh.sqlite3");
    let mut registry = Registry::open(&database).unwrap();
    let app = App::new("动作迁移", "remote-app");
    registry.upsert_app(&app).unwrap();
    let history = Execution::new(&app.id, json!({"video":"dance.mp4"}));
    registry.upsert_execution(&history).unwrap();

    let delete = Command::new(env!("CARGO_BIN_EXE_rh"))
        .args(["--database"])
        .arg(&database)
        .args(["registry", "delete", "动作迁移", "--json"])
        .output()
        .unwrap();
    assert!(
        delete.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&delete.stderr)
    );
    let deleted: serde_json::Value = serde_json::from_slice(&delete.stdout).unwrap();
    assert_eq!(deleted["active"], false);

    let history_output = Command::new(env!("CARGO_BIN_EXE_rh"))
        .args(["--database"])
        .arg(&database)
        .args(["registry", "history", "动作迁移", "--json"])
        .output()
        .unwrap();
    assert!(history_output.status.success());
    let stored_history: serde_json::Value = serde_json::from_slice(&history_output.stdout).unwrap();
    assert_eq!(stored_history.as_array().unwrap().len(), 1);
    assert_eq!(stored_history[0]["id"], history.id);

    let restore = Command::new(env!("CARGO_BIN_EXE_rh"))
        .args(["--database"])
        .arg(&database)
        .args(["registry", "restore", "动作迁移", "--json"])
        .output()
        .unwrap();
    assert!(restore.status.success());
    let restored: serde_json::Value = serde_json::from_slice(&restore.stdout).unwrap();
    assert_eq!(restored["active"], true);
}

#[test]
fn cli_sets_and_shows_an_apps_persisted_concurrency_limit() {
    let workspace = tempfile::tempdir().unwrap();
    let database = workspace.path().join("rh.sqlite3");
    let app = App::new("动作迁移", "remote-app");
    Registry::open(&database).unwrap().upsert_app(&app).unwrap();

    let update = Command::new(env!("CARGO_BIN_EXE_rh"))
        .args(["--database"])
        .arg(&database)
        .args([
            "registry",
            "set-concurrency",
            "动作迁移",
            "--max-concurrency",
            "3",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(
        update.status.success(),
        "stderr: {}",
        String::from_utf8_lossy(&update.stderr)
    );
    let updated: serde_json::Value = serde_json::from_slice(&update.stdout).unwrap();
    assert_eq!(updated["max_concurrency"], 3);
    assert_eq!(
        Registry::open(&database)
            .unwrap()
            .app(&app.id)
            .unwrap()
            .unwrap()
            .max_concurrency,
        3
    );
}

#[test]
fn cli_refuses_inactive_or_at_limit_app_runs_before_calling_runninghub() {
    let workspace = tempfile::tempdir().unwrap();
    let database = workspace.path().join("rh.sqlite3");
    let mut registry = Registry::open(&database).unwrap();
    let app = App::new("动作迁移", "123456789012");
    registry.upsert_app(&app).unwrap();
    let mut running = Execution::new(&app.id, json!({}));
    running.status = ExecutionStatus::Pending;
    registry.upsert_execution(&running).unwrap();

    let limited = Command::new(env!("CARGO_BIN_EXE_rh"))
        .args(["--database"])
        .arg(&database)
        .args([
            "--api-key",
            "test-key",
            "app",
            "run",
            "123456789012",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!limited.status.success());
    assert!(limited.stdout.is_empty());
    let limited_error: serde_json::Value = serde_json::from_slice(&limited.stderr).unwrap();
    assert_eq!(limited_error["error"], "CONCURRENCY_LIMIT");

    running.status = ExecutionStatus::Succeeded;
    registry.upsert_execution(&running).unwrap();
    registry.set_app_active(&app.id, false).unwrap();
    let inactive = Command::new(env!("CARGO_BIN_EXE_rh"))
        .args(["--database"])
        .arg(&database)
        .args([
            "--api-key",
            "test-key",
            "app",
            "run",
            "https://www.runninghub.cn/ai-detail/123456789012",
            "--json",
        ])
        .output()
        .unwrap();
    assert!(!inactive.status.success());
    assert!(inactive.stdout.is_empty());
    let inactive_error: serde_json::Value = serde_json::from_slice(&inactive.stderr).unwrap();
    assert_eq!(inactive_error["error"], "APP_INACTIVE");
}

#[test]
fn separate_registry_connections_can_write_concurrently() {
    let workspace = tempfile::tempdir().unwrap();
    let path = workspace.path().join("rh.sqlite3");
    drop(Registry::open(&path).unwrap());
    let apps = (0..4)
        .map(|index| App::new(format!("app-{index}"), format!("remote-{index}")))
        .collect::<Vec<_>>();
    let barrier = Arc::new(Barrier::new(apps.len() + 1));
    let writers = apps
        .iter()
        .cloned()
        .map(|app| {
            let path = path.clone();
            let barrier = Arc::clone(&barrier);
            std::thread::spawn(move || {
                let mut registry = Registry::open(path).unwrap();
                barrier.wait();
                registry.upsert_app(&app).unwrap();
            })
        })
        .collect::<Vec<_>>();
    barrier.wait();
    for writer in writers {
        writer.join().unwrap();
    }

    let registry = Registry::open(&path).unwrap();
    for app in apps {
        assert_eq!(registry.app(&app.id).unwrap(), Some(app));
    }
}
