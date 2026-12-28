---
name: update-dance-replacement-cli
description: Update the user-installed dance-replacement CLI from the latest GitHub Release, verify its digest and commands, and preserve user configuration. Use when the user asks to update or refresh the CLI.
disable-model-invocation: true
---

# 更新用户环境中的 dance-replacement CLI

每次触发本技能都检查 GitHub 最新正式 Release，并更新用户环境中已安装的 CLI。参考 `dance-replacement-setup` 的安装目录、平台资产和配置保护规则；不要改为从源码构建。

## 更新流程

1. 确定用户当前工作目录和已安装的 CLI：
   - 优先复用 PATH 中 `dance-replacement` 的绝对路径。
   - 否则检查 `~/.local/bin/dance-replacement`；Windows 检查 `%LOCALAPPDATA%\Programs\dance-replacement\bin\dance-replacement.exe`。
   - 找不到已安装命令时，停止并建议使用 `dance-replacement-setup` 完成首次安装。
2. 先运行现有二进制的 `--help` 或 `--version`，记录当前版本和实际安装路径。后续所有配置查询都在启动本技能时的用户工作目录执行，不在二进制目录执行。
3. 从 `https://api.github.com/repos/awei183/dance-replacement/releases/latest` 获取最新正式 Release。根据操作系统和架构选择：
   - `dance-replacement-macos-arm64.zip`
   - `dance-replacement-macos-x64.zip`
   - `dance-replacement-windows-x64.zip`
4. 只允许下载 `https://github.com/awei183/dance-replacement/releases/download/` 下的资产。使用 GitHub API 提供的 `sha256:` digest 校验下载文件；缺少 digest、资产不存在、平台不匹配或校验失败时停止，不安装未验证文件。
5. 将压缩包解压到临时目录，只取 `dance-replacement` 或 `dance-replacement.exe`。运行临时二进制的 `--help`，确认包含 `config`、`model`、`dance` 和 `rh`。
6. 向用户说明当前版本、最新版本、安装路径和覆盖动作，获得覆盖许可后再替换原二进制。替换时保留原文件权限；不要修改 PATH。
7. 替换完成后使用安装路径执行 `--version` 和 `--help` 验证。安装失败时尽量保留原二进制，不宣称更新成功。

## 输出要求

最后简要报告：

- 当前版本和 Release 版本；
- 是否成功校验 digest；
- 更新后的可执行文件路径和冒烟检查结果；
- 是否因为没有已安装 CLI、缺少资产、用户未授权覆盖或校验失败而未完成。

不要输出 API Key、配置文件内容或其他敏感值。更新完成后继续使用用户当前工作目录中的配置，不重置 `.dance-replacement.toml`、`.rh/`、下载文件或输出文件。网络失败时报告最新 Release 页面：https://github.com/awei183/dance-replacement/releases/latest
