use super::*;
use clap::CommandFactory;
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
fn display_writes_json_and_reports_broken_pipes_without_panicking() {
    let mut output = Vec::new();
    display(&json!({"status":"ready"}), true, &mut output).unwrap();
    assert_eq!(output, b"{\"status\":\"ready\"}\n");

    let error = display(&json!({"status":"ready"}), true, ClosedPipe).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
}
