use std::process::Command;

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
