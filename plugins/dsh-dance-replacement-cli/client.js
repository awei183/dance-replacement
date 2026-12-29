window.__ModuleLoader__.load({
  id: 'dsh-dance-replacement-cli',
  factory(require) {
    const React = require('react')
    const h = React.createElement
    const NS = 'dsh-dance-replacement-cli'
    const API_PREFIX = 'dance-replacement/api/'

    const zh = {
      'tab.title': '舞蹈替换',
      'view.title': '舞蹈替换 CLI',
      'view.subtitle': '检查 CLI 二进制、工作目录配置和本地资源。',
      'view.workdir': '会话工作目录',
      'action.refresh': '刷新',
      'action.install': '安装 CLI',
      'action.update': '更新 CLI',
      'action.init': '初始化配置',
      'action.initExists': '配置已存在',
      'action.retry': '重试',
      'action.confirmOverwrite': '确认覆盖',
      'action.cancel': '取消',
      'busy.loading': '正在加载…',
      'busy.refresh': '正在刷新…',
      'busy.install': '正在下载并安装 CLI…',
      'busy.init': '正在初始化配置…',
      'binary.title': 'CLI 二进制',
      'binary.installed': '已安装',
      'binary.missing': '未安装',
      'binary.invalid': '不可用',
      'binary.path': '路径',
      'binary.version': '版本',
      'binary.source': '发现方式',
      'binary.smoke': '冒烟检查',
      'binary.smokeOk': '--help 检查通过',
      'binary.smokeFail': '--help 检查未通过',
      'binary.missingCommands': '缺少命令',
      'binary.defaultPath': '默认安装位置',
      'binary.unknownVersion': '未知',
      'binary.installHint': '点击“安装 CLI”会从官方 GitHub Release 下载、校验 SHA-256 并安装到默认位置；不会修改 PATH。',
      'binary.installTargetDiffers': '当前使用的 CLI 与默认安装位置不同；安装会写入默认位置，但不会修改 PATH 或环境变量。',
      'source.env': '环境变量 DANCE_REPLACEMENT_BIN',
      'source.PATH': 'PATH',
      'source.default': '默认安装目录',
      'source.provided': '指定路径',
      'config.title': 'CLI 配置',
      'config.note': 'API Key 只在终端中设置；这里只显示脱敏状态，插件不会读取或修改完整密钥。',
      'config.workdirFile': '工作目录配置',
      'config.homeFile': '用户配置文件',
      'config.fileExists': '已存在',
      'config.fileMissing': '未创建',
      'config.workdirExists': '已存在',
      'config.workdirMissing': '未初始化',
      'config.tableKey': '配置项',
      'config.tableValue': '当前值',
      'config.tableSource': '来源',
      'config.unset': '未设置',
      'config.builtin': '内置人物图',
      'config.auto': '自动选择',
      'config.doctor': '配置检查',
      'config.doctorOk': '检查通过',
      'config.doctorWarn': '需要处理',
      'config.unavailable': '安装并验证 CLI 后可查看配置。',
      'config.workdirSource': '工作目录',
      'config.homeSource': '用户配置',
      'config.legacySource': '旧版配置',
      'config.envSource': '环境变量',
      'config.defaultSource': '默认值',
      'config.commandSource': '命令行',
      'config.errors': '部分配置信息读取失败',
      'config.field.api_key': 'API Key（脱敏）',
      'config.field.output_dir': '输出目录',
      'config.field.download_dir': '下载目录',
      'config.field.database_path': '数据库路径',
      'config.field.output_node': '输出节点',
      'config.field.person_image': '人物参考图',
      'resources.title': '本地资源',
      'resources.downloads': '下载目录',
      'resources.outputs': '输出目录',
      'resources.database': '数据库',
      'resources.personImage': '默认人物图',
      'resources.apps': 'RunningHub 应用',
      'resources.filesLabel': '个文件',
      'resources.missing': '不存在',
      'resources.notDirectory': '不是目录',
      'resources.incomplete': '部分内容无法读取',
      'resources.truncated': '统计已截断',
      'resources.emptyApps': '尚未注册应用',
      'resources.appsError': '无法读取应用注册库',
      'resources.unavailable': '安装并验证 CLI 后可查看本地资源。',
      'resources.active': '启用',
      'resources.inactive': '停用',
      'commands.title': 'CLI 命令',
      'commands.raw': '查看 --help 原文',
      'commands.helpUnavailable': '暂无可用的 CLI 帮助信息。',
      'commands.dance': '下载视频并完成舞蹈替换',
      'commands.replace': '上传素材并运行已注册应用',
      'commands.fetch': '按任务 ID 下载已有结果',
      'commands.douyin': '下载抖音视频',
      'commands.config': '管理统一配置',
      'commands.model': '管理默认人物参考图',
      'commands.rh': '管理 RunningHub 应用、模型和任务',
      'notice.installed': 'CLI 已安装：',
      'notice.initialized': '已初始化工作目录配置：',
      'notice.configExists': '配置文件已存在，未做修改：',
      'notice.confirmOverwrite': '默认位置已有 CLI，将被覆盖。确认继续吗？',
      'error.load': '加载失败',
      'error.action': '操作失败',
      'error.http': '请求失败',
      'error.network': '无法连接到 DSH Host',
      'error.unknown': '未知错误',
      'footer.updated': '更新于',
    }

    const en = {
      'tab.title': 'Dance CLI',
      'view.title': 'Dance Replacement CLI',
      'view.subtitle': 'Check the CLI binary, workspace configuration, and local resources.',
      'view.workdir': 'Session working directory',
      'action.refresh': 'Refresh',
      'action.install': 'Install CLI',
      'action.update': 'Update CLI',
      'action.init': 'Initialize config',
      'action.initExists': 'Config exists',
      'action.retry': 'Retry',
      'action.confirmOverwrite': 'Replace',
      'action.cancel': 'Cancel',
      'busy.loading': 'Loading…',
      'busy.refresh': 'Refreshing…',
      'busy.install': 'Downloading and installing the CLI…',
      'busy.init': 'Initializing configuration…',
      'binary.title': 'CLI binary',
      'binary.installed': 'Installed',
      'binary.missing': 'Not installed',
      'binary.invalid': 'Unavailable',
      'binary.path': 'Path',
      'binary.version': 'Version',
      'binary.source': 'Found via',
      'binary.smoke': 'Smoke check',
      'binary.smokeOk': '--help check passed',
      'binary.smokeFail': '--help check failed',
      'binary.missingCommands': 'Missing commands',
      'binary.defaultPath': 'Default install location',
      'binary.unknownVersion': 'Unknown',
      'binary.installHint': 'Install CLI downloads the official GitHub Release, verifies its SHA-256 digest, and installs it to the default location without changing PATH.',
      'binary.installTargetDiffers': 'The active CLI differs from the default install location. Installation writes the default location without changing PATH or environment variables.',
      'source.env': 'DANCE_REPLACEMENT_BIN environment variable',
      'source.PATH': 'PATH',
      'source.default': 'Default install directory',
      'source.provided': 'Requested path',
      'config.title': 'CLI configuration',
      'config.note': 'The API key is set only in a terminal. This page shows its masked status; the plugin never reads or changes the full key.',
      'config.workdirFile': 'Workspace config',
      'config.homeFile': 'User config',
      'config.fileExists': 'Present',
      'config.fileMissing': 'Not created',
      'config.workdirExists': 'Present',
      'config.workdirMissing': 'Not initialized',
      'config.tableKey': 'Setting',
      'config.tableValue': 'Current value',
      'config.tableSource': 'Source',
      'config.unset': 'Not set',
      'config.builtin': 'Built-in person image',
      'config.auto': 'Automatic',
      'config.doctor': 'Configuration check',
      'config.doctorOk': 'Checks passed',
      'config.doctorWarn': 'Needs attention',
      'config.unavailable': 'Install and verify the CLI to view configuration.',
      'config.workdirSource': 'Workspace',
      'config.homeSource': 'User config',
      'config.legacySource': 'Legacy config',
      'config.envSource': 'Environment',
      'config.defaultSource': 'Default',
      'config.commandSource': 'Command line',
      'config.errors': 'Some configuration could not be read',
      'config.field.api_key': 'API key (masked)',
      'config.field.output_dir': 'Output directory',
      'config.field.download_dir': 'Download directory',
      'config.field.database_path': 'Database path',
      'config.field.output_node': 'Output node',
      'config.field.person_image': 'Person reference image',
      'resources.title': 'Local resources',
      'resources.downloads': 'Downloads',
      'resources.outputs': 'Outputs',
      'resources.database': 'Database',
      'resources.personImage': 'Default person image',
      'resources.apps': 'RunningHub apps',
      'resources.filesLabel': 'files',
      'resources.missing': 'Not found',
      'resources.notDirectory': 'Not a directory',
      'resources.incomplete': 'Some content unreadable',
      'resources.truncated': 'Count truncated',
      'resources.emptyApps': 'No apps registered yet',
      'resources.appsError': 'Could not read the app registry',
      'resources.unavailable': 'Install and verify the CLI to view local resources.',
      'resources.active': 'Enabled',
      'resources.inactive': 'Disabled',
      'commands.title': 'CLI commands',
      'commands.raw': 'Show raw --help output',
      'commands.helpUnavailable': 'No CLI help is available yet.',
      'commands.dance': 'Download a video and complete dance replacement',
      'commands.replace': 'Upload media and run a registered app',
      'commands.fetch': 'Download an existing task result by ID',
      'commands.douyin': 'Download a Douyin video',
      'commands.config': 'Manage unified configuration',
      'commands.model': 'Manage the default person reference image',
      'commands.rh': 'Manage RunningHub apps, models, and tasks',
      'notice.installed': 'CLI installed:',
      'notice.initialized': 'Workspace config initialized:',
      'notice.configExists': 'Config already exists; nothing changed:',
      'notice.confirmOverwrite': 'A CLI already exists at the default location. Replace it?',
      'error.load': 'Failed to load',
      'error.action': 'Action failed',
      'error.http': 'Request failed',
      'error.network': 'Could not reach the DSH Host',
      'error.unknown': 'Unknown error',
      'footer.updated': 'Updated',
    }

    const CONFIG_FIELDS = [
      { key: 'api_key', labelKey: 'config.field.api_key' },
      { key: 'output_dir', labelKey: 'config.field.output_dir' },
      { key: 'download_dir', labelKey: 'config.field.download_dir' },
      { key: 'database_path', labelKey: 'config.field.database_path' },
      { key: 'output_node', labelKey: 'config.field.output_node' },
      { key: 'person_image', labelKey: 'config.field.person_image' },
    ]

    const COMMANDS = [
      ['dance', 'commands.dance'],
      ['replace', 'commands.replace'],
      ['fetch', 'commands.fetch'],
      ['douyin', 'commands.douyin'],
      ['config', 'commands.config'],
      ['model', 'commands.model'],
      ['rh', 'commands.rh'],
    ]

    const CSS = `
.dsh-dr-page {
  box-sizing: border-box;
  max-width: 1080px;
  margin: 0 auto;
  padding: 20px 28px 64px;
  color: var(--dsw-alias-label-primary);
  font-size: 13px;
  line-height: 1.55;
}
.dsh-dr-page *, .dsh-dr-page *::before, .dsh-dr-page *::after { box-sizing: border-box; }
.dsh-dr-header { display: flex; flex-wrap: wrap; align-items: flex-start; justify-content: space-between; gap: 16px; }
.dsh-dr-heading { min-width: 0; flex: 1 1 360px; }
.dsh-dr-title-row { display: flex; align-items: center; flex-wrap: wrap; gap: 10px; }
.dsh-dr-title { margin: 0; font-size: 20px; font-weight: 600; letter-spacing: -0.01em; }
.dsh-dr-subtitle { margin: 4px 0 0; color: var(--dsw-alias-label-secondary); }
.dsh-dr-cwd { display: flex; flex-wrap: wrap; align-items: baseline; gap: 8px; margin-top: 8px; color: var(--dsw-alias-label-secondary); }
.dsh-dr-cwd-label { flex: none; }
.dsh-dr-actions { display: flex; flex-wrap: wrap; gap: 8px; justify-content: flex-end; }
.dsh-dr-button {
  appearance: none;
  font: inherit;
  line-height: 1.4;
  padding: 6px 12px;
  border-radius: 8px;
  border: 1px solid var(--dsw-alias-border-l2);
  background: var(--dsw-alias-bg-layer-2);
  color: var(--dsw-alias-label-primary);
  cursor: pointer;
  white-space: nowrap;
}
.dsh-dr-button:hover:not(:disabled) { background: var(--dsw-alias-bg-overlay); }
.dsh-dr-button:disabled { cursor: default; color: var(--dsw-alias-label-secondary); }
.dsh-dr-button--primary { background: var(--dsw-alias-brand-primary); border-color: var(--dsw-alias-brand-primary); color: var(--dsw-alias-bg-base); }
.dsh-dr-button--primary:hover:not(:disabled) { background: var(--dsw-alias-brand-primary); border-color: var(--dsw-alias-brand-primary); }
.dsh-dr-button:focus-visible, .dsh-dr-details summary:focus-visible { outline: 2px solid var(--dsw-alias-brand-primary); outline-offset: 2px; }
.dsh-dr-progress { position: relative; overflow: hidden; height: 2px; margin-top: 14px; background: var(--dsw-alias-bg-layer-2); border-radius: 2px; }
.dsh-dr-progress-bar { position: absolute; top: 0; bottom: 0; left: 0; width: 34%; background: var(--dsw-alias-brand-primary); animation: dsh-dr-indeterminate 1.2s linear infinite; }
@keyframes dsh-dr-indeterminate { 0% { transform: translateX(-110%); } 100% { transform: translateX(310%); } }
@media (prefers-reduced-motion: reduce) { .dsh-dr-progress-bar { animation: none; width: 100%; opacity: 0.6; } }
.dsh-dr-banner { display: flex; flex-wrap: wrap; align-items: center; justify-content: space-between; gap: 10px; margin-top: 12px; padding: 10px 12px; border: 1px solid var(--dsw-alias-border-l1); border-radius: 10px; background: var(--dsw-alias-bg-layer-1); }
.dsh-dr-banner--success { border-color: var(--dsw-alias-state-success-primary); }
.dsh-dr-banner--warn { border-color: var(--dsw-alias-state-warn-primary); }
.dsh-dr-banner--error { border-color: var(--dsw-alias-state-error-primary); }
.dsh-dr-banner--neutral { border-color: var(--dsw-alias-border-l2); }
.dsh-dr-inline-actions { display: flex; flex-wrap: wrap; gap: 8px; }
.dsh-dr-inline-error { color: var(--dsw-alias-state-error-primary); margin: 8px 0 0; overflow-wrap: anywhere; }
.dsh-dr-inline-warn { color: var(--dsw-alias-state-warn-primary); margin: 8px 0 0; overflow-wrap: anywhere; }
.dsh-dr-dot { display: inline-block; width: 7px; height: 7px; border-radius: 50%; background: currentColor; }
.dsh-dr-pill { display: inline-flex; align-items: center; gap: 6px; padding: 1px 8px; border-radius: 999px; border: 1px solid currentColor; font-size: 12px; line-height: 1.6; white-space: nowrap; }
.dsh-dr-pill--ok { color: var(--dsw-alias-state-success-primary); }
.dsh-dr-pill--warn { color: var(--dsw-alias-state-warn-primary); }
.dsh-dr-pill--error { color: var(--dsw-alias-state-error-primary); }
.dsh-dr-pill--idle { color: var(--dsw-alias-state-idle-primary); }
.dsh-dr-card { margin-top: 16px; padding: 16px; border: 1px solid var(--dsw-alias-border-l1); border-radius: 12px; background: var(--dsw-alias-bg-layer-1); }
.dsh-dr-card-head { display: flex; align-items: center; justify-content: space-between; flex-wrap: wrap; gap: 8px; margin-bottom: 8px; }
.dsh-dr-card-title { margin: 0; font-size: 14px; font-weight: 600; }
.dsh-dr-note, .dsh-dr-hint { margin: 6px 0 0; color: var(--dsw-alias-label-secondary); }
.dsh-dr-kv-list { display: grid; gap: 6px 14px; margin-top: 10px; }
.dsh-dr-kv { display: grid; grid-template-columns: 140px minmax(0, 1fr); gap: 10px; align-items: baseline; }
.dsh-dr-kv-label { color: var(--dsw-alias-label-secondary); }
.dsh-dr-kv-value { min-width: 0; overflow-wrap: anywhere; }
.dsh-dr-inline { display: inline-flex; flex-wrap: wrap; align-items: center; gap: 6px; }
.dsh-dr-path { font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 12px; overflow-wrap: anywhere; }
.dsh-dr-key { font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 12px; }
.dsh-dr-key-label { margin-top: 2px; font-size: 12px; color: var(--dsw-alias-label-secondary); }
.dsh-dr-source { color: var(--dsw-alias-label-secondary); }
.dsh-dr-table-wrap { margin-top: 12px; overflow-x: auto; border: 1px solid var(--dsw-alias-border-l1); border-radius: 10px; }
.dsh-dr-table { width: 100%; border-collapse: collapse; text-align: left; }
.dsh-dr-table th { padding: 8px 12px; font-size: 12px; font-weight: 500; color: var(--dsw-alias-label-secondary); background: var(--dsw-alias-bg-layer-2); }
.dsh-dr-table td { padding: 10px 12px; border-top: 1px solid var(--dsw-alias-border-l1); vertical-align: top; overflow-wrap: anywhere; }
.dsh-dr-doctor-warn { margin-top: 12px; }
.dsh-dr-check-list { margin: 4px 0 0; padding-left: 20px; color: var(--dsw-alias-state-warn-primary); }
.dsh-dr-grid { display: grid; grid-template-columns: repeat(auto-fit, minmax(210px, 1fr)); gap: 12px; margin-top: 12px; }
.dsh-dr-tile { padding: 12px; border: 1px solid var(--dsw-alias-border-l1); border-radius: 10px; background: var(--dsw-alias-bg-layer-2); min-width: 0; }
.dsh-dr-tile-title { font-size: 12px; color: var(--dsw-alias-label-secondary); }
.dsh-dr-tile-value { margin-top: 4px; font-weight: 500; }
.dsh-dr-tile-path { margin-top: 4px; color: var(--dsw-alias-label-secondary); }
.dsh-dr-apps { margin-top: 16px; padding-top: 12px; border-top: 1px solid var(--dsw-alias-border-l1); }
.dsh-dr-apps-head { display: flex; align-items: baseline; gap: 8px; }
.dsh-dr-count { font-weight: 600; }
.dsh-dr-app-list { display: flex; flex-direction: column; gap: 8px; margin-top: 8px; }
.dsh-dr-app { display: flex; flex-wrap: wrap; align-items: center; gap: 8px; }
.dsh-dr-app-name { overflow-wrap: anywhere; }
.dsh-dr-commands { display: grid; grid-template-columns: repeat(auto-fit, minmax(260px, 1fr)); gap: 8px 16px; margin-top: 12px; }
.dsh-dr-command { display: flex; flex-wrap: wrap; align-items: baseline; gap: 8px; }
.dsh-dr-command-desc { color: var(--dsw-alias-label-secondary); }
.dsh-dr-details { margin-top: 14px; padding-top: 10px; border-top: 1px solid var(--dsw-alias-border-l1); }
.dsh-dr-details summary { cursor: pointer; color: var(--dsw-alias-label-secondary); user-select: none; }
.dsh-dr-help { margin: 8px 0 0; padding: 12px; max-height: 260px; overflow: auto; border: 1px solid var(--dsw-alias-border-l1); border-radius: 10px; background: var(--dsw-alias-bg-layer-2); font-family: ui-monospace, SFMono-Regular, Menlo, Consolas, monospace; font-size: 12px; white-space: pre-wrap; overflow-wrap: anywhere; }
.dsh-dr-loading { margin-top: 24px; color: var(--dsw-alias-label-secondary); }
.dsh-dr-footer { margin: 16px 0 0; font-size: 12px; color: var(--dsw-alias-label-secondary); }
@media (max-width: 640px) {
  .dsh-dr-page { padding: 16px 16px 48px; }
  .dsh-dr-kv { grid-template-columns: 1fr; gap: 2px; }
  .dsh-dr-actions { justify-content: flex-start; }
}
`

    function routeUrl(pathname) {
      let base = ''
      if (typeof document !== 'undefined' && typeof document.baseURI === 'string') base = document.baseURI
      if (base === '' && typeof window !== 'undefined' && window.location) base = window.location.href
      if (base === '') base = 'http://dsh.internal/'
      const url = new URL(base)
      url.search = ''
      url.hash = ''
      if (!url.pathname.endsWith('/')) url.pathname += '/'
      return new URL(pathname.replace(/^\/+/, ''), url).href
    }

    async function request(method, suffix, body, signal) {
      let response
      try {
        response = await fetch(routeUrl(API_PREFIX + suffix), {
          method,
          headers: body === undefined ? undefined : { 'content-type': 'application/json' },
          body: body === undefined ? undefined : JSON.stringify(body),
          signal,
        })
      } catch (error) {
        if (error?.name === 'AbortError') throw error
        const failure = new Error('network')
        failure.code = 'network'
        throw failure
      }
      let payload = null
      try {
        payload = await response.json()
      } catch {
        payload = null
      }
      if (!response.ok || payload === null || payload.ok === false) {
        const failure = new Error(payload?.error?.message || `HTTP ${response.status}`)
        failure.code = payload?.error?.code || 'http'
        failure.status = response.status
        throw failure
      }
      return payload
    }

    function describeError(error, t) {
      if (error?.name === 'AbortError') return ''
      if (error?.code === 'network') return t('error.network')
      if (error?.status) {
        return t('error.http') + ` (HTTP ${error.status})` + (error?.message ? `: ${error.message}` : '')
      }
      return error?.message || t('error.unknown')
    }

    function formatBytes(bytes) {
      if (!Number.isFinite(bytes) || bytes < 0) return '—'
      if (bytes < 1024) return `${bytes} B`
      const units = ['KB', 'MB', 'GB', 'TB']
      let value = bytes
      let index = -1
      do {
        value /= 1024
        index += 1
      } while (value >= 1024 && index < units.length - 1)
      return `${value.toFixed(value >= 10 ? 0 : 1)} ${units[index]}`
    }

    function binarySourceLabel(t, source) {
      if (source === 'env') return t('source.env')
      if (source === 'PATH') return t('source.PATH')
      if (source === 'default') return t('source.default')
      if (source === 'provided') return t('source.provided')
      return source || '—'
    }

    function configSourceLabel(t, source) {
      const keys = {
        workdir: 'config.workdirSource',
        home: 'config.homeSource',
        legacy: 'config.legacySource',
        env: 'config.envSource',
        default: 'config.defaultSource',
        command: 'config.commandSource',
        cli: 'config.commandSource',
      }
      const key = keys[source]
      return key ? t(key) : source || '—'
    }

    function codeNode(text) {
      return h('code', { className: 'dsh-dr-path' }, String(text))
    }

    function pillNode(kind, text, key) {
      return h('span', { className: `dsh-dr-pill dsh-dr-pill--${kind}`, key }, text)
    }

    function kvRow(label, value, key) {
      return h('div', { className: 'dsh-dr-kv', key }, [
        h('div', { className: 'dsh-dr-kv-label', key: 'label' }, label),
        h('div', { className: 'dsh-dr-kv-value', key: 'value' }, value),
      ])
    }

    function configValue(key, info, t) {
      if (!info) return '—'
      if (key === 'api_key') return info.value ? codeNode(info.value) : t('config.unset')
      if (key === 'person_image') return info.builtin ? t('config.builtin') : (info.value ? codeNode(info.value) : t('config.unset'))
      if (key === 'output_node') return info.value ? codeNode(String(info.value)) : t('config.auto')
      return info.value === null || info.value === undefined || info.value === '' ? '—' : codeNode(String(info.value))
    }

    function renderConfigTable(show, t) {
      return h('div', { className: 'dsh-dr-table-wrap', key: 'table-wrap' }, h('table', { className: 'dsh-dr-table' }, [
        h('thead', { key: 'thead' }, h('tr', { key: 'tr' }, [
          h('th', { key: 'key' }, t('config.tableKey')),
          h('th', { key: 'value' }, t('config.tableValue')),
          h('th', { key: 'source' }, t('config.tableSource')),
        ])),
        h('tbody', { key: 'tbody' }, CONFIG_FIELDS.map((field) => {
          const info = show?.[field.key]
          return h('tr', { key: field.key }, [
            h('td', { key: 'key' }, h('code', { className: 'dsh-dr-key' }, field.key), h('div', { className: 'dsh-dr-key-label' }, t(field.labelKey))),
            h('td', { key: 'value' }, configValue(field.key, info, t)),
            h('td', { key: 'source' }, h('span', { className: 'dsh-dr-source' }, info?.source ? configSourceLabel(t, info.source) : '—')),
          ])
        })),
      ]))
    }

    function renderConfigErrors(errors, t) {
      return h('div', { className: 'dsh-dr-inline-error', key: 'config-errors' }, [
        h('div', { className: 'dsh-dr-kv-label', key: 'label' }, t('config.errors')),
        ...errors.map((error, index) => h('div', { key: `${error.command ?? 'error'}-${index}` }, `${error.command ?? ''}: ${error.message ?? ''}`)),
      ])
    }

    function renderBinaryCard(binary, install, t) {
      if (!binary) return null
      const status = binary.found ? 'ok' : (binary.exists ? 'error' : 'warn')
      const statusText = binary.found ? t('binary.installed') : (binary.exists ? t('binary.invalid') : t('binary.missing'))
      const rows = [
        kvRow(t('binary.path'), binary.path ? codeNode(binary.path) : '—', 'path'),
        kvRow(t('binary.version'), binary.version ? codeNode(binary.version) : t('binary.unknownVersion'), 'version'),
        kvRow(t('binary.source'), binary.source ? binarySourceLabel(t, binary.source) : '—', 'source'),
        kvRow(t('binary.smoke'), binary.helpOk ? t('binary.smokeOk') : t('binary.smokeFail'), 'smoke'),
      ]
      if (!binary.helpOk && Array.isArray(binary.missingCommands) && binary.missingCommands.length > 0) {
        rows.push(kvRow(t('binary.missingCommands'), codeNode(binary.missingCommands.join(', ')), 'missing'))
      }
      if (binary.defaultPath) rows.push(kvRow(t('binary.defaultPath'), codeNode(binary.defaultPath), 'default'))
      return h('section', { className: 'dsh-dr-card', key: 'binary' }, [
        h('div', { className: 'dsh-dr-card-head', key: 'head' }, [
          h('h2', { className: 'dsh-dr-card-title', key: 'title' }, t('binary.title')),
          pillNode(status, statusText, 'status'),
        ]),
        h('div', { className: 'dsh-dr-kv-list', key: 'rows' }, rows),
        !binary.exists ? h('p', { className: 'dsh-dr-hint', key: 'hint' }, t('binary.installHint')) : null,
        binary.exists && !binary.helpOk && binary.error ? h('p', { className: 'dsh-dr-inline-error', key: 'error' }, binary.error) : null,
        install && install.matchesActive === false ? h('p', { className: 'dsh-dr-inline-warn', key: 'install-target' }, t('binary.installTargetDiffers')) : null,
      ].filter(Boolean))
    }

    function renderConfigCard(config, t) {
      if (!config) return null
      const doctorStatus = config.doctor?.status
      const failing = Array.isArray(config.doctor?.checks)
        ? config.doctor.checks.filter((check) => check && check.ok === false)
        : []
      const headChildren = [h('h2', { className: 'dsh-dr-card-title', key: 'title' }, t('config.title'))]
      if (doctorStatus !== undefined) {
        headChildren.push(pillNode(
          doctorStatus === 'ok' ? 'ok' : 'warn',
          doctorStatus === 'ok' ? t('config.doctorOk') : t('config.doctorWarn'),
          'doctor-status',
        ))
      }
      const fileRows = [
        kvRow(
          t('config.workdirFile'),
          h('span', { className: 'dsh-dr-inline' }, codeNode(config.workdirFile || '—'), ' ', pillNode(config.workdirExists ? 'ok' : 'warn', config.workdirExists ? t('config.workdirExists') : t('config.workdirMissing'))),
          'workdir',
        ),
      ]
      if (config.homeFile) {
        fileRows.push(kvRow(
          t('config.homeFile'),
          h('span', { className: 'dsh-dr-inline' }, codeNode(config.homeFile.path || '—'), ' ', pillNode(config.homeFile.exists ? 'ok' : 'idle', config.homeFile.exists ? t('config.fileExists') : t('config.fileMissing'))),
          'home',
        ))
      }
      const children = [
        h('div', { className: 'dsh-dr-card-head', key: 'head' }, headChildren),
        h('p', { className: 'dsh-dr-note', key: 'note' }, t('config.note')),
        h('div', { className: 'dsh-dr-kv-list', key: 'files' }, fileRows),
      ]
      if (config.show) children.push(renderConfigTable(config.show, t))
      else children.push(h('p', { className: 'dsh-dr-hint', key: 'unavailable' }, t('config.unavailable')))
      if (failing.length > 0) {
        children.push(h('div', { className: 'dsh-dr-doctor-warn', key: 'doctor' }, [
          h('div', { className: 'dsh-dr-kv-label', key: 'label' }, t('config.doctor')),
          h('ul', { className: 'dsh-dr-check-list', key: 'list' }, failing.map((check, index) => h('li', { key: String(check.key ?? index) }, codeNode(String(check.key ?? '')), check.next ? ` ${String(check.next)}` : ''))),
        ]))
      }
      if (Array.isArray(config.errors) && config.errors.length > 0) children.push(renderConfigErrors(config.errors, t))
      return h('section', { className: 'dsh-dr-card', key: 'config' }, children)
    }

    function tile(title, pathText, detail, key) {
      return h('div', { className: 'dsh-dr-tile', key }, [
        h('div', { className: 'dsh-dr-tile-title', key: 'title' }, title),
        h('div', { className: 'dsh-dr-tile-value', key: 'value' }, detail),
        pathText ? h('div', { className: 'dsh-dr-tile-path', key: 'path' }, codeNode(pathText)) : null,
      ].filter(Boolean))
    }

    function directoryTile(title, stat, t, key) {
      const exists = stat?.exists === true
      let detail = t('resources.missing')
      if (exists && stat.isDirectory === false) {
        detail = t('resources.notDirectory')
      } else if (exists) {
        detail = `${stat.files ?? 0} ${t('resources.filesLabel')} · ${formatBytes(stat.bytes ?? 0)}`
        if (stat.incomplete) detail += ` · ${t('resources.incomplete')}`
        if (stat.truncated) detail += ` · ${t('resources.truncated')}`
      }
      return tile(title, stat?.path, detail, key)
    }

    function renderApps(apps, t) {
      if (!apps) return null
      const items = Array.isArray(apps.items) ? apps.items.slice(0, 10) : []
      const count = Number.isInteger(apps.count) ? apps.count : items.length
      let content
      if (apps.error) {
        content = h('p', { className: 'dsh-dr-inline-error', key: 'error' }, t('resources.appsError') + ': ' + apps.error)
      } else if (items.length === 0) {
        content = h('p', { className: 'dsh-dr-hint', key: 'empty' }, t('resources.emptyApps'))
      } else {
        content = h('div', { className: 'dsh-dr-app-list', key: 'list' }, items.map((app, index) => h('div', {
          className: 'dsh-dr-app',
          key: app.id || String(app.remote_id ?? app.name ?? index),
        }, [
          pillNode(app.active ? 'ok' : 'idle', app.active ? t('resources.active') : t('resources.inactive'), 'state'),
          h('span', { className: 'dsh-dr-app-name', key: 'name' }, app.name || app.id || '—'),
          app.remote_id !== null && app.remote_id !== undefined ? h('code', { className: 'dsh-dr-key', key: 'remote' }, String(app.remote_id)) : null,
        ].filter(Boolean))))
      }
      return h('div', { className: 'dsh-dr-apps', key: 'apps' }, [
        h('div', { className: 'dsh-dr-apps-head', key: 'head' }, [
          h('span', { className: 'dsh-dr-kv-label', key: 'label' }, t('resources.apps')),
          h('span', { className: 'dsh-dr-count', key: 'count' }, String(count)),
        ]),
        content,
        count > items.length ? h('p', { className: 'dsh-dr-hint', key: 'more' }, `+${count - items.length}`) : null,
      ].filter(Boolean))
    }

    function renderResourcesCard(resources, t) {
      if (!resources) {
        return h('section', { className: 'dsh-dr-card', key: 'resources' }, [
          h('h2', { className: 'dsh-dr-card-title', key: 'title' }, t('resources.title')),
          h('p', { className: 'dsh-dr-hint', key: 'unavailable' }, t('resources.unavailable')),
        ])
      }
      const person = resources.personImage
      const personDetail = person?.builtin
        ? t('config.builtin')
        : (person?.exists ? t('config.fileExists') : t('resources.missing'))
      const tiles = [
        directoryTile(t('resources.downloads'), resources.downloads, t, 'downloads'),
        directoryTile(t('resources.outputs'), resources.outputs, t, 'outputs'),
        tile(
          t('resources.database'),
          resources.database?.path,
          resources.database?.exists ? formatBytes(resources.database.bytes ?? 0) : t('resources.missing'),
          'database',
        ),
        tile(t('resources.personImage'), person?.builtin ? null : person?.path, personDetail, 'person'),
      ]
      return h('section', { className: 'dsh-dr-card', key: 'resources' }, [
        h('h2', { className: 'dsh-dr-card-title', key: 'title' }, t('resources.title')),
        h('div', { className: 'dsh-dr-grid', key: 'grid' }, tiles),
        renderApps(resources.apps, t),
      ].filter(Boolean))
    }

    function renderCommandsCard(binary, t) {
      return h('section', { className: 'dsh-dr-card', key: 'commands' }, [
        h('h2', { className: 'dsh-dr-card-title', key: 'title' }, t('commands.title')),
        h('div', { className: 'dsh-dr-commands', key: 'list' }, COMMANDS.map(([command, key]) => h('div', {
          className: 'dsh-dr-command',
          key: command,
        }, [
          h('code', { className: 'dsh-dr-key', key: 'command' }, command),
          h('span', { className: 'dsh-dr-command-desc', key: 'description' }, t(key)),
        ]))),
        h('details', { className: 'dsh-dr-details', key: 'details' }, [
          h('summary', { key: 'summary' }, t('commands.raw')),
          h('pre', { className: 'dsh-dr-help', key: 'help' }, binary?.help || t('commands.helpUnavailable')),
        ]),
      ])
    }

    function createView(ctx) {
      const t = ctx.locale.bind(NS)
      const subscribeLocale = (callback) => ctx.locale.subscribe(callback)
      const getLocaleSnapshot = () => ctx.locale.getSnapshot()

      return function DanceReplacementView(props) {
        React.useSyncExternalStore(subscribeLocale, getLocaleSnapshot, getLocaleSnapshot)
        const sessionId = typeof props?.sessionId === 'string' ? props.sessionId : ''
        const [state, setState] = React.useState({ loading: true, refreshing: false, data: null, error: null })
        const [busy, setBusy] = React.useState(null)
        const [notice, setNotice] = React.useState(null)
        const [confirming, setConfirming] = React.useState(false)
        const abortRef = React.useRef(null)

        const load = React.useCallback(async () => {
          abortRef.current?.abort()
          const controller = new AbortController()
          abortRef.current = controller
          setState((previous) => ({
            ...previous,
            loading: previous.data === null,
            refreshing: true,
            error: null,
          }))
          try {
            const data = await request('GET', `status?sessionId=${encodeURIComponent(sessionId)}`, undefined, controller.signal)
            if (!controller.signal.aborted) {
              setState({ loading: false, refreshing: false, data, error: null })
            }
          } catch (error) {
            if (controller.signal.aborted) return
            setState((previous) => ({
              ...previous,
              loading: false,
              refreshing: false,
              error: describeError(error, t),
            }))
          }
        }, [sessionId, t])

        React.useEffect(() => {
          load()
          return () => {
            abortRef.current?.abort()
          }
        }, [load])

        const runAction = React.useCallback(async (kind, endpoint, body, successKey) => {
          setBusy(kind)
          setNotice(null)
          setConfirming(false)
          try {
            const result = await request('POST', endpoint, { sessionId, ...body })
            const key = kind === 'init' && result.created === false ? 'notice.configExists' : successKey
            const kindOfNotice = kind === 'init' && result.created === false ? 'neutral' : 'success'
            setNotice({ kind: kindOfNotice, text: t(key) + ' ' + (result.path ?? '') })
            await load()
          } catch (error) {
            setNotice({ kind: 'error', text: t('error.action') + ': ' + describeError(error, t) })
          } finally {
            setBusy(null)
          }
        }, [sessionId, load, t])

        const data = state.data
        const binary = data?.binary
        const install = data?.install
        const config = data?.config
        const resources = data?.resources
        const working = busy !== null || state.refreshing || state.loading
        const initExists = config?.workdirExists === true
        const busyLabel = busy === 'install'
          ? t('busy.install')
          : busy === 'init'
            ? t('busy.init')
            : t('busy.refresh')

        const onRefresh = () => {
          setNotice(null)
          setConfirming(false)
          load()
        }
        const onInstall = () => {
          if (install?.exists) {
            setConfirming(true)
            setNotice(null)
          } else {
            runAction('install', 'install', { overwrite: false }, 'notice.installed')
          }
        }
        const onInit = () => {
          if (initExists) return
          runAction('init', 'init', {}, 'notice.initialized')
        }

        const header = h('header', { className: 'dsh-dr-header', key: 'header' }, [
          h('div', { className: 'dsh-dr-heading', key: 'heading' }, [
            h('div', { className: 'dsh-dr-title-row', key: 'title-row' }, [
              h('h1', { className: 'dsh-dr-title', key: 'title' }, t('view.title')),
              binary
                ? pillNode(
                  binary.found ? 'ok' : (binary.exists ? 'error' : 'warn'),
                  binary.found ? t('binary.installed') : (binary.exists ? t('binary.invalid') : t('binary.missing')),
                  'binary-state',
                )
                : null,
            ].filter(Boolean)),
            h('p', { className: 'dsh-dr-subtitle', key: 'subtitle' }, t('view.subtitle')),
            data
              ? h('div', { className: 'dsh-dr-cwd', key: 'cwd' }, [
                h('span', { className: 'dsh-dr-cwd-label', key: 'label' }, t('view.workdir')),
                codeNode(data.workdir),
              ])
              : null,
          ].filter(Boolean)),
          h('div', { className: 'dsh-dr-actions', key: 'actions' }, [
            h('button', {
              type: 'button',
              className: 'dsh-dr-button',
              disabled: working,
              onClick: onRefresh,
              key: 'refresh',
            }, t('action.refresh')),
            h('button', {
              type: 'button',
              className: 'dsh-dr-button dsh-dr-button--primary',
              disabled: working || confirming,
              onClick: onInstall,
              key: 'install',
            }, busy === 'install' ? t('busy.install') : install?.exists ? t('action.update') : t('action.install')),
            h('button', {
              type: 'button',
              className: 'dsh-dr-button',
              disabled: working || initExists,
              onClick: onInit,
              key: 'init',
            }, busy === 'init' ? t('busy.init') : initExists ? t('action.initExists') : t('action.init')),
          ]),
        ])

        const children = [header]
        if (working) {
          children.push(h('div', {
            className: 'dsh-dr-progress',
            role: 'progressbar',
            'aria-label': busyLabel,
            key: 'progress',
          }, h('div', { className: 'dsh-dr-progress-bar', key: 'bar' })))
        }
        if (confirming) {
          children.push(h('div', { className: 'dsh-dr-banner dsh-dr-banner--warn', role: 'status', key: 'confirm' }, [
            h('span', { key: 'text' }, t('notice.confirmOverwrite') + ' ' + (install?.path ?? '')),
            h('div', { className: 'dsh-dr-inline-actions', key: 'actions' }, [
              h('button', {
                type: 'button',
                className: 'dsh-dr-button dsh-dr-button--primary',
                disabled: working,
                onClick: () => runAction('install', 'install', { overwrite: true }, 'notice.installed'),
                key: 'confirm-install',
                autoFocus: true,
              }, t('action.confirmOverwrite')),
              h('button', {
                type: 'button',
                className: 'dsh-dr-button',
                disabled: working,
                onClick: () => setConfirming(false),
                key: 'cancel-install',
              }, t('action.cancel')),
            ]),
          ]))
        }
        if (notice) {
          children.push(h('div', {
            className: `dsh-dr-banner dsh-dr-banner--${notice.kind}`,
            role: notice.kind === 'error' ? 'alert' : 'status',
            key: 'notice',
          }, h('span', { key: 'text' }, notice.text)))
        }
        if (state.error) {
          children.push(h('div', { className: 'dsh-dr-banner dsh-dr-banner--error', role: 'alert', key: 'error' }, [
            h('span', { key: 'text' }, t('error.load') + ': ' + state.error),
            h('button', {
              type: 'button',
              className: 'dsh-dr-button',
              disabled: working,
              onClick: onRefresh,
              key: 'retry',
            }, t('action.retry')),
          ]))
        }
        if (state.loading && !data) {
          children.push(h('div', { className: 'dsh-dr-loading', key: 'loading' }, t('busy.loading')))
        }
        if (data) {
          children.push(renderBinaryCard(binary, install, t))
          children.push(renderConfigCard(config, t))
          children.push(renderResourcesCard(resources, t))
          children.push(renderCommandsCard(binary, t))
          children.push(h('p', { className: 'dsh-dr-footer', key: 'footer' }, t('footer.updated') + ' ' + new Date(data.generatedAt).toLocaleString()))
        }

        return h('div', { className: 'dsh-dr-page', 'data-plugin': NS }, [
          h('style', { key: 'style' }, CSS),
          ...children.filter(Boolean),
        ])
      }
    }

    function installViewVisibility(ctx, t, View) {
      const options = {
        name: 'conversation.view',
        id: 'dance-replacement-cli',
        order: 20,
        label: () => t('tab.title'),
      }
      let disposeInjection = null
      let controller = null
      let generation = 0
      const show = () => {
        if (disposeInjection !== null) return
        disposeInjection = ctx.slots.inject('conversation.view', () => ctx.slots.register(options, View))
      }
      const hide = () => {
        if (disposeInjection === null) return
        const dispose = disposeInjection
        disposeInjection = null
        dispose()
      }
      const sidebarRight = typeof ctx.get === 'function' ? ctx.get('sidebarRight') : ctx.sidebarRight
      const mounted = sidebarRight?.mounted
      if (mounted === undefined || typeof mounted.getSnapshot !== 'function' || typeof mounted.subscribe !== 'function') {
        show()
        return () => {
          generation += 1
          controller?.abort()
          controller = null
          hide()
        }
      }
      const refresh = () => {
        const sessionId = mounted.getSnapshot()
        const current = ++generation
        controller?.abort()
        controller = null
        if (typeof sessionId !== 'string' || sessionId === '') {
          hide()
          return
        }
        const abort = new AbortController()
        controller = abort
        request('GET', `context?sessionId=${encodeURIComponent(sessionId)}`, undefined, abort.signal)
          .then((payload) => {
            if (current !== generation || abort.signal.aborted) return
            if (payload?.relevant === true) show()
            else hide()
          })
          .catch(() => {
            if (current !== generation || abort.signal.aborted) return
            hide()
          })
      }
      const unsubscribe = mounted.subscribe(refresh)
      refresh()
      return () => {
        generation += 1
        controller?.abort()
        controller = null
        if (typeof unsubscribe === 'function') unsubscribe()
        hide()
      }
    }

    return {
      inject: ['slots', 'locale'],
      apply(ctx) {
        ctx.effect(() => ctx.locale.register(NS, 'zh', zh), 'dance-replacement-cli: zh locale')
        ctx.effect(() => ctx.locale.register(NS, 'en', en), 'dance-replacement-cli: en locale')
        const t = ctx.locale.bind(NS)
        const View = createView(ctx)
        ctx.effect(() => installViewVisibility(ctx, t, View), 'dance-replacement-cli: session view visibility')
      },
    }
  },
})
