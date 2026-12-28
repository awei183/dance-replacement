use rh_cli::api::Client;
use serde_json::json;
use std::{
    io::{BufRead, BufReader},
    process::{Child, Command, Stdio},
};

const BIN: &str = env!("CARGO_BIN_EXE_rh-mock");

#[test]
fn mock_help_and_invalid_port() {
    let output = Command::new(BIN).arg("--help").output().unwrap();
    assert!(output.status.success());
    let help = String::from_utf8(output.stdout).unwrap();
    assert!(help.contains("--port") && help.contains("8788") && help.contains("--fail"));
    let invalid = Command::new(BIN)
        .args(["--port", "65536"])
        .output()
        .unwrap();
    assert_eq!(invalid.status.code(), Some(2));
}

struct Server(Child);

impl Drop for Server {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
    }
}

#[test]
fn mock_port_zero_prints_a_usable_origin_and_fail_controls_outcome() {
    for (flags, status) in [(&[][..], "SUCCESS"), (&["--fail"][..], "FAILED")] {
        let mut server = Server(
            Command::new(BIN)
                .args(["--port", "0"])
                .args(flags)
                .stdout(Stdio::piped())
                .spawn()
                .unwrap(),
        );
        let stdout = BufReader::new(server.0.stdout.as_mut().unwrap());
        let origin = stdout
            .lines()
            .take(3)
            .find_map(|line| {
                line.unwrap()
                    .strip_prefix("test_api_origin = \"")
                    .and_then(|value| value.strip_suffix('"'))
                    .map(str::to_owned)
            })
            .expect("missing local API origin");
        assert!(origin.starts_with("http://127.0.0.1:"));
        let client = Client::new_with_origin("test-key", false, &origin).unwrap();
        let id = client.submit_workflow("demo", json!([])).unwrap();
        assert_eq!(client.task_status(&id).unwrap()["status"], "RUNNING");
        assert_eq!(client.task_status(&id).unwrap()["status"], status);
    }
}
