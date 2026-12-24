# dance-replacement

面向 AI 智能体的舞蹈替换工作流项目。目前仅完成 Rust 多包骨架，命令行程序只输出名称和版本号，尚未实现舞蹈替换功能。

## 快速开始

安装支持 Rust 2024 Edition 的 [Rust 工具链](https://www.rust-lang.org/tools/install)（1.85 或更高版本），在仓库根目录运行：

```bash
cargo run -q
```

预期输出：

```text
dance-replacement 0.1.0
```

## 工作区结构

根目录的 [Cargo.toml](Cargo.toml) 将 `crates/*` 下的包纳入 Cargo 工作区，统一管理版本号、Rust Edition 和许可证。

| 包 | 入口 | 职责 |
| --- | --- | --- |
| `dance-replacement` | [crates/cli/src/main.rs](crates/cli/src/main.rs) | 命令行程序入口 |
| `dance-replacement-core` | [crates/core/src/lib.rs](crates/core/src/lib.rs) | 为工作流核心逻辑预留的库，暂无公开 API |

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
