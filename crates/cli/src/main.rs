use dance_replacement_core::{RunningHub, Workflow};
use std::{
    env,
    error::Error,
    path::Path,
    process::{Command, ExitCode},
};
use tokio::{
    net::TcpStream,
    time::{Duration, sleep},
};

fn required(name: &str) -> Result<String, String> {
    env::var(name)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| format!("请设置 {name}"))
}

fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    if matches!(args, [command] if command == "web") {
        let address =
            env::var("DANCE_REPLACEMENT_WEB_ADDR").unwrap_or_else(|_| "127.0.0.1:8787".into());
        let url = format!("http://{address}");
        let runtime = tokio::runtime::Builder::new_multi_thread()
            .enable_all()
            .build()?;
        runtime.block_on(async move {
            let server = tokio::spawn(dance_replacement_web::serve());
            if let Err(error) = wait_for_web(&address).await {
                server.abort();
                return Err::<(), Box<dyn Error>>(error.into());
            }
            Command::new("open")
                .arg(&url)
                .spawn()
                .map_err(|error| format!("无法打开浏览器：{error}"))?;
            println!("舞台控制台已启动：{url}");
            server
                .await
                .map_err(|error| format!("Web 服务异常退出：{error}"))?;
            Ok(())
        })?;
        return Ok(());
    }
    enum Task<'a> {
        Submit(&'a str, &'a str),
        Resume(&'a str),
    }
    let (input, output) = match args {
        [] => {
            println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION"));
            return Ok(());
        }
        [cmd, link] | [cmd, link, _] if cmd == "douyin" => {
            let path =
                dance_replacement_douyin::download(link, args.get(2).map(Path::new))?;
            println!("已保存：{}", path.display());
            return Ok(());
        }
        [cmd, video, image, output] if cmd == "replace" => (Task::Submit(video,image),output),
        [cmd, task, output] if cmd == "fetch" => (Task::Resume(task),output),
        _ => return Err("用法：dance-replacement web\n  dance-replacement douyin <分享链接> [输出文件.mp4]\n  dance-replacement replace <原视频> <人物图> <输出.mp4>\n  dance-replacement fetch <任务ID> <输出.mp4>".into()),
    };
    let path = Path::new(output);
    if path.try_exists()?
        || !path
            .parent()
            .is_some_and(|p| p.as_os_str().is_empty() || p.is_dir())
    {
        return Err("输出文件已存在或目录无效".into());
    }
    let hub = RunningHub::new(required("RUNNINGHUB_API_KEY")?)?;
    let task = match input {
        Task::Submit(video, image) => {
            let workflow = Workflow {
                id: &required("RUNNINGHUB_WORKFLOW_ID")?,
                video_node: &required("RUNNINGHUB_VIDEO_NODE")?,
                image_node: &required("RUNNINGHUB_IMAGE_NODE")?,
            };
            hub.submit(&workflow, Path::new(video), Path::new(image))?
        }
        Task::Resume(task) => task.to_owned(),
    };
    eprintln!("RunningHub 任务 ID：{task}");
    let node = env::var("RUNNINGHUB_OUTPUT_NODE").ok();
    hub.fetch(&task, node.as_deref(), path)?;
    println!("已保存：{output}");
    Ok(())
}

async fn wait_for_web(address: &str) -> Result<(), String> {
    for _ in 0..50 {
        if TcpStream::connect(address).await.is_ok() {
            return Ok(());
        }
        sleep(Duration::from_millis(100)).await;
    }
    Err(format!("Web 服务无法监听：{address}"))
}

fn main() -> ExitCode {
    match run(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}
