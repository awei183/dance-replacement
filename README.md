# dance-replacement

直接把原视频和人物参考图交给 RunningHub 替换人物，无需生成动作描述或在本地抽帧。需要 Rust 2024 工具链。请在本地设置 `RUNNINGHUB_API_KEY`，不要把密钥写进仓库。

## CLI：注册 AI 应用

`replace <应用ID> <原视频> <人物图> <输出.mp4>` 的首参必须是本地 registry 中的应用 UUID 或纯数字 `remote_id`，不接受应用名称或 URL。先导入支持视频和图片输入、输出 MP4 的应用，再检查节点。将示例编号换成实际应用 ID：

```bash
cargo run -p rh-cli -- registry import https://www.runninghub.cn/ai-detail/2079168949203304450
cargo run -p rh-cli -- registry show 2079168949203304450
```

注册库默认为当前目录下的 `.rh/rh.sqlite3`。跨目录运行时，将 `RH_DATABASE_PATH` 设为同一数据库的绝对路径。`replace` 从注册库读取应用配置，不需要 Web 的工作流 ID 和输入节点。

## Web：准备工作流

在 RunningHub 工作台选择并验证 SCAIL-2 或 Wan2.2-Animate 的**人物替换**工作流。确认它以原视频和参考图为输入、输出 MP4，并在工作台设好替换模式、时长、帧率和音频选项。是否保留背景、音轨和完整动作取决于模板。

使用 `/workflow/` 页面中的工作流 ID，不是 `/ai-detail/` 的应用 ID。从工作台导出 API JSON，找到 `inputs.video` 和 `inputs.image` 所在节点的 ID。其余节点沿用工作流设置。参考 [RunningHub 工作流接入示例](https://www.runninghub.cn/runninghub-api-doc-cn/doc-8287342)。

以下配置仅用于 Web 提交工作流，请替换成实际值：

```bash
export RUNNINGHUB_WORKFLOW_ID='你的工作流ID'
export RUNNINGHUB_VIDEO_NODE='7'
export RUNNINGHUB_IMAGE_NODE='10'
```

## 运行

查看命令、参数和环境变量说明（`-h` 等同于 `--help`）：

```bash
cargo run -p dance-replacement -- --help
```

启动本地舞台控制台并自动打开浏览器：

```bash
cargo run -p dance-replacement -- web
```

仅使用有权上传和替换的素材。已有本地视频可跳过第一步。`replace` 会将两个文件上传到 RunningHub 并提交可能计费的任务。

```bash
cargo run -q -- douyin 'https://v.douyin.com/分享码/' dance.mp4
cargo run -q -- replace 2079168949203304450 dance.mp4 person.png result.mp4
```

`douyin` 会优先选择抖音页面提供的 `download_addr` 清晰播放地址，再回退到兼容用的 `play_addr`，并将抖音的 `playwm` 播放接口改为无水印的 `play` 接口。这样可避免下载链接自带的水印和作者片尾；若平台没有提供无水印源，则命令会回退到可用播放地址。

不指定输出文件时，抖音视频和作品元数据会保存到当前工作目录的 `downloads/douyin/<UUID>/video.mp4` 与 `meta.json`，目录会自动创建；指定第二个参数则使用指定视频路径，保持原有行为。

下载器会按 `4k`、`2k`、`1080p` 和页面原始档位的顺序尝试，始终优先请求作品能提供的最高清晰度；最终分辨率仍取决于作品上传源和抖音服务端。

`replace` 提交后会打印任务 ID。应用任务每 5 秒轮询一次，约 20 分钟后停止等待，不会取消远程任务。若超时、中断或下载失败，使用原任务 ID 继续获取结果，不要重复提交：

```bash
cargo run -q -- fetch '任务ID' result.mp4
```

`fetch` 使用任务 ID，不需要传应用 ID。存在多个视频输出时，可用 `RUNNINGHUB_OUTPUT_NODE` 指定成片节点。下载不会覆盖已有文件。若提交时未收到任务 ID，先检查 RunningHub 控制台，避免重复计费。

## RunningHub Rust CLI

工作区还包含 `rh` 命令和可复用的 Rust 客户端库。它们基于 [HM-RunningHub/RH_CLI](https://github.com/HM-RunningHub/RH_CLI) 重写，上游基准版本为 `0ed2b31`，遵循 [Apache-2.0](crates/rh-cli/LICENSE)。人物替换核心包通过该客户端完成工作流输入上传、任务提交、轮询和结果下载；`rh` 命令则覆盖账户检查、密钥配置、356 个标准模型端点、图片和视频快捷模型，以及 AI 应用列表/节点查询/运行。完整命令和库接口说明见 [rh-cli README](crates/rh-cli/README.md)。

密钥可通过参数、环境变量或本地配置提供，优先级依次为 `--api-key`、`RUNNINGHUB_API_KEY`、`~/.config/rh/config.toml`（Windows 使用 `%APPDATA%\rh\config.toml`），最后兼容读取 OpenClaw 配置。配置文件由 CLI 以仅当前用户可读写的权限创建。未指定输出目录时，结果默认写入启动命令的当前目录下的 `./rh-output`。

```bash
# 一次编译后运行 rh 子命令
cargo run -p rh-cli -- auth set-key YOUR_RUNNINGHUB_API_KEY
cargo run -p rh-cli -- registry path
cargo run -p rh-cli -- check
cargo run -p rh-cli -- model list --type video
cargo run -p rh-cli -- model run -e rhart-image-n-pro/text-to-image -p "a cute dog"
cargo run -p rh-cli -- image --model 1 -p "a cute dog"
cargo run -p rh-cli -- video --model 3 -p "a dancer in neon street" --duration 5
cargo run -p rh-cli -- app list --sort HOTTEST
cargo run -p rh-cli -- app info https://www.runninghub.cn/ai-detail/应用ID
cargo run -p rh-cli -- app run 应用ID --node "52:prompt=a dancer" --file "39:image=./person.png"

# 供脚本或 CI 读取 JSON
cargo run -p rh-cli -- --json model list --type image
cargo run -p rh-cli -- registry import https://www.runninghub.cn/ai-detail/应用ID
cargo run -p rh-cli -- registry list
cargo run -p rh-cli -- registry show 应用ID
```

也可安装独立可执行文件：`cargo install --path crates/rh-cli`。标准模型生成和应用运行会调用 RunningHub 服务，可能产生费用；`check`、列表和详情查询用于验证密钥及浏览能力。HTTP 行为、轮询、下载和错误处理的测试均使用本地 mock，不需要真实密钥或线上任务。

## 开发

`crates/cli` 提供人物替换命令，`crates/core` 编排 RunningHub 人物替换工作流并复用 `rh-cli` 客户端库，`crates/douyin` 负责公开视频下载，`crates/rh-cli` 同时提供 `rh` 命令和 RunningHub Rust 客户端库。

```bash
cargo test --workspace
cargo fmt --all --check
cargo clippy --workspace --all-targets --locked -- -D warnings
```

[MIT](LICENSE)
