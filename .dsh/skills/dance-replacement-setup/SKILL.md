---
name: dance-replacement-setup
description: "用户想下载、安装、初始化或修复 dance-replacement CLI 时使用。从 GitHub Release 安装，逐项引导配置并检查 RunningHub 状态，无需 Python 或 Rust。"
disable-model-invocation: true
metadata:
  managed-by: dsh-dance-replacement-cli
---

# 安装和配置 dance-replacement

用户说「帮我装好舞蹈替换 CLI」时，用当前 agent 可用的终端、文件或下载工具执行；不要求用户安装 Python、Rust 或从源码构建。沿用用户指定的工作目录，缺省用当前目录。用户只需要说明时，给出对应平台的步骤即可。

## 下载与安装

1. 告知用户安装位置默认是 macOS/Linux 的 `~/.local/bin` 或 Windows 的 `%LOCALAPPDATA%\Programs\dance-replacement\bin`，允许输入其他用户目录；复用 PATH 或所选目录中已安装且 `--help` 包含 `config`、`model`、`dance`、`rh` 的 CLI。用户要求更新时仍下载最新 Release。不要覆盖已有文件，更新时先征得覆盖许可。
2. 检测操作系统与架构，从 `https://api.github.com/repos/awei183/dance-replacement/releases/latest` 读取最新正式 Release 的资产地址，选择 `dance-replacement-macos-arm64.zip`、`dance-replacement-macos-x64.zip` 或 `dance-replacement-windows-x64.zip`。用 agent 可用的 HTTP/终端工具下载；仅信任 `https://github.com/awei183/dance-replacement/releases/download/` 下的资产。按 GitHub API 提供的 `sha256:` digest 校验下载文件；缺少摘要时说明无法校验，让用户决定是否继续。解压到临时目录，仅安装包内的 `dance-replacement` 或 `dance-replacement.exe`，验证 `--help` 包含上述命令后再放入选定目录。保持工作目录不变，不覆盖用户原有文件。
3. 平台无对应资产、下载失败、校验失败或命令不兼容时停止安装并报告具体原因与 Release 页面 `https://github.com/awei183/dance-replacement/releases/latest`；不要转为 Cargo/源码安装。Linux 仅在 Release 实际提供匹配资产时才安装。没有下载或终端能力时提供该平台的手工下载、解压、校验与安装步骤，不声称已经安装。
4. 后续始终用已验证的可执行文件绝对路径执行命令，下文简写为 `dance-replacement`。若不在 PATH，优先给出绝对路径；用户同意更改环境时才将安装目录加入用户级 PATH，并在新终端验证。二进制安装目录只存程序，不作为配置目录。

## 逐项引导配置

配置统一保存到**启动安装流程时 agent 的当前工作目录**下的 `.dance-replacement.toml`，与 CLI 二进制安装位置分开。所有 CLI 命令都通过 `cwd` 指向该工作目录执行；不要切换到二进制目录，也不要使用 `--global`。

先在该目录运行 `config show --json` 和 `model show --json`，展示当前有效值与来源，并确认 `files.workdir` 是 `<agent工作目录>/.dance-replacement.toml`。逐项询问用户保留当前有效值还是输入新值，给出下列默认值。将最终有效的非密钥配置写入工作目录文件，即使值来自用户级配置也要写入，以免依赖全局设置。用户跳过表示保留当前有效值并将其落到工作目录文件；没有有效值且用户跳过时使用默认值。仅 `api_key` 可以留空。

- `download_dir`：默认 `downloads/douyin`。
- `output_dir`：默认 `rh-output`。
- `database_path`：默认 `.rh/rh.sqlite3`。
- `output_node`：默认自动选择；有当前有效值时将该值写入工作目录配置，无值时不写。
- `person_image`：默认 `builtin` 内置人物图；将当前有效路径或 `builtin` 写入工作目录配置。自定义图片先检查文件，再用 `config set person_image <路径>` 保存。
- `api_key`：只向用户显示是否已设置及来源，不显示密钥内容。当前密钥若已来自工作目录文件，可原样保留。若密钥来自用户级或旧配置，用户选择保留时也需请其在**自己的交互终端**隐藏输入并重新保存到工作目录；否则会继续依赖全局密钥。新增或更换密钥同样使用隐藏输入，再执行 `config set api_key "$key"`，立即清除临时变量。Windows 使用 PowerShell 安全输入。不要让用户在聊天里粘贴密钥，也不要把明文写进命令文本、脚本、日志或 agent 工具参数。若 agent 不能安全代为输入，给出本机步骤并等待用户完成后继续。CLI 目前通过命令参数接收密钥，进程运行期间本机其他进程可能观察到参数。

每项都用 `config set <键> <值>` 在 agent 工作目录写入；路径值优先保存为绝对路径。完成后重新运行 `config show --json` 和 `model show --json`，确认 `files.workdir` 指向 agent 工作目录，所有已设置项的 `source` 为 `workdir`，且密钥仅显示脱敏值。配置优先级为命令行、工作目录文件、用户配置、默认值；本技能始终把有效配置固定到工作目录文件。

## 验收

在同一工作目录运行 `config doctor --json` 和 `model show --json`；`doctor` 缺少密钥时可能返回非零，但 JSON 中仍有 `needs_attention` 报告。仅下载功能不需要密钥。用户要求验证 RunningHub 且密钥已就绪时，运行 `rh --json check`，区分 `ready`、`invalid_key`、`no_key`、`no_balance` 与网络错误。

用户要用舞蹈替换时，运行 `rh --json registry list`。仅导入用户指定且尚未注册的应用，用 `rh registry import <应用ID或URL>`，再用 `rh --json registry show <应用ID>` 核对启用状态和视频、图片输入。空注册库时提示提供应用 ID 或 URL。安装验收只查询，不上传素材或提交计费任务。

最后给出可执行文件路径、PATH 是否生效、配置来源、检查结果和仍需用户操作的最短命令。保留安装成功的部分，按实际检查结果区分本地可用、账户已验证和替换应用已就绪。
