# dance-replacement

给定一段原视频和一张人物参考图，`dance-replacement` 将素材上传到 RunningHub，替换视频中的人物并下载 MP4 成片。

## 用一句话安装和配置

在仓库中打开支持技能的助手，发送这条提示词即可使用[安装技能](skills/dance-replacement-setup/SKILL.md)。

> 请用 $dance-replacement-setup 下载并安装 dance-replacement，沿用已有配置和默认模特，检查 RunningHub 是否可用。缺少密钥时引导我在本机输入。

安装技能优先复用兼容的 CLI，否则从 GitHub 最新 Release 下载对应平台的发布包并校验，不需要 Python 或 Rust。安装后会逐项展示配置默认值并允许修改；没有适配包时会告知用户，不会从源码构建。可在提示词中附上要导入的 RunningHub 应用 ID 或 URL。

### DeepSeek Harness 插件

插件为 DSH 提供 `dance-replacement-cli` 技能、`dance_replacement_cli` 工具和会话顶部的“舞蹈替换”视图：可从 GitHub Release 下载并校验安装 CLI、初始化工作目录配置，并展示二进制、配置和本地资源。需要已安装 DeepSeek Harness，并在 shell 中可用 `dsh` 和 `pnpm`。

```bash
dsh plugin --profile web add 'github:awei183/dance-replacement#path:/plugins/dsh-dance-replacement-cli'
```

重启 `web` profile 后，在相关会话中打开顶部的“舞蹈替换”标签，或调用 `/dance-replacement-cli`。该标签会在工作区包含 `.dance-replacement.toml` 或属于本项目仓库时自动出现，其他会话不显示。插件同时提供 `dance-replacement-cli` 和 `dance-replacement-setup` 技能；后者用于逐项引导安装和配置。输入框的 `/` 指令菜单还提供 `/dance-cli-status`、`/dance-cli-install`（覆盖需加 `--overwrite`）和 `/dance-cli-init`。执行 `/dance-cli-install` 时还会为当前项目安装 DSH 项目技能 `.dsh/skills/dance-replacement-cli/SKILL.md` 和 `.dsh/skills/dance-replacement-setup/SKILL.md`；`/dance-cli-init` 初始化后会列出当前配置、来源和修改指引。插件只显示脱敏的 API Key，不修改 PATH，也不会上传素材或提交可能计费的 RunningHub 任务；密钥仍需在本机终端配置。每次任务提交前都应确认应用、素材、输出路径和费用。卸载命令：

```bash
dsh plugin --profile web remove dsh-dance-replacement-cli
```

安装后从源码开始，请先安装 Rust 2024 工具链，然后在仓库根目录执行以下命令。`cargo run --` 运行人物替换工具，`cargo run -- rh` 进入 RunningHub CLI。

<a id="运行必要条件"></a>

### 1. 配置并检查密钥

主 CLI 与 `rh` 共用密钥。把仓库根目录的 `.dance-replacement.toml.example` 复制为 `.dance-replacement.toml`，填入 `api_key`，或使用 `rh auth set-key` 保存到用户配置。真实配置文件已被 Git 忽略。

```bash
cargo run -- rh check
```

<a id="cli注册-ai-应用"></a>

### 2. 注册并检查 AI 应用

将示例 ID 换成你要使用的应用 ID。导入后，用 `registry show` 确认应用有视频和图片输入节点，并在 RunningHub 确认它能输出 MP4。

```bash
APP_ID=2079168949203304450
cargo run -- rh registry import "https://www.runninghub.cn/ai-detail/$APP_ID"
cargo run -- rh registry show "$APP_ID"
```

注册库默认位于当前目录的 `.rh/rh.sqlite3`。跨目录运行时，在各自的 `.dance-replacement.toml` 中将 `database_path` 指向同一个数据库的绝对路径。

### 3. 替换人物并下载成片

准备原视频 `dance.mp4` 和参考图 `person.png`。`replace` 会提交任务，可能产生费用。首个参数只接受已注册应用的数字 ID 或本地 UUID，不接受名称或 URL。

