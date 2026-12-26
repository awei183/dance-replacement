use anstream::{eprintln, println};
use anstyle::{AnsiColor, Style};
use dance_replacement_core::RunningHub;
use rh_cli::registry::{Registry, configured_database_path};
use std::{
    env,
    error::Error,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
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
  {ACCENT}dance{ACCENT:#} <分享链接> <人物图> [应用ID] [输出.mp4]  下载并完成舞蹈替换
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
  dance-replacement {ACCENT}dance{ACCENT:#} 'https://v.douyin.com/分享码/' person.png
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

fn validate_output(path: &Path) -> Result<(), Box<dyn Error>> {
    if path.try_exists()?
        || !path
            .parent()
            .is_some_and(|p| p.as_os_str().is_empty() || p.is_dir())
    {
        return Err("输出文件已存在或目录无效".into());
    }
    Ok(())
}

fn parse_app_selection(raw: &str, count: usize) -> Result<usize, String> {
    let index = raw
        .trim()
        .parse::<usize>()
        .map_err(|_| "请输入列表中的数字".to_owned())?;
    if !(1..=count).contains(&index) {
        return Err(format!("请选择 1 到 {count} 之间的数字"));
    }
    Ok(index - 1)
}

fn select_app(selector: Option<&str>) -> Result<String, Box<dyn Error>> {
    let registry = Registry::open(configured_database_path(None)?)?;
    if let Some(selector) = selector {
        let app = registry.find_app(selector)?;
        if !app.active {
            return Err(format!("应用已停用：{}", app.name).into());
        }
        return Ok(app.id);
    }

    let apps = registry
        .list_apps()?
        .into_iter()
        .filter(|app| app.active)
        .collect::<Vec<_>>();
    if apps.is_empty() {
        return Err(
            "没有已注册的可用应用，请先运行 `dance-replacement rh registry import <应用ID>`".into(),
        );
    }
    if apps.len() == 1 {
        let app = &apps[0];
        eprintln!(
            "{ACCENT}已选择应用{ACCENT:#}：{} ({})",
            app.name, app.remote_id
        );
        return Ok(app.id.clone());
    }
    if !io::stdin().is_terminal() {
        return Err("存在多个可用应用，请在交互终端中选择，或显式传入应用 ID".into());
    }

    eprintln!("{ACCENT}请选择舞蹈替换应用{ACCENT:#}");
    for (index, app) in apps.iter().enumerate() {
        let description = if app.description.is_empty() {
            "无描述"
        } else {
            &app.description
        };
        eprintln!(
            "  {}. {} ({}) - {description}",
            index + 1,
            app.name,
            app.remote_id
        );
    }
    eprint!("输入序号：");
    io::stderr().flush()?;
    let mut answer = String::new();
    io::stdin().read_line(&mut answer)?;
    let index = parse_app_selection(&answer, apps.len())
        .map_err(|error| format!("应用选择无效：{error}"))?;
    Ok(apps[index].id.clone())
}

fn run_dance(
    link: &str,
    image: &str,
    app_selector: Option<&str>,
    output: Option<&str>,
) -> Result<(), Box<dyn Error>> {
    eprintln!("{ACCENT}正在下载抖音原视频{ACCENT:#}...");
    let video = dance_replacement_douyin::download(link, None)?;
    println!("{SUCCESS}原视频已保存{SUCCESS:#}：{}", video.display());

    let app_id = select_app(app_selector)?;
    let output = output
        .map(PathBuf::from)
        .unwrap_or_else(|| video.with_file_name("result.mp4"));
    validate_output(&output)?;
    let video = video.to_str().ok_or("下载视频路径不是有效的 UTF-8 路径")?;
    let hub = RunningHub::new(required("RUNNINGHUB_API_KEY")?)?;
    eprintln!("{ACCENT}正在提交舞蹈替换任务{ACCENT:#}...");
    let task = hub.submit_app(&app_id, video, image)?;
    eprintln!("{ACCENT}RunningHub 任务 ID{ACCENT:#}：{task}");
    let node = env::var("RUNNINGHUB_OUTPUT_NODE").ok();
    hub.fetch(&task, node.as_deref(), &output)?;
    println!("{SUCCESS}舞蹈替换完成{SUCCESS:#}：{}", output.display());
    Ok(())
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
        [cmd, link, image] if cmd == "dance" => {
            return run_dance(link, image, None, None);
        }
        [cmd, link, image, app] if cmd == "dance" => {
            return run_dance(link, image, Some(app), None);
        }
        [cmd, link, image, app, output] if cmd == "dance" => {
            return run_dance(link, image, Some(app), Some(output));
        }
        [cmd, id, video, image, output] if cmd == "replace" => {
            (Task::Submit(id, video, image), output)
        }
        [cmd, task, output] if cmd == "fetch" => (Task::Resume(task), output),
        _ => return Err(format!("命令或参数不正确\n\n{}", help()).into()),
    };
    let path = Path::new(output);
    validate_output(path)?;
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

#[cfg(test)]
mod tests {
    use super::parse_app_selection;

    #[test]
    fn parses_one_based_app_selection() {
        assert_eq!(parse_app_selection(" 2 ", 3).unwrap(), 1);
        assert!(parse_app_selection("0", 3).is_err());
        assert!(parse_app_selection("4", 3).is_err());
        assert!(parse_app_selection("first", 3).is_err());
    }
}
