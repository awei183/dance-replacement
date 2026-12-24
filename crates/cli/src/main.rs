use std::{env, path::Path, process::ExitCode};

fn main() -> ExitCode {
    let args: Vec<_> = env::args().skip(1).collect();
    match args.as_slice() {
        [] => println!("{} {}", env!("CARGO_PKG_NAME"), env!("CARGO_PKG_VERSION")),
        [cmd, link] | [cmd, link, _] if cmd == "douyin" => {
            let output = args.get(2).map(Path::new);
            match dance_replacement_douyin::download(link, output) {
                Ok(path) => println!("已保存：{}", path.display()),
                Err(err) => {
                    eprintln!("下载失败：{err}");
                    return ExitCode::FAILURE;
                }
            }
        }
        _ => {
            eprintln!("用法：dance-replacement douyin <分享链接> [输出文件.mp4]");
            return ExitCode::from(2);
        }
    }
    ExitCode::SUCCESS
}
