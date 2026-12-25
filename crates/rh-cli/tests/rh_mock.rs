#![cfg(debug_assertions)]

#[path = "../../rh-mock/tests/commands/mod.rs"]
mod commands;

fn rh_command() -> std::process::Command {
    std::process::Command::new(env!("CARGO_BIN_EXE_rh"))
}
