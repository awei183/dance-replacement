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
fn display_writes_json_and_reports_broken_pipes_without_panicking() {
    let mut output = Vec::new();
    display(&json!({"status":"ready"}), true, &mut output).unwrap();
    assert_eq!(output, b"{\"status\":\"ready\"}\n");

    let error = display(&json!({"status":"ready"}), true, ClosedPipe).unwrap_err();
    assert_eq!(error.kind(), io::ErrorKind::BrokenPipe);
}
