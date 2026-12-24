# dance-replacement

面向 AI 智能体的舞蹈替换工作流项目。目前支持下载公开的抖音视频，尚未实现舞蹈替换功能。

## 快速开始

安装支持 Rust 2024 Edition 的 [Rust 工具链](https://www.rust-lang.org/tools/install)（1.85 或更高版本），在仓库根目录运行：

```bash
cargo run -q
```

预期输出：

```text
dance-replacement 0.1.0
```

## 下载抖音视频

将示例中的链接替换为你有权下载的公开视频链接：

```bash
cargo run -q -- douyin 'https://v.douyin.com/分享码/'
cargo run -q -- douyin 'https://www.douyin.com/video/视频ID' dance.mp4
```

默认保存为当前目录下的 `<视频ID>.mp4`，不会覆盖已有文件。仅使用公开分享页提供的播放地址，不支持需要登录或验证的作品。

后续分析程序也可以直接消费流，不必先把完整视频读入内存或保存为文件：

```rust,no_run
use std::io::Read;

let mut video = dance_replacement_douyin::open_video(
    "https://www.douyin.com/video/视频ID",
)?;
let mut chunk = [0; 64 * 1024];
loop {
    let bytes = video.read(&mut chunk)?;
    if bytes == 0 {
        break;
    }
    // 将 chunk[..bytes] 交给后续视频分析处理。
}
# Ok::<(), Box<dyn std::error::Error>>(())
```

## 工作区结构

根目录的 [Cargo.toml](Cargo.toml) 将 `crates/*` 下的包纳入 Cargo 工作区，统一管理版本号、Rust Edition 和许可证。

| 包 | 入口 | 职责 |
| --- | --- | --- |
| `dance-replacement` | [crates/cli/src/main.rs](crates/cli/src/main.rs) | 命令行程序入口 |
| `dance-replacement-core` | [crates/core/src/lib.rs](crates/core/src/lib.rs) | 为工作流核心逻辑预留的库，暂无公开 API |
| `dance-replacement-douyin` | [crates/douyin/src/lib.rs](crates/douyin/src/lib.rs) | 解析抖音分享页并流式下载视频 |

## 开发命令

在仓库根目录执行：

```bash
cargo build --workspace              # 构建所有包
cargo test --workspace               # 运行所有包的测试
cargo fmt --all --check              # 检查代码格式
cargo clippy --workspace -- -D warnings  # 将 Clippy 警告视为错误
```

## 许可证

[MIT](LICENSE)
