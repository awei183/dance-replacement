use super::*;
use clap::Parser;

fn context(path: PathBuf) -> Context {
    Context {
        json: false,
        verbose: false,
        output_dir: path.with_file_name("out"),
        output_dir_explicit: true,
        database: None,
        path,
        key: Some("sensitive-api-key".to_owned()),
        source: "cli",
    }
}

#[test]
fn key_resolution_uses_priority_and_skips_placeholders() {
    assert_eq!(
        resolve_key(
            Some(" cli-key ".to_owned()),
            Some("env-key".to_owned()),
            Some("config-key".to_owned()),
            Some("legacy-key".to_owned())
        ),
        (Some("cli-key".to_owned()), "cli")
    );
    assert_eq!(
        resolve_key(
            Some("YOUR_API_KEY".to_owned()),
            Some(" ".to_owned()),
            Some("config-key".to_owned()),
            None
        ),
        (Some("config-key".to_owned()), "config")
    );
    assert_eq!(
        resolve_key(None, None, None, Some("legacy-key".to_owned())),
        (Some("legacy-key".to_owned()), "openclaw")
    );
    assert_eq!(resolve_key(None, None, None, None), (None, "none"));
}

#[test]
fn output_directory_uses_explicit_then_environment_then_config() {
    assert_eq!(
        resolve_output_dir(
            Some("explicit".into()),
            Some("environment".into()),
            Some("config".into())
        ),
        PathBuf::from("explicit")
    );
    assert_eq!(
        resolve_output_dir(None, None, None),
        PathBuf::from("rh-output")
    );
}

#[test]
fn legacy_config_reads_api_key_before_its_environment_entry() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("openclaw.json");
    fs::write(
        &path,
        r#"{"skills":{"entries":{"runninghub":{"apiKey":"legacy-key","env":{"RUNNINGHUB_API_KEY":"legacy-env"}}}}}"#,
    )
    .unwrap();

    assert_eq!(legacy_from_path(&path).as_deref(), Some("legacy-key"));
}

#[test]
fn set_key_preserves_other_values_and_writes_private_config() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("rh/config.toml");
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(&path, "output_dir = \"./results\"\n").unwrap();
    let mut ctx = context(path.clone());

    let result = ctx
        .auth(Auth::SetKey {
            key: "new-secret".to_owned(),
        })
        .unwrap();

    let document = fs::read_to_string(&path).unwrap();
    assert_eq!(
        document.parse::<DocumentMut>().unwrap()["api_key"].as_str(),
        Some("new-secret")
    );
    assert!(document.contains("output_dir = \"./results\""));
    assert_eq!(result["status"], "saved");
    #[cfg(unix)]
    {
        use std::os::unix::fs::PermissionsExt;
        assert_eq!(
            fs::metadata(&path).unwrap().permissions().mode() & 0o777,
            0o600
        );
    }

    ctx.key = Some("new-secret".to_owned());
    let shown = ctx.auth(Auth::Show).unwrap();
    assert_eq!(shown["key_prefix"], "new-****");
    assert!(!shown.to_string().contains("new-secret"));
}

#[test]
fn cli_parses_global_options_and_subcommands_after_command_name() {
    #[derive(Parser)]
    struct Cli {
        #[arg(long, global = true)]
        json: bool,
        #[command(subcommand)]
        command: super::Auth,
    }

    let cli = Cli::try_parse_from(["rh", "show", "--json"]).unwrap();
    assert!(cli.json);
    assert!(matches!(cli.command, Auth::Show));
}

#[test]
fn invalid_toml_is_not_overwritten_by_auth_updates() {
    let dir = tempfile::tempdir().unwrap();
    let path = dir.path().join("config.toml");
    fs::write(&path, "api_key = [").unwrap();
    let ctx = context(path.clone());

    let error = ctx
        .auth(Auth::SetOutputDir {
            directory: "output".into(),
        })
        .unwrap_err();

    assert_eq!(error.code, "INVALID_CONFIG");
    assert_eq!(fs::read_to_string(path).unwrap(), "api_key = [");
}