```bash
cargo run -- replace "$APP_ID" dance.mp4 person.png result.mp4
```

终端会打印任务 ID。程序最多等待 20 分钟，成功后将成片保存为 `result.mp4`。输出目录必须已存在，文件名不能与已有文件重复。

<a id="运行"></a>

## 按任务 ID 下载成片：`fetch`

等待超时或下载中断时，用上一步打印的**任务 ID** 继续下载。`fetch` 不会重新提交任务，也不需要应用 ID。

```bash
cargo run -- fetch '任务ID' result.mp4
```

如果任务有多个视频输出，先在 `.dance-replacement.toml` 中设置 `output_node` 指向成片节点。若未收到任务 ID，先到 RunningHub 控制台确认任务是否已创建，避免重复计费。

## 下载抖音原视频：`douyin`

将分享链接替换为实际地址。以下两种保存方式任选一种：

```bash
# 指定视频路径，可直接作为 replace 的原视频
cargo run -- douyin 'https://v.douyin.com/分享码/' dance.mp4

# 自动创建 downloads/douyin/<UUID>/，保存 video.mp4 和 meta.json
cargo run -- douyin 'https://v.douyin.com/分享码/'
```

下载器依次尝试 `4k`、`2k`、`1080p` 和页面原始档位。实际分辨率取决于上传源和抖音提供的版本。

## 下载与管理视频：`download`

`download` 的下载行为与 `douyin` 一致，下载完成后会直接打印视频 ID、文件路径、大小以及完整作品元数据；加 `--json` 可输出 JSON。默认下载记录保存在 `downloads/douyin`，可以通过配置文件中的 `download_dir` 修改目录。自动下载产生的目录 UUID 和抖音作品 ID 都可以作为视频 ID。

```bash
# 下载抖音视频并输出详细信息（自动保存到 downloads/douyin/<UUID>/）
cargo run -- download 'https://v.douyin.com/分享码/'
cargo run -- download 'https://v.douyin.com/分享码/' dance.mp4 --json

# 列出和查看已下载视频
cargo run -- download list
cargo run -- download list --json
cargo run -- download show 7722606386525244722
cargo run -- download show 1d939e5b-05b2-47bc-9845-fd711f52173d --json
```

`download list` 会列出目录 ID、抖音作品 ID、文件大小和视频路径。`download show` 会显示视频路径、文件大小以及 `meta.json` 中保存的完整抖音作品信息。指定输出路径下载时不会生成 `meta.json`（JSON 中 `id` 和 `metadata_path` 为 `null`）。

## 一键完成下载和舞蹈替换：`dance`

如果已经导入一个或多个 RunningHub AI 应用，可以用 `dance` 串起下载、选择应用、提交替换和下载成片。省略应用 ID 时，命令会列出已注册且启用的应用让你选择；省略输出路径时，结果保存为本次下载目录中的 `result.mp4`。

```bash
# 交互选择已注册的应用
cargo run -- dance 'https://v.douyin.com/分享码/' person.png

# 直接指定应用 ID 和输出路径
cargo run -- dance 'https://v.douyin.com/分享码/' person.png "$APP_ID" result.mp4
```

这条命令会先把抖音原视频保存到 `downloads/douyin/<UUID>/video.mp4`，再使用注册库中的应用提交任务。它仍然可能产生 RunningHub 费用，任务 ID 会在终端打印。

## RunningHub Rust CLI — `rh`

需要自行指定节点、管理应用或调用标准模型时，使用 `dance-replacement rh`。它与独立的 `rh` 命令共用子命令、选项和配置。运行应用和生成图片、视频可能产生费用。默认输出目录为 `./rh-output`。

```bash
cargo run -- rh --help
cargo run -- rh app run --help
```

### 查询远程应用与本地注册库

```bash
cargo run -- rh app list --sort HOTTEST
cargo run -- rh app info "$APP_ID"
cargo run -- rh registry path
cargo run -- rh registry list
```

