---
name: dance-replacement-cli
description: "安装和使用 dance-replacement CLI，处理抖音视频下载、舞蹈替换与 RunningHub 任务。"
metadata:
  managed-by: dsh-dance-replacement-cli
---

# dance-replacement CLI

使用本技能安装或操作 `dance-replacement`，完成抖音视频下载、RunningHub 人物替换，以及任务状态查询和结果下载。

本插件同时提供 `dance_replacement_cli` 工具、会话顶部的“舞蹈替换”视图和 `dance-replacement-setup` 引导技能：

- 用户要求检查、安装、更新或初始化 CLI 时，优先调用 `dance_replacement_cli` 工具，`action` 分别使用 `status`、`install`、`init`。也可以引导用户打开会话顶部的“舞蹈替换”Tab，查看二进制、配置与本地资源，并使用对应按钮。该 Tab 只在相关工作区（包含 `.dance-replacement.toml` 或属于本项目仓库布局）自动出现；其他会话不显示，但仍可使用本工具。
- `status` 只读取本机状态；`install` 只从官方 GitHub Release 下载带 SHA-256 摘要的资产，校验并运行 `--help` 冒烟检查后安装；`init` 只在会话工作目录缺少 `.dance-replacement.toml` 时写入非密钥默认值。工具不会处理 API Key，不会更改 PATH，也不会提交 RunningHub 任务。
- 插件在输入框的 `/` 指令菜单注册 `/dance-cli-status`、`/dance-cli-install` 和 `/dance-cli-init`。覆盖已有 CLI 必须显式使用 `/dance-cli-install --overwrite`；这些指令在所有会话中可用。`/dance-cli-install` 还会把本技能安装为当前项目的 DSH 项目技能 `<项目根>/.dsh/skills/dance-replacement-cli/SKILL.md`；项目根是最近的 `.git` 上级目录，没有 `.git` 时使用会话工作目录。插件只更新带 `managed-by: dsh-dance-replacement-cli` 标记的文件，不会覆盖同名的非托管技能。`/dance-cli-init` 会列出当前有效配置、来源和配置检查结果，并引导用户修改；它不会在聊天中显示或索取完整 API Key。
- 需要逐项引导安装和配置时，可调用用户技能 `/dance-replacement-setup`；该技能保持“仅用户可调用”策略，不会被模型自动选择。
- 在仓库内开发时，项目自带同名技能可能遮蔽插件技能；这不影响已安装插件的工具和顶部视图。

## 操作规则

- 开始前先运行 `dance-replacement --help`，不熟悉的子命令先查看对应 `--help`。
- CLI 不在 PATH 时，查找并使用已安装二进制的绝对路径；不存在时，按 README 的 Release 安装说明安装。
- API Key 使用 `dance-replacement config doctor` 检查。优先指导用户在本机交互终端输入并写入配置，不要要求用户在聊天中粘贴密钥，也不要将密钥放入命令文本、日志或输出。
- `dance`、`replace`、`rh app run` 和模型生成会消耗 RunningHub 额度。执行任何新提交前，先确认应用、素材、输出路径和用户是否同意提交。
- 提交成功后保留任务 ID。轮询或下载失败时用 `fetch` 或 `rh task fetch` 恢复，不要重复提交相同任务。
- 适合脚本时使用 `--json`；成功结果从 stdout 读取，错误从 stderr 判断。不要解析人类可读的状态文本。
- 不覆盖已有输出文件。不得为验证安装或配置而上传素材、生成模型内容或提交替换任务。

## 常用命令

```bash
dance-replacement config doctor
dance-replacement config show
dance-replacement rh check
dance-replacement rh registry list
dance-replacement rh registry show <APP_ID>
```

下载抖音视频：

```bash
dance-replacement douyin 'https://v.douyin.com/分享码/' dance.mp4
dance-replacement download list
dance-replacement download show <视频ID>
```

提交一项舞蹈替换前，先确认已注册应用的输入节点、视频和参考图片，以及目标输出路径。用户明确确认后再执行：

```bash
dance-replacement dance 'https://v.douyin.com/分享码/' person.png <APP_ID> result.mp4
```

如果用户只需要下载已提交任务的结果，使用原任务 ID，不要再次调用 `dance` 或 `replace`：

```bash
dance-replacement fetch <TASK_ID> result.mp4
```

## 文档

完整配置、RunningHub 应用注册和 CLI 参数说明见项目 README 与 [`crates/rh-cli/README.md`](https://github.com/awei183/dance-replacement/blob/main/crates/rh-cli/README.md)。
