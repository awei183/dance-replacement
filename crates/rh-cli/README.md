# RH CLI

`rh` 提供 RunningHub Rust 命令行工具和可复用客户端库。命令行可配置密钥、选择模型、提交任务、轮询状态、下载结果，并为脚本提供 JSON 输出；客户端库供工作区内的其他包复用上传、任务提交、轮询和下载逻辑。它支持标准模型 API、图片/视频快捷命令和社区 AI 应用。

本包依据 [HM-RunningHub/RH_CLI](https://github.com/HM-RunningHub/RH_CLI) 的命令与功能设计实现，模型目录和许可证来自上游基准版本 `0ed2b31`。许可证为 [Apache-2.0](LICENSE)。

## 特性

- 标准模型：随包附带 356 个 image、video、audio、3d 和 text 端点定义；支持按任务自动选择端点。
- 快捷命令：`rh image` 提供 5 个常用图片模型，`rh video` 提供 8 个常用视频模型。
- AI 应用：列出应用、查看可修改节点、上传文件、运行工作流并下载结果。
- 媒体处理：小于 5 MiB 的普通本地图片可编码为 data URI；较大文件、视频/音频输入、多图片和 AI 应用文件会上传。远程 URL 会直接传递给模型。
- 任务处理：自动轮询任务结果，重试短暂网络错误，并将余额不足、任务失败、超时等转换为可读错误。
- 脚本支持：主要命令接受全局 `--json`，生成结果使用统一的 JSON 结构。
- 安全处理：配置文件仅当前用户可读写；错误详情会脱敏 API Key，写入注册库的字符串也会检查当前密钥。
- 本地注册库：使用带显式迁移的 SQLite 保存应用、节点参数和执行记录，不保存 API Key。

## 安装

需要 Rust 2024 Edition 工具链。从仓库根目录安装：

```bash
cargo install --path crates/rh-cli
rh --help
```

开发时可直接用 Cargo 运行：

```bash
cargo run -p rh -- --help
```

## 快速开始

配置 RunningHub API Key，检查账户，再提交第一个图片任务：

```bash
rh auth set-key YOUR_RUNNINGHUB_API_KEY
rh check
rh image --prompt "一只戴着宇航头盔的柴犬，3D 渲染" --model 1
```

生成及 AI 应用任务可能产生费用。运行前请确认模型、输入、参数和账户余额。

## 配置

### API Key

可用 `rh auth set-key` 保存密钥，也可写入当前目录的 `.dance-replacement.toml`，或为单次命令传入 `--api-key`：

```bash
rh auth set-key YOUR_RUNNINGHUB_API_KEY
rh auth show
rh --api-key YOUR_RUNNINGHUB_API_KEY check
```

CLI 按以下顺序选取第一个有效密钥：

| 优先级 | 来源 |
| --- | --- |
| 1 | `--api-key` |
| 2 | 当前目录 `.dance-replacement.toml` 中的 `api_key` |
| 3 | 用户配置 `dance-replacement/config.toml` 中的 `api_key` |
| 4 | 旧版 `~/.config/rh/config.toml` 中的 `api_key` |

用户配置文件位于 Unix 系统的 `${XDG_CONFIG_HOME:-~/.config}/dance-replacement/config.toml`，Windows 为 `%APPDATA%\dance-replacement\config.toml`。`rh auth show` 只显示密钥前缀，不显示完整密钥。由于命令行参数可能出现在 Shell 历史或进程参数中，日常使用建议填写配置文件；不要提交含密钥的文件。

### 输出目录

不指定输出目录时，默认写入运行命令时的当前目录下的 `./rh-output`。可用 `--output-dir` 或配置文件中的 `output_dir` 覆盖。优先级从高到低依次为命令行、工作目录配置、用户配置、默认值。

```bash
rh auth set-output-dir ./output
rh --output-dir ./out image --prompt "a cat" --model 1
```

### 注册库路径

本地注册库默认位于当前目录的 `.rh/rh.sqlite3`。可用 `--database` 或配置文件中的 `database_path` 覆盖，优先级从高到低为命令行、工作目录配置、用户配置、默认路径。

```bash
rh registry path
rh --json registry path
rh --database ./project.sqlite3 registry path
```

任何命令首次运行时都会初始化尚不存在的目录和数据库，启用 WAL 与外键，并执行未应用的显式迁移；`registry path` 还会报告当前实际路径。API Key 继续由现有配置系统管理，不会写入注册库。

### 导入和查看本地应用

`registry import` 从 RunningHub AI 应用 URL 解析远程 ID，读取远程节点定义并写入当前注册库。未指定 `--name` 时使用远程应用名称；重复导入同一远程应用或同名应用会更新原记录并保留本地 UUID。

```bash
rh registry import https://www.runninghub.cn/ai-detail/2079168949203304450 \
  --name 动作替换 \
  --description "把原视频中的人物替换成参考图人物"

rh registry list
rh registry list --json
rh registry show 动作替换
rh registry show 动作替换 --json
```

`registry show` 可按本地 UUID、应用名称或远程应用 ID 查询，并显示每个节点的 `node_id`、`field_name`、类型、媒体种类、说明、应用默认值 `default_value` 和远端当前值 `remote_default`。`rh app run` 可直接使用稳定的本地名称；原有的远程应用 ID、详情 URL 和 API URL 继续兼容。已注册应用还会应用本地默认参数并保存执行历史。

### 刷新、软删除和并发限制

远端应用更新后，可重新读取节点定义。仍然存在的节点会更新类型和说明，同时保留本地名称与默认参数；远端已删除的节点会被标为 `active: false`，历史执行记录保持不变。

```bash
rh registry refresh 动作替换
rh registry refresh 动作替换 --json
```

`registry delete` 只软删除应用，不删除参数或执行历史；删除后的应用不能执行，恢复后可继续使用原配置和并发上限。

```bash
rh registry delete 动作替换
rh registry restore 动作替换
```

同一应用默认只允许一个 `pending`、`submitted` 或 `running` 执行，避免重复提交产生额外费用。可持久调整上限，也可通过 `app run --max-concurrency` 只覆盖当次执行。异步任务经 `rh task status` 或 `rh task fetch` 更新为完成或失败后会释放名额。

```bash
rh registry set-concurrency 动作替换 --max-concurrency 2
rh app run 2079168949203304450 --max-concurrency 3
```

### 参数校验与单次覆盖

导入后的参数可通过 `set-default` 保存默认值，也可通过 `set-param` 声明必填和 `select` 允许值。缺少必填参数、类型错误或非法选择值会在上传和提交 RunningHub 之前失败。

```bash
rh registry set-default 动作替换 --param prompt="dance on a rooftop"
rh registry set-param 动作替换 mode --required true --choice fast --choice quality

# 清除应用默认值，回退到 RunningHub 节点的远端当前值
rh registry set-default 动作替换 --param prompt=null
```

已注册应用的 `app run` 支持视频/图片快捷参数、重复的通用参数和本次 JSON 参数对象。优先级从高到低为：直接节点/文件选项、快捷参数与 `--param`、`--json-params`、应用默认值、远端当前值。

```bash
rh app run 动作替换 \
  --json-params '{"prompt":"from json"}' \
  --param prompt="from cli" \
  --video ./dance.mp4 \
  --image ./person.png
```

`--video` 和 `--image` 只匹配导入时标记为对应媒体种类的活动节点，不会回退到其他文件节点；图片数量超过图片节点数量时会直接报错。命令行、JSON、快捷参数和应用默认值中的本地文件会在提交前上传，缺失的本地文件会在提交前报错；只有远端定义的默认文件名会原样透传。

执行历史在 `input_parameters.parameters` 中保留原始值、值来源和本地文件路径及大小，并在 `input_parameters.nodes` 中保留上传后最终提交的节点值。可用 `registry show` 查看友好参数名及节点映射。

### 全局选项

| 选项 | 作用 |
| --- | --- |
| `--api-key <KEY>` | 为单次调用指定 API Key |
| `--output-dir <PATH>` | 覆盖默认输出目录 |
| `--database <PATH>` | 覆盖默认注册库路径 |
| `--json` | 输出机器可读 JSON |
| `-v`, `--verbose` | 将 HTTP 状态和任务轮询信息写入 stderr |
| `--version` | 显示版本 |

## 命令

| 命令 | 作用 |
| --- | --- |
| `rh check` | 验证 API Key 并查询余额 |
| `rh auth set-key/show/set-output-dir` | 管理密钥和默认输出目录 |
| `rh model list/info/run` | 浏览、查看和运行标准模型端点 |
| `rh image` | 使用快捷图片模型进行文生图或图生图 |
| `rh video` | 使用快捷视频模型进行文生视频或图生视频 |
| `rh app list/info/run` | 浏览和运行社区 AI 应用 |
| `rh registry path/import/list/show/params/history/refresh` | 查看注册库、应用详情、参数、历史和刷新结果 |
| `rh registry set-default/set-param` | 设置参数默认值、必填状态和选择值 |
| `rh registry delete/restore/set-concurrency` | 软删除、恢复应用并设置并发上限 |

所有选项可通过对应帮助查看，例如 `rh model run --help` 或 `rh app run --help`。

## 标准模型

模型端点目录随包发布，不需要 API Key 即可列出和查看。该目录是上游 `0ed2b31` 中的快照，不会自动跟随 RunningHub 在线目录更新。

```bash
# 浏览端点
rh model list --type video
rh model list --task image-to-video

# 查看端点参数
rh model info rhart-image-n-pro/text-to-image

# 按端点提交文生图
rh model run \
  --endpoint rhart-image-n-pro/text-to-image \
  --prompt "a cute dog" \
  --output ./dog.png

# 按任务从目录选择排名靠前的端点
rh model run --task text-to-image --prompt "a cute dog"

# 图生图
rh model run \
  --endpoint rhart-image-n-pro/edit \
  --prompt "把背景换成海滩" \
  --image ./photo.png
```

`--image`、`--video`、`--audio` 和 `--param KEY=VALUE` 可重复。附加参数按端点参数定义转换为布尔值、整数或浮点数；未知参数保持字符串。运行前可用 `rh model info <endpoint>` 查看端点支持的参数。

## 图片和视频快捷命令

快捷菜单包含以下精选模型：

| 编号 | 图片模型 |
| --- | --- |
| 1 | 全能图片 PRO |
| 2 | 全能图片 V2 |
| 3 | 悠船 v7 |
| 4 | GPT Image 2 |
| 5 | Seedream v5 |

| 编号 | 视频模型 |
| --- | --- |
| 1 | 全能视频 V3.1 Fast |
| 2 | 全能视频 X |
| 3 | 可灵 v3.0 Pro |
| 4 | 全能视频 V3.1 Pro |
| 5 | Vidu Q3 Pro |
| 6 | 全能视频 S |
| 7 | 海螺 Hailuo |
| 8 | Seedance 2.0 |

交互终端中未指定 `--model` 时显示菜单。可用编号、名称或别名直接选择。非交互终端和 JSON 模式未指定模型时默认选择第一个。

```bash
# 交互选择，或以 --model 直接选择
rh image --prompt "赛博朋克城市"
rh image --model 2 --prompt "a product photo of headphones" --output ./headphones.png
rh image --model "GPT Image 2" --prompt "remove the person" --image ./input.png

rh video --prompt "猫在阳光花园里奔跑"
rh video --model 3 --prompt "a dancer in neon street" --duration 5
rh video --model Seedance --prompt "a realistic travel vlog" --param resolution=1080p
```

`rh image` 和 `rh video` 都需要 `--prompt`。`rh video` 支持 `--duration`；模型额外参数可用重复的 `--param` 指定。

## AI 应用

先列出应用或查看应用节点，再按节点 ID 和字段修改参数。`rh app info` 接受 Web App ID 或完整的 `/ai-detail/` 链接。

```bash
# 浏览应用；排序值为 RECOMMEND、HOTTEST 或 NEWEST
rh app list --sort HOTTEST --size 5 --days 7

# 查看应用可修改的节点
rh app info https://www.runninghub.cn/ai-detail/1877265245566922800

# 修改文本节点并上传图片
rh app run 1877265245566922800 \
  --node "52:prompt=a girl dancing" \
  --file "39:image=./photo.jpg" \
  --instance-type plus \
  --output ./result.png
```

`--node "nodeId:fieldName=value"` 用于设置节点字段；`--file "nodeId:fieldName=/path/to/file"` 会先上传本地文件，再将 RunningHub 返回的文件名写入节点。两个选项都可重复。应用运行会获取节点信息、应用修改、上传文件、提交任务、轮询并下载结果。实例类型默认为 `default`，也可设为 `plus`。

已注册应用不指定 `--output` 时，结果默认保存到 `rh-output/<应用名>/<任务 ID>/`。`--output` 指定文件或目录时覆盖该默认布局；异步任务提交后可用 `rh task status <任务 ID>` 查询、用 `rh task fetch <任务 ID>` 下载，`task fetch` 会从注册库恢复应用名称并沿用同一输出布局。

## JSON 和输出

`--json` 是全局选项，可放在命令前或子命令后：

```bash
rh --json check
rh --json model list --task text-to-image
rh app list --sort NEWEST --json
```

账户检查输出类似：

```json
{
  "status": "ready",
  "key_prefix": "abcd****",
  "key_source": "env",
  "balance": "12.5",
  "currency": "CNY",
  "coins": "1200",
  "running_tasks": "0",
  "api_type": "SHARED"
}
```

生成命令的统一结果结构：

```json
{
  "files": ["/home/user/project/rh-output/result.png"],
  "texts": [],
  "cost": "0.5",
  "duration": 14,
  "task_id": "1899999999999999999"
}
```

Shell 脚本可用 `jq` 读取生成文件路径：

```bash
path=$(rh --json image --model 1 --prompt "a cat" | jq -r '.files[0]')
printf '生成完成：%s\n' "$path"
```

不指定全局 `--output-dir` 时，默认输出目录为当前目录下的 `./rh-output`。不指定命令级 `--output` 时，结果保存在该输出目录；指定文件路径时使用该文件名，指定目录时使用默认文件名。多文件结果会追加 `_1`、`_2` 等序号。下载的 QuickTime MOV 文件会尝试修补 `ftyp` 头以改善播放器兼容性。

## 媒体处理和费用

本地媒体文件小于 5 MiB 时，标准模型通常以内联 data URI 传递图片；超过限制的文件会上传。图生视频、多图片、视频/音频输入以及 AI 应用文件会走上传流程。HTTP/HTTPS URL 会直接传给模型。AI 应用和标准模型的文件上传接口不同，由 CLI 按命令类型选择。

模型生成和应用运行会调用 RunningHub，可能产生费用。任务默认每 5 秒查询一次，单次最长等待 1200 秒；短暂轮询失败会重试，连续网络失败会停止并报告。超时或断开等待不会取消远程任务。

## 错误处理

错误以非零退出码返回，并将包含 `error`、`message` 和 `detail` 的 JSON 写入 stderr；成功结果写入 stdout。常见错误包括：

| 错误码 | 含义 | 建议 |
| --- | --- | --- |
| `NO_API_KEY` | 未找到有效密钥 | 执行 `rh auth set-key` 或填写 `.dance-replacement.toml` |
| `AUTH_FAILED` | 密钥无效或请求未授权 | 检查密钥是否正确、有效 |
| `INSUFFICIENT_BALANCE` | 余额不足 | 检查余额或 RunningHub 套餐 |
| `ENDPOINT_NOT_FOUND` | 端点不在内置目录 | 使用 `rh model list` 查看当前随包目录 |
| `INVALID_PARAM` | 模型附加参数格式错误 | 使用 `--param key=value` |
| `INVALID_NODE_ARG` | 应用节点参数格式错误 | 使用 `nodeId:fieldName=value` |
| `TASK_FAILED`、`TASK_TIMEOUT` | 任务失败或等待超时 | 检查错误详情和输入后再提交 |
| `UPLOAD_FAILED`、`DOWNLOAD_FAILED` | 媒体上传或结果下载失败 | 检查文件、网络和输出目录 |

CLI 会在错误详情中脱敏 API Key。为了避免密钥出现在 Shell 历史或进程参数中，建议优先使用配置文件或环境变量，不要将真实密钥粘贴到共享日志。

## Rust 客户端库

Cargo 包 `rh` 同时生成名为 `rh_cli` 的 Rust 库。工作区内的 `dance-replacement-core` 使用该库处理 RunningHub 请求；工作流节点映射、输出视频筛选和 MP4 文件校验由核心包负责。

`rh_cli::api::Client` 提供以下工作流操作：

| 方法 | 行为 |
| --- | --- |
| `Client::workflow_input` | 上传本地文件并返回 RunningHub 文件名 |
| `Client::submit_workflow` | 提交工作流 ID 和节点输入，返回任务 ID |
| `Client::workflow_outputs` | 轮询任务并返回工作流输出响应 |
| `Client::download_workflow_output` | 通过 HTTPS 下载结果，返回可流式读取的响应体 |

这些调用使用构造客户端时提供的 API Key。工作流任务可能产生费用；`workflow_outputs` 最长等待 1 小时，超时后可使用任务 ID 再次查询。下载方法只接受 HTTPS URL，调用方应自行选择目标输出并处理文件保存。

下列代码展示创建客户端并上传输入文件：

```rust
use rh_cli::{Result, api::Client};
use std::path::Path;

fn upload_person(api_key: &str) -> Result<String> {
    let client = Client::new(api_key, false)?;
    client.workflow_input(Path::new("./person.png"))
}
```

更多端到端操作示例见仓库根目录的[人物替换指南](../../README.md)。

## 与上游的差异

Rust 版沿用上游命令分组和 API 工作流，但终端输出使用纯文本/JSON，不包含 Rich 表格和状态动画。图片/视频菜单、节点说明和标准模型能力目录以随包版本为准；更新目录时需同步上游数据并重新验证端点。

## 开发与测试

从仓库根目录运行包内离线测试和静态检查：

```bash
cargo test -p rh
cargo clippy -p rh --all-targets --all-features --locked -- -D warnings
```

测试使用本地模拟 HTTP 服务，不需要 API Key，也不会提交线上任务。
