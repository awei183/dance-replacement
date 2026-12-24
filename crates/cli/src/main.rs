use dance_replacement_core::{RunningHub, Workflow};
use std::{env, error::Error, path::Path, process::ExitCode};

fn required(name: &str) -> Result<String, String> {
    env::var(name)
        .ok()
        .filter(|v| !v.trim().is_empty())
        .ok_or_else(|| format!("请设置 {name}"))
}

fn run(args: &[String]) -> Result<(), Box<dyn Error>> {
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
        _ => return Err("用法：dance-replacement douyin <分享链接> [输出文件.mp4]\n  dance-replacement replace <原视频> <人物图> <输出.mp4>\n  dance-replacement fetch <任务ID> <输出.mp4>".into()),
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

fn main() -> ExitCode {
    match run(&env::args().skip(1).collect::<Vec<_>>()) {
        Ok(()) => ExitCode::SUCCESS,
        Err(err) => {
            eprintln!("{err}");
            ExitCode::FAILURE
        }
    }
}
