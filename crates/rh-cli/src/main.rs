use std::{env, process::ExitCode};

fn main() -> ExitCode {
    rh_cli::cli::run("rh", env::args_os().skip(1))
}
