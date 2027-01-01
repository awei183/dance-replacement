use anstream::{eprintln, println};
use anstyle::{AnsiColor, Style};
use dance_replacement_core::RunningHub;
use rh_cli::{
    config::{BUILTIN_PERSON_IMAGE, ConfigOverrides, ConfigScope, ConfigStore, ResolvedConfig},
    registry::Registry,
};
use serde_json::{Value, json};
use std::{
    env,
    error::Error,
    fs,
    io::{self, IsTerminal, Write},
    path::{Path, PathBuf},
    process::ExitCode,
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
  {ACCENT}douyin{ACCENT:#} <分享链接> [输出.mp4]                   下载抖音视频
  {ACCENT}download{ACCENT:#} <分享链接> [输出.mp4] [--json]       下载抖音视频并输出详细信息
  {ACCENT}download list{ACCENT:#} [--json]                          列出已下载视频
  {ACCENT}download show{ACCENT:#} <视频ID> [--json]                 查看视频和额外信息
  {ACCENT}dance{ACCENT:#} <分享链接> [人物图] [应用ID] [输出.mp4] 下载并完成舞蹈替换
  {ACCENT}replace{ACCENT:#} <应用ID> <原视频> <人物图> <输出.mp4>  上传素材并运行应用（可能计费）
  {ACCENT}fetch{ACCENT:#} <任务ID> <输出.mp4>                      下载已有任务结果，不重复提交
  {ACCENT}config{ACCENT:#} <set|show|get|doctor>                    管理统一配置
  {ACCENT}model{ACCENT:#} <set|show|get>                           管理默认人物参考图
  {ACCENT}rh{ACCENT:#} <子命令> [参数]                             管理 RunningHub 应用、模型和任务

  replace 首参必须是已注册应用的 registry UUID 或数字 remote_id，应用轮询最长 20 分钟。
  douyin 默认保存到 downloads/douyin/<UUID>/

{TITLE}选项{TITLE:#}
  {ACCENT}-h, --help{ACCENT:#}                            显示此帮助

{TITLE}配置{TITLE:#}
  当前目录 .dance-replacement.toml，或使用 config set 设置
  示例文件 .dance-replacement.toml.example

{TITLE}示例{TITLE:#}
  dance-replacement {ACCENT}dance{ACCENT:#} 'https://v.douyin.com/分享码/' person.png
  dance-replacement {ACCENT}config{ACCENT:#} doctor
  dance-replacement {ACCENT}model{ACCENT:#} get model.jpeg
  dance-replacement {ACCENT}replace{ACCENT:#} 2079168949203304450 dance.mp4 person.png result.mp4
  dance-replacement {ACCENT}rh{ACCENT:#} --help
  dance-replacement {ACCENT}rh{ACCENT:#} app run --help",
        env!("CARGO_PKG_VERSION")
    )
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

fn resolved_config() -> Result<ResolvedConfig, Box<dyn Error>> {
    Ok(ConfigStore::load()?.resolve(ConfigOverrides::default()))
}

fn materialize_builtin_person_image(config: &ResolvedConfig) -> Result<PathBuf, Box<dyn Error>> {
    let root = config
        .home_config
        .parent()
        .ok_or("家目录配置路径无效")?
        .join("assets");
    fs::create_dir_all(&root)?;
    let path = root.join("xiaoli.jpeg");
    if !path.is_file() {
        fs::write(&path, include_bytes!("../assets/xiaoli.jpeg"))?;
    }
    Ok(path)
}

fn person_image_path(config: &ResolvedConfig) -> Result<PathBuf, Box<dyn Error>> {
    let path = match &config.person_image {
        Some(path) => path.clone(),
        None => materialize_builtin_person_image(config)?,
    };
    if !path.is_file() {
        return Err(format!("人物参考图不存在：{}", path.display()).into());
    }
    Ok(path)
}

fn print_json_or_text(value: &Value, json_output: bool) {
    if json_output {
        println!("{value}");
    } else {
        println!(
            "{}",
            serde_json::to_string_pretty(value).unwrap_or_default()
        );
    }
}

fn run_config(args: &[String]) -> Result<(), Box<dyn Error>> {
    let json_output = args.iter().any(|arg| arg == "--json");
    let raw = args.iter().any(|arg| arg == "--raw");
    let global = args.iter().any(|arg| arg == "--global");
    let positional = args
        .iter()
        .filter(|arg| !matches!(arg.as_str(), "--json" | "--raw" | "--global"))
        .map(String::as_str)
        .collect::<Vec<_>>();
    let store = ConfigStore::load()?;
    match positional.as_slice() {
        ["set", key, value] => {
            let path = store.set(
                key,
                value,
                if global {
                    ConfigScope::Home
                } else {
                    ConfigScope::Workdir
                },
            )?;
            let result = json!({"status":"saved","key":key,"config_path":path});
            print_json_or_text(&result, json_output);
            Ok(())
        }
        ["show"] => {
            print_json_or_text(&store.show(ConfigOverrides::default()), json_output);
            Ok(())
        }
        ["get", key] => {
            let result = store.get(key, ConfigOverrides::default(), raw)?;
            if json_output {
                println!("{result}");
            } else {
                println!("{}", result["value"].as_str().unwrap_or_default());
            }
            Ok(())
        }
        ["doctor"] => {
            let result = store.doctor(ConfigOverrides::default());
            let ok = result["status"] == "ok";
            print_json_or_text(&result, json_output);
            if ok {
                Ok(())
            } else {
                Err("配置检查未通过，请按 doctor 输出的建议补齐配置".into())
            }
        }
        _ => Err("命令或参数不正确，请使用 config set/show/get/doctor".into()),
    }
}

fn run_model(args: &[String]) -> Result<(), Box<dyn Error>> {
    let json_output = args.iter().any(|arg| arg == "--json");
    let positional = args
        .iter()
        .filter(|arg| arg.as_str() != "--json")
        .map(String::as_str)
        .collect::<Vec<_>>();
    let store = ConfigStore::load()?;
    match positional.as_slice() {
        ["set", path] => {
            let path = Path::new(path);
            if !path.is_file() {
                return Err(format!("人物参考图不存在：{}", path.display()).into());
            }
            let config_path = store.set(
                "person_image",
                &path.display().to_string(),
                ConfigScope::Workdir,
            )?;
            let result = json!({"status":"saved","person_image":path,"config_path":config_path});
            print_json_or_text(&result, json_output);
            Ok(())
        }
        ["show"] => {
            let config = store.resolve(ConfigOverrides::default());
            let result = json!({
                "value": config
                    .person_image
                    .as_ref()
                    .map(|path| path.display().to_string())
                    .unwrap_or_else(|| BUILTIN_PERSON_IMAGE.to_owned()),
                "source": config.person_image_source,
                "builtin": config.person_image.is_none(),
            });
            print_json_or_text(&result, json_output);
            Ok(())
        }
        ["get"] | ["get", _] => {
            let config = store.resolve(ConfigOverrides::default());
            let source = person_image_path(&config)?;
            if let [_, output] = positional.as_slice() {
                let output = Path::new(output);
                validate_output(output)?;
                fs::copy(&source, output)?;
                let result = json!({"status":"saved","source":source,"output":output});
                print_json_or_text(&result, json_output);
            } else {
                let result = json!({"path":source,"builtin":config.person_image.is_none()});
                print_json_or_text(&result, json_output);
            }
            Ok(())
        }
        _ => Err("命令或参数不正确，请使用 model set/show/get".into()),
    }
}

struct DownloadRecord {
    directory_id: Option<String>,
    video_id: Option<String>,
    video_path: PathBuf,
    metadata_path: Option<PathBuf>,
    metadata: Value,
    size_bytes: u64,
}

fn metadata_video_id(metadata: &Value) -> Option<String> {
    ["aweme_id", "group_id_str", "video_id"]
        .into_iter()
        .find_map(|key| metadata[key].as_str().filter(|value| !value.is_empty()))
        .map(str::to_owned)
}

fn metadata_text(metadata: &Value, path: &[&str]) -> String {
    let mut value = metadata;
    for key in path {
        value = &value[*key];
    }
    value.as_str().unwrap_or_default().to_owned()
}

fn shorten(value: &str, max_chars: usize) -> String {
    let shortened = value.chars().take(max_chars).collect::<String>();
    if shortened.chars().count() < value.chars().count() {
        format!("{shortened}…")
    } else {
        shortened
    }
}

fn read_download_records(root: &Path) -> Result<Vec<DownloadRecord>, Box<dyn Error>> {
    if !root.try_exists()? {
        return Ok(Vec::new());
    }
    let mut records = Vec::new();
    for entry in fs::read_dir(root)? {
        let entry = entry?;
        let directory = entry.path();
        if !directory.is_dir() {
            continue;
        }
        let video_path = directory.join("video.mp4");
        if !video_path.is_file() {
            continue;
        }
        let metadata_path = directory.join("meta.json");
        let (metadata_path, metadata) = if metadata_path.is_file() {
            let metadata = serde_json::from_slice(&fs::read(&metadata_path)?)?;
            (Some(metadata_path), metadata)
        } else {
            (None, Value::Null)
        };
        let directory_id = directory
            .file_name()
            .and_then(|name| name.to_str())
            .ok_or("下载目录名称不是有效的 UTF-8")?
            .to_owned();
        records.push(DownloadRecord {
            directory_id: Some(directory_id),
            video_id: metadata_video_id(&metadata),
            size_bytes: video_path.metadata()?.len(),
            video_path,
            metadata_path,
            metadata,
        });
    }
    records.sort_by(|left, right| left.directory_id.cmp(&right.directory_id));
    Ok(records)
}

fn display_download_record(record: &DownloadRecord, json_output: bool) {
    let value = json!({
        "id": record.directory_id,
        "video_id": record.video_id,
        "video_path": record.video_path,
        "metadata_path": record.metadata_path,
        "size_bytes": record.size_bytes,
        "metadata": record.metadata,
    });
    if json_output {
        println!("{value}");
        return;
    }
    println!("视频 ID：{}", record.video_id.as_deref().unwrap_or("未知"));
    if let Some(id) = &record.directory_id {
        println!("目录 ID：{id}");
    }
    println!("视频文件：{}", record.video_path.display());
    println!("视频大小：{} bytes", record.size_bytes);
    if let Some(path) = &record.metadata_path {
        println!("元数据文件：{}", path.display());
    }
    println!("额外信息：");
    println!(
        "{}",
        serde_json::to_string_pretty(&record.metadata).unwrap_or_default()
    );
}

fn run_download(args: &[String]) -> Result<(), Box<dyn Error>> {
    let json_output = args.iter().any(|arg| arg == "--json");
    let positional = args
        .iter()
        .filter(|arg| arg.as_str() != "--json")
        .map(String::as_str)
        .collect::<Vec<_>>();
    let config = resolved_config()?;
    match positional.as_slice() {
        ["list"] => {
            let records = read_download_records(&config.download_dir)?;
            if json_output {
                let values = records
                    .iter()
                    .map(|record| {
                        json!({
                            "id": record.directory_id,
                            "video_id": record.video_id,
                            "video_path": record.video_path,
                            "size_bytes": record.size_bytes,
                            "metadata": record.metadata,
                        })
                    })
                    .collect::<Vec<_>>();
                println!("{}", Value::Array(values));
            } else if records.is_empty() {
                println!("没有找到已下载的视频");
            } else {
                println!(
                    "{:<38} {:<22} {:<12} {:<24} {:>12}  文件",
                    "目录 ID", "视频 ID", "作者", "描述", "大小(bytes)"
                );
                for record in records {
                    let author = shorten(
                        &metadata_text(&record.metadata, &["author", "nickname"]),
                        10,
                    );
                    let description = shorten(&metadata_text(&record.metadata, &["desc"]), 18);
                    println!(
                        "{:<38} {:<22} {:<12} {:<24} {:>12}  {}",
                        record.directory_id.as_deref().unwrap_or("未知"),
                        record.video_id.as_deref().unwrap_or("未知"),
                        author,
                        description,
                        record.size_bytes,
                        record.video_path.display()
                    );
                }
            }
            Ok(())
        }
        ["show", selector] => {
            let records = read_download_records(&config.download_dir)?;
            let matches = records
                .iter()
                .filter(|record| {
                    record.directory_id.as_deref() == Some(*selector)
                        || record.video_id.as_deref() == Some(*selector)
                })
                .collect::<Vec<_>>();
            let record = match matches.as_slice() {
                [] => return Err(format!("未找到已下载视频：{selector}").into()),
                [record] => record,
                _ => {
                    return Err(
                        format!("视频 ID 对应多个下载记录，请改用目录 ID：{selector}").into(),
                    );
                }
            };
            display_download_record(record, json_output);
            Ok(())
        }
        ["list", ..] | ["show", ..] | [] => Err(
            "命令或参数不正确，请使用 download <分享链接> [输出.mp4]、download list 或 download show <视频ID>".into(),
        ),
        [link] | [link, _] => {
            let output = positional.get(1).map(|path| Path::new(*path));
            let downloaded = dance_replacement_douyin::download_details_with_root(
                link,
                output,
                &config.download_dir,
            )?;
            let record = DownloadRecord {
                directory_id: downloaded.directory_id,
                video_id: Some(downloaded.video_id),
                video_path: downloaded.video_path,
                metadata_path: downloaded.metadata_path,
                metadata: downloaded.metadata,
                size_bytes: downloaded.size_bytes,
            };
            display_download_record(&record, json_output);
            Ok(())
        }
        _ => Err(
            "命令或参数不正确，请使用 download <分享链接> [输出.mp4]、download list 或 download show <视频ID>".into(),
        ),
    }
}

fn select_app(selector: Option<&str>, database_path: &Path) -> Result<String, Box<dyn Error>> {
    let registry = Registry::open(database_path)?;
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
    image: Option<&str>,
    app_selector: Option<&str>,
    output: Option<&str>,
) -> Result<(), Box<dyn Error>> {
    let config = resolved_config()?;
    eprintln!("{ACCENT}正在下载抖音原视频{ACCENT:#}...");
    let video = dance_replacement_douyin::download_with_root(link, None, &config.download_dir)?;
    println!("{SUCCESS}原视频已保存{SUCCESS:#}：{}", video.display());

    let app_id = select_app(app_selector, &config.database_path)?;
    let image = match image {
        Some(path) => PathBuf::from(path),
        None => person_image_path(&config)?,
    };
    let output = output
        .map(PathBuf::from)
        .unwrap_or_else(|| video.with_file_name("result.mp4"));
    validate_output(&output)?;
    let video = video.to_str().ok_or("下载视频路径不是有效的 UTF-8 路径")?;
    let image = image
        .to_str()
        .ok_or("人物参考图路径不是有效的 UTF-8 路径")?;
    let hub = RunningHub::new(
        config
            .api_key
            .ok_or("缺少 API Key，请运行 `dance-replacement config set api_key <你的API Key>`")?,
    )?;
    eprintln!("{ACCENT}正在提交舞蹈替换任务{ACCENT:#}...");
    let task = hub.submit_app(&app_id, video, image)?;
    eprintln!("{ACCENT}RunningHub 任务 ID{ACCENT:#}：{task}");
    hub.fetch(&task, config.output_node.as_deref(), &output)?;
    println!("{SUCCESS}舞蹈替换完成{SUCCESS:#}：{}", output.display());
    Ok(())
}

fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
    if args.first().is_some_and(|command| command == "download") {
        return run_download(&args[1..]);
    }
    if args.first().is_some_and(|command| command == "config") {
        return run_config(&args[1..]);
    }
    if args.first().is_some_and(|command| command == "model") {
        return run_model(&args[1..]);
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
            let config = resolved_config()?;
            let path = dance_replacement_douyin::download_with_root(
                link,
                args.get(2).map(Path::new),
                &config.download_dir,
            )?;
            println!("{SUCCESS}已保存{SUCCESS:#}：{}", path.display());
            return Ok(());
        }
        [cmd, link] if cmd == "dance" => {
            return run_dance(link, None, None, None);
        }
        [cmd, link, image] if cmd == "dance" => {
            return run_dance(link, Some(image), None, None);
        }
        [cmd, link, image, app] if cmd == "dance" => {
            return run_dance(link, Some(image), Some(app), None);
        }
        [cmd, link, image, app, output] if cmd == "dance" => {
            return run_dance(link, Some(image), Some(app), Some(output));
        }
        [cmd, id, video, image, output] if cmd == "replace" => {
            (Task::Submit(id, video, image), output)
        }
        [cmd, task, output] if cmd == "fetch" => (Task::Resume(task), output),
        _ => return Err(format!("命令或参数不正确\n\n{}", help()).into()),
    };
    let path = Path::new(output);
    validate_output(path)?;
    let config = resolved_config()?;
    let hub = RunningHub::new(
        config
            .api_key
            .ok_or("缺少 API Key，请运行 `dance-replacement config set api_key <你的API Key>`")?,
    )?;
    let task = match input {
        Task::Submit(id, video, image) => hub.submit_app(id, video, image)?,
        Task::Resume(task) => task.to_owned(),
    };
    eprintln!("{ACCENT}RunningHub 任务 ID{ACCENT:#}：{task}");
    hub.fetch(&task, config.output_node.as_deref(), path)?;
    println!("{SUCCESS}已保存{SUCCESS:#}：{output}");
    Ok(())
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
    use super::{metadata_video_id, parse_app_selection, read_download_records};
    use serde_json::json;

    #[test]
    fn parses_one_based_app_selection() {
        assert_eq!(parse_app_selection(" 2 ", 3).unwrap(), 1);
        assert!(parse_app_selection("0", 3).is_err());
        assert!(parse_app_selection("4", 3).is_err());
        assert!(parse_app_selection("first", 3).is_err());
    }

    #[test]
    fn reads_download_records_and_supports_douyin_ids() {
        let root = tempfile::tempdir().unwrap();
        let directory = root.path().join("download-1");
        std::fs::create_dir(&directory).unwrap();
        std::fs::write(directory.join("video.mp4"), b"video").unwrap();
        std::fs::write(
            directory.join("meta.json"),
            serde_json::to_vec(&json!({
                "aweme_id": "123",
                "author": {"nickname": "作者"},
                "desc": "舞蹈视频"
            }))
            .unwrap(),
        )
        .unwrap();

        let records = read_download_records(root.path()).unwrap();

        assert_eq!(records.len(), 1);
        assert_eq!(records[0].directory_id.as_deref(), Some("download-1"));
        assert_eq!(records[0].video_id.as_deref(), Some("123"));
        assert_eq!(
            metadata_video_id(&records[0].metadata).as_deref(),
            Some("123")
        );
        assert_eq!(records[0].size_bytes, 5);
    }
}
