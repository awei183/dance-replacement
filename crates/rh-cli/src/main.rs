//! RunningHub 命令行工具，按 HM-RunningHub/RH_CLI 0ed2b31 的命令约定以 Rust 实现。
use rh_cli::{
    Error, Result,
    api::{self, TaskTarget},
    registry::Registry,
};
mod app;
mod assignment;
mod config;
mod model;
mod registry_command;

#[cfg(test)]
#[path = "main_tests.rs"]
mod tests;

use clap::{Parser, Subcommand};
use config::Context;
use serde_json::{Value, json};
use std::{
    io::{self, Write},
    path::PathBuf,
    process::ExitCode,
    time::{SystemTime, UNIX_EPOCH},
};

#[derive(Debug, Subcommand)]
enum TaskCommand {
    /// 查询远程任务状态（不等待）
    Status { task_id: String },
    /// 等待任务完成并下载结果
    Fetch {
        task_id: String,
        #[arg(short, long)]
        output: Option<String>,
        #[arg(long, default_value = "image")]
        kind: String,
    },
}

#[derive(Parser)]
#[command(
    name = "rh",
    version,
    about = "RunningHub 标准模型与 AI 应用命令行工具"
)]
struct Cli {
    #[arg(long, global = true)]
    api_key: Option<String>,
    #[arg(long, global = true)]
    output_dir: Option<PathBuf>,
    #[arg(long, global = true)]
    database: Option<PathBuf>,
    #[arg(long, global = true)]
    json: bool,
    #[arg(short, long, global = true)]
    verbose: bool,
    #[command(subcommand)]
    command: Command,
}

#[derive(Subcommand)]
enum Command {
    /// 查询账户余额和可用状态
    Check,
    /// 管理密钥和输出目录
    #[command(subcommand)]
    Auth(config::Auth),
    /// 查询或运行标准模型
    #[command(subcommand)]
    Model(model::Model),
    /// 快捷图片生成
    Image(model::Image),
    /// 快捷视频生成
    Video(model::Video),
    /// 查询或运行 AI 应用
    #[command(subcommand)]
    App(app::App),
    /// 查询和获取异步任务
    #[command(subcommand)]
    Task(TaskCommand),
    /// 管理本地应用注册库
    #[command(subcommand)]
    Registry(registry_command::RegistryCommand),
}

impl Context {
    fn task(&self, command: TaskCommand, registry: &mut Registry) -> Result<Value> {
        let client = self.client()?;
        match command {
            TaskCommand::Status { task_id } => {
                let response = client.task_status(&task_id)?;
                sync_execution_status(registry, &task_id, &response)?;
                Ok(response)
            }
            TaskCommand::Fetch {
                task_id,
                output,
                kind,
            } => {
                let registered_app_for_task = registry
                    .execution_by_task_id(&task_id)?
                    .map(|execution| registry.app(&execution.app_id))
                    .transpose()?
                    .flatten();
                let target = match registered_app_for_task.as_ref() {
                    Some(app) => TaskTarget::App {
                        app_name: &app.name,
                    },
                    None => TaskTarget::Model { kind: &kind },
                };
                let output_root = self.output_root(target);
                match client.fetch_task(&task_id, output.as_deref(), &output_root, target) {
                    Ok(result) => {
                        sync_execution_result(registry, &task_id, &result)?;
                        Ok(result)
                    }
                    Err(error) => {
                        if !matches!(error.code, "API_ERROR" | "TASK_TIMEOUT") {
                            mark_task_failed(registry, &task_id, &error)?;
                        }
                        Err(error)
                    }
                }
            }
        }
    }

