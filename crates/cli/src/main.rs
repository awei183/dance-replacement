use anstream::{eprintln, println};
use anstyle::{AnsiColor, Style};
use dance_replacement_core::RunningHub;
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

const TITLE: Style = Style::new().bold();
const ACCENT: Style = AnsiColor::Cyan.on_default().bold();
const SUCCESS: Style = AnsiColor::Green.on_default().bold();
const ERROR: Style = AnsiColor::Red.on_default().bold();

fn help() -> String {
    format!(
        "{TITLE}dance-replacement{TITLE:#}  {}  ·  视频人物替换

{TITLE}用法{TITLE:#}  dance-replacement <命令> [参数]

{TITLE}命令{TITLE:#}
  {ACCENT}web{ACCENT:#}                                            启动工作流控制台并打开浏览器
  {ACCENT}douyin{ACCENT:#} <分享链接> [输出.mp4]                   下载抖音视频
  {ACCENT}replace{ACCENT:#} <应用ID> <原视频> <人物图> <输出.mp4>  上传素材并运行应用（可能计费）
  {ACCENT}fetch{ACCENT:#} <任务ID> <输出.mp4>                      下载已有任务结果，不重复提交
  {ACCENT}rh{ACCENT:#} <子命令> [参数]                             管理 RunningHub 应用、模型和任务

  replace 首参必须是已注册应用的 registry UUID 或数字 remote_id，应用轮询最长 20 分钟。
  douyin 默认保存到 downloads/douyin/<UUID>/

{TITLE}选项{TITLE:#}
  {ACCENT}-h, --help{ACCENT:#}                            显示此帮助

{TITLE}环境变量{TITLE:#}
  DANCE_REPLACEMENT_WEB_ADDR  监听地址，默认 127.0.0.1:8787
  RUNNINGHUB_API_KEY          API 密钥，replace 和 fetch 必填
  RH_DATABASE_PATH            应用注册库路径，默认 .rh/rh.sqlite3
  RUNNINGHUB_WORKFLOW_ID      Web 工作流 ID
  RUNNINGHUB_VIDEO_NODE       Web 视频输入节点
  RUNNINGHUB_IMAGE_NODE       Web 图片输入节点
  RUNNINGHUB_OUTPUT_NODE      视频输出节点，可选

{TITLE}示例{TITLE:#}
  dance-replacement {ACCENT}replace{ACCENT:#} 2079168949203304450 dance.mp4 person.png result.mp4
  dance-replacement {ACCENT}rh{ACCENT:#} --help
  dance-replacement {ACCENT}rh{ACCENT:#} app run --help",
        env!("CARGO_PKG_VERSION")
    )
}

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
            println!("{SUCCESS}舞台控制台已启动{SUCCESS:#}：{ACCENT}{url}{ACCENT:#}");
            server
                .await
                .map_err(|error| format!("Web 服务异常退出：{error}"))?;
            Ok(())
        })?;
        return Ok(());
    }
    enum Task<'a> {
        Submit(&'a str, &'a str, &'a str),
        Resume(&'a str),
    }
    let (input, output) = match args {
        [] => {
            println!(
                "{TITLE}dance-replacement{TITLE:#} {}",
                env!("CARGO_PKG_VERSION")
            );
            return Ok(());
        }
        [flag] if matches!(flag.as_str(), "--help" | "-h") => {
            println!("{}", help());
            return Ok(());
        }
        [cmd, link] | [cmd, link, _] if cmd == "douyin" => {
            let path = dance_replacement_douyin::download(link, args.get(2).map(Path::new))?;
            println!("{SUCCESS}已保存{SUCCESS:#}：{}", path.display());
            return Ok(());
        }
        [cmd, id, video, image, output] if cmd == "replace" => {
            (Task::Submit(id, video, image), output)
        }
        [cmd, task, output] if cmd == "fetch" => (Task::Resume(task), output),
        _ => return Err(format!("命令或参数不正确\n\n{}", help()).into()),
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
        Task::Submit(id, video, image) => hub.submit_app(id, video, image)?,
        Task::Resume(task) => task.to_owned(),
    };
    eprintln!("{ACCENT}RunningHub 任务 ID{ACCENT:#}：{task}");
    let node = env::var("RUNNINGHUB_OUTPUT_NODE").ok();
    hub.fetch(&task, node.as_deref(), path)?;
    println!("{SUCCESS}已保存{SUCCESS:#}：{output}");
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
    let mut args = env::args_os().skip(1).peekable();
    if args.next_if(|arg| arg == "rh").is_some() {
        return rh_cli::cli::run("dance-replacement rh", args);
    }
    match run(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{ERROR}错误{ERROR:#}：{err}");
            ExitCode::FAILURE
        }
    }
}
