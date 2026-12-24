//! RunningHub 命令行工具，按 HM-RunningHub/RH_CLI 0ed2b31 的命令约定以 Rust 实现。
use rh_cli::{Error, Result, api, registry::Registry};
mod app;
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
                match client.fetch_task(&task_id, output.as_deref(), &self.output_dir, &kind, false)
                {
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
        api::Client::new(self.key()?, self.verbose)
    }
    fn finish(
        &self,
        client: &api::Client,
        response: Value,
        output: Option<&str>,
        kind: &str,
        app: bool,
    ) -> Result<Value> {
        client.finish(response, output, &self.output_dir, kind, app)
    }
    fn execute(&self, command: Command) -> Result<Value> {
        let mut registry = Registry::open(self.database_path()?)?;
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
    if matches!(
        execution.status.as_str(),
        "succeeded" | "failed" | "cancelled"
    ) {
        return Ok(());
    }
    match response["status"]
        .as_str()
        .unwrap_or_default()
        .to_ascii_uppercase()
        .as_str()
    {
        "SUCCESS" => {
            execution.status = "succeeded".into();
            execution.error = None;
            mark_execution_finished(&mut execution);
        }
        "FAILED" | "CANCELLED" => {
            execution.status = "failed".into();
            execution.error = Some(
                response["errorMessage"]
                    .as_str()
                    .filter(|message| !message.is_empty())
                    .unwrap_or("任务失败")
                    .into(),
            );
            mark_execution_finished(&mut execution);
        }
        "RUNNING" => execution.status = "running".into(),
        "QUEUED" | "PENDING" => execution.status = "submitted".into(),
        _ => {}
    }
    registry.upsert_execution(&execution)
}

fn sync_execution_result(registry: &mut Registry, task_id: &str, result: &Value) -> Result<()> {
    let Some(mut execution) = registry.execution_by_task_id(task_id)? else {
        return Ok(());
    };
    execution.status = "succeeded".into();
    execution.error = None;
    execution.outputs = result["files"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .map(str::to_owned)
        .collect();
    execution.cost = result["cost"].as_str().map(str::to_owned);
    execution.duration_ms = result["duration"].as_i64().map(|seconds| seconds * 1000);
    mark_execution_finished(&mut execution);
    registry.upsert_execution(&execution)
}

fn mark_task_failed(registry: &mut Registry, task_id: &str, error: &Error) -> Result<()> {
    let Some(mut execution) = registry.execution_by_task_id(task_id)? else {
        return Ok(());
    };
    execution.status = "failed".into();
    execution.error = Some(error.message.clone());
    mark_execution_finished(&mut execution);
    registry.upsert_execution(&execution)
}

fn mark_execution_finished(execution: &mut rh_cli::registry::Execution) {
    let finished_at = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .ok()
        .map(|duration| duration.as_millis() as i64)
        .unwrap_or_default();
    execution.finished_at = Some(finished_at);
    if execution.duration_ms.is_none() {
        execution.duration_ms = execution
            .started_at
            .map(|started_at| (finished_at - started_at).max(0));
    }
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
                println!("{value}");
            } else {
                eprintln!("{value:#}");
            }
            ExitCode::FAILURE
        }
    }
}