### 自定义应用输入

`app run` 可通过 `--node` 设置字段，通过 `--file` 上传文件。以下示例适用于接收提示词和图片的应用，请按应用详情替换应用 ID、节点编号和字段名。

```bash
cargo run -- rh app run '应用ID' --node '52:prompt=a dancer' --file '39:image=./person.png'
```

### 查询和运行标准模型

```bash
cargo run -- rh model list --type video
cargo run -- rh --json model list --type image
cargo run -- rh model run -e rhart-image-n-pro/text-to-image -p 'a mountain lake'
cargo run -- rh image --model 1 -p 'a mountain lake'
cargo run -- rh video --model 3 -p 'a dancer in neon street' --duration 5
```

也可以用 `cargo run -p rh --` 运行独立入口，或执行 `cargo install --path crates/rh-cli` 安装 `rh`。密钥优先级、应用参数、执行历史和 JSON 输出详见 [RH CLI 文档](crates/rh-cli/README.md)。

## 统一配置：`config`

配置文件优先读取当前工作目录的 `.dance-replacement.toml`，再读取家目录的 `dance-replacement/config.toml`。命令行显式选项优先于配置文件，API Key 没有默认值，其余配置都有默认值。可从根目录的 [配置示例](.dance-replacement.toml.example)开始。

```bash
cargo run -- config set api_key '你的 RunningHub API Key'
cargo run -- config set output_dir ./rh-output
cargo run -- config set download_dir ./downloads/douyin
cargo run -- config show
cargo run -- config get database_path
cargo run -- config doctor
```

`config set` 默认写入当前工作目录配置。加 `--global` 写入家目录配置。`config show` 会显示配置来源并脱敏 API Key，`config get api_key --raw` 才会输出完整密钥。`config doctor` 会检查 API Key、路径和人物参考图，并在关键配置缺失时给出下一步命令。

支持的配置项包括 `api_key`、`output_dir`、`database_path`、`download_dir`、`output_node` 和 `person_image`。默认值分别是 `rh-output`、`.rh/rh.sqlite3`、`downloads/douyin`、空输出节点和内置人物图。

## 默认人物参考图：`model`

程序内置了默认人物参考图。`dance` 省略人物图参数时会使用它。也可以指定自己的图片，或把内置图片导出到指定路径。

```bash
cargo run -- model show
cargo run -- model set ./person.png
cargo run -- model get ./model.jpeg
cargo run -- dance 'https://v.douyin.com/分享码/'
```

`model set` 会把当前图片路径写入工作目录配置。`model get` 不带输出路径时显示当前图片路径，带输出路径时复制图片。内置图片会随 CLI 二进制打包。

## 开发

本地模拟 RunningHub 时，先运行 `cargo run -p rh-mock`，再按服务提示在本地配置文件填写测试密钥和地址，然后用 `cargo run -- rh check` 确认 `api_type` 为 `MOCK`。参见[本地联调文档](crates/rh-mock/README.md)。

`crates/cli` 提供命令行入口。`crates/core` 编排人物替换流程，复用 `crates/rh-cli` 的 RunningHub 客户端。`crates/douyin` 负责下载公开视频。

```bash
cargo run -- --help
cargo run -- rh --help
cargo run -p rh -- --help
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
```

## 发布

在 Apple 芯片 Mac 上安装 Rust stable，核对根目录 `Cargo.toml` 中的版本，在准备发布的提交上执行：

```bash
node scripts/package.mjs
```

在 GitHub 手动创建 Release，选择与本机打包相同的提交作为标签目标，上传 `target/packages/dance-replacement-macos-arm64.zip`，然后点击 **Publish release**。

发布后，GitHub Actions 自动构建 macOS Intel 和 Windows x64。两者都通过 `--help` 检查后，工作流将两个 x64 ZIP 上传到同一个 Release。重跑只替换同名 x64 附件，不改动 ARM64 包。仅推送标签或保存草稿不会触发构建。

[MIT](LICENSE)