    fn client(&self) -> Result<api::Client> {
        #[cfg(debug_assertions)]
        if let Some(origin) = std::env::var("RH_CLI_TEST_API_ORIGIN")
            .ok()
            .filter(|origin| !origin.trim().is_empty())
        {
            return api::Client::new_with_origin(self.key()?, self.verbose, &origin);
        }
        api::Client::new(self.key()?, self.verbose)
    }
    fn finish(
        &self,
        client: &api::Client,
        response: Value,
        output: Option<&str>,
        target: TaskTarget<'_>,
    ) -> Result<Value> {
        let output_root = self.output_root(target);
        client.finish(response, output, &output_root, target)
    }
    fn output_root(&self, target: TaskTarget<'_>) -> PathBuf {
        match target {
            TaskTarget::Model { .. } => self.output_dir.clone(),
            TaskTarget::App { .. } => self.app_output_root(),
        }
    }
    fn execute(&self, command: Command) -> Result<Value> {
        let mut registry = Registry::open(self.database_path()?)?;
        if let Some(secret) = self.optional_key() {
            registry.forbid_secret(secret);
        }
        match command {
            Command::Check => self.check(),
            Command::Auth(auth) => self.auth(auth),
            Command::Model(cmd) => cmd.run(self),
            Command::App(cmd) => cmd.run(self, &mut registry),
            Command::Registry(cmd) => cmd.run(self, &mut registry),
            Command::Image(cmd) => cmd.run(self),
            Command::Video(cmd) => cmd.run(self),
            Command::Task(cmd) => self.task(cmd, &mut registry),
        }
    }
}

fn sync_execution_status(registry: &mut Registry, task_id: &str, response: &Value) -> Result<()> {
    let Some(mut execution) = registry.execution_by_task_id(task_id)? else {
        return Ok(());
    };
    if execution.is_terminal() {
        return Ok(());
    }
    match response["status"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_uppercase()
        .as_str()
    {
        "SUCCESS" => {
            execution.mark_succeeded(execution.outputs.clone(), now_ms());
        }
        "FAILED" => {
            execution.mark_failed(
                response["errorMessage"]
                    .as_str()
                    .filter(|message| !message.is_empty())
                    .unwrap_or("任务失败"),
                now_ms(),
            );
        }
        "CANCELLED" => {
            execution.mark_cancelled(
                response["errorMessage"]
                    .as_str()
                    .filter(|message| !message.is_empty())
                    .unwrap_or("任务已取消"),
                now_ms(),
            );
        }
        "RUNNING" => execution.mark_running(),
        "QUEUED" | "PENDING" => execution.mark_queued(),
        _ => {}
    }
    registry.upsert_execution(&execution)
}

fn sync_execution_result(registry: &mut Registry, task_id: &str, result: &Value) -> Result<()> {
    let Some(mut execution) = registry.execution_by_task_id(task_id)? else {
        return Ok(());
    };
    execution.mark_succeeded_from_result(result, now_ms());
    registry.upsert_execution(&execution)
}

fn mark_task_failed(registry: &mut Registry, task_id: &str, error: &Error) -> Result<()> {
    let Some(mut execution) = registry.execution_by_task_id(task_id)? else {
        return Ok(());
    };
    execution.mark_failed(error.message.clone(), now_ms());
    registry.upsert_execution(&execution)
}

fn now_ms() -> i64 {
    SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default()
}

fn display(value: &Value, json: bool, mut output: impl Write) -> io::Result<()> {
    if json {
        writeln!(output, "{value}")?;
        return Ok(());
    }
    if let Some(files) = value["files"].as_array() {
        for path in files.iter().filter_map(Value::as_str) {
            writeln!(output, "OUTPUT_FILE:{path}")?;
        }
        for text in value["texts"]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            writeln!(output, "{text}")?;
        }
        if !value["cost"].is_null() || !value["duration"].is_null() {
            writeln!(
                output,
                "花费：{}  耗时：{}s",
                value["cost"], value["duration"]
            )?;
        }
    } else if let Some(rows) = value.as_array() {
        for row in rows {
            writeln!(output, "{row}")?;
        }
    } else {
        writeln!(output, "{value:#}")?;
    }
    Ok(())
}

fn main() -> ExitCode {
    let cli = Cli::parse();
    let ctx = Context::load(
        cli.api_key,
        cli.output_dir,
        cli.database,
        cli.json,
        cli.verbose,
    );
    match ctx.execute(cli.command) {
        Ok(value) => match display(&value, ctx.json, io::stdout().lock()) {
            Ok(()) => ExitCode::SUCCESS,
            Err(error) if error.kind() == io::ErrorKind::BrokenPipe => ExitCode::SUCCESS,
            Err(error) => {
                eprintln!("{error}");
                ExitCode::FAILURE
            }
        },
        Err(error) => {
            let mut value =
                json!({"error":error.code,"message":error.message,"detail":error.detail});
            ctx.redact(&mut value);
            if ctx.json {
                eprintln!("{value}");
            } else {
                eprintln!("{value:#}");
            }
            ExitCode::FAILURE
        }
    }
}
