use std::{fs, process::Command};

#[test]
fn dance_replacement_exposes_rh_and_its_nested_help() {
    for (args, expected) in [
        (&["--help"][..], "dance-replacement rh --help"),
        (&["rh", "--help"][..], "子命令索引"),
        (
            &["rh", "app", "run", "--help"][..],
            "Usage: dance-replacement rh app run [OPTIONS] <WEBAPP>",
        ),
    ] {
        let output = Command::new(env!("CARGO_BIN_EXE_dance-replacement"))
            .args(args)
            .output()
            .unwrap();
        assert!(output.status.success(), "{args:?}: {output:?}");
        let help = String::from_utf8(output.stdout).unwrap();
        assert!(help.contains(expected), "{args:?}: {help}");
    }
}

#[test]
fn config_show_uses_project_file_even_when_legacy_environment_variables_are_set() {
    let workspace = tempfile::tempdir().unwrap();
    fs::write(
        workspace.path().join(".dance-replacement.toml"),
        "api_key = 'project-key'\noutput_dir = 'results'\ndatabase_path = 'apps.sqlite3'\ndownload_dir = 'videos'\noutput_node = '42'\nperson_image = 'builtin'\n",
    )
    .unwrap();
    let output = Command::new(env!("CARGO_BIN_EXE_dance-replacement"))
        .current_dir(workspace.path())
        .env("RUNNINGHUB_API_KEY", "environment-key")
        .env("DANCE_REPLACEMENT_OUTPUT_DIR", "wrong-output")
        .env("RH_OUTPUT_DIR", "wrong-output")
        .env("DANCE_REPLACEMENT_DATABASE_PATH", "wrong-database")
        .env("RH_DATABASE_PATH", "wrong-database")
        .env("DANCE_REPLACEMENT_DOWNLOAD_DIR", "wrong-downloads")
        .env("DANCE_REPLACEMENT_OUTPUT_NODE", "99")
        .env("RUNNINGHUB_OUTPUT_NODE", "99")
        .env("DANCE_REPLACEMENT_PERSON_IMAGE", "wrong-image")
        .args(["config", "show", "--json"])
        .output()
        .unwrap();
    assert!(output.status.success(), "{output:?}");
    let report: serde_json::Value = serde_json::from_slice(&output.stdout).unwrap();
    assert_eq!(report["api_key"]["value"], "proj****");
    for key in [
        "api_key",
        "output_dir",
        "database_path",
        "download_dir",
        "output_node",
        "person_image",
    ] {
        assert_eq!(report[key]["source"], "workdir", "{key}");
    }
    assert_eq!(report["output_node"]["value"], "42");
    assert_eq!(report["person_image"]["builtin"], true);
}
