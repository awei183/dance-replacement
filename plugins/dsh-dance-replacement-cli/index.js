import { readFile } from 'node:fs/promises'
import path from 'node:path'
import { fileURLToPath } from 'node:url'
import { CliPluginError, getStatus, initConfig, inspectWorkspace, installCli, installProjectSkill } from './cli.js'

const providerName = 'dance-replacement-cli'
const resourceBase = {
  kind: 'directory',
  path: fileURLToPath(new URL('./assets/', import.meta.url)),
}
const skillDefinitions = [
  {
    name: 'dance-replacement-cli',
    description: '安装和使用 dance-replacement CLI，处理抖音视频下载、舞蹈替换与 RunningHub 任务。',
    bodyUrl: new URL('./assets/dance-replacement-cli.md', import.meta.url),
    invocation: { modelInvocable: true, userInvocable: true },
    disableModelInvocation: false,
  },
  {
    name: 'dance-replacement-setup',
    description: '用户想下载、安装、初始化或修复 dance-replacement CLI 时使用。从 GitHub Release 安装，逐项引导配置并检查 RunningHub 状态，无需 Python 或 Rust。',
    bodyUrl: new URL('./assets/dance-replacement-setup.md', import.meta.url),
    invocation: { modelInvocable: false, userInvocable: true },
    disableModelInvocation: true,
  },
]
const candidates = skillDefinitions.map((definition) => ({
  name: definition.name,
  description: definition.description,
  invocation: definition.invocation,
  provider: providerName,
  source: 'bundled',
  resourceBase,
  rank: 600,
  locator: definition.bodyUrl,
}))
const provider = {
  name: providerName,
  list: async () => candidates,
  get: async (skill, options) => {
    const definition = skillDefinitions.find((candidate) => candidate.name === skill.name)
    if (definition === undefined) return undefined
    const candidate = candidates.find((entry) => entry.name === definition.name)
    return {
      ...candidate,
      content: await readFile(definition.bodyUrl, {
        encoding: 'utf8',
        signal: options?.signal,
      }),
    }
  },
}

export const name = 'dance-replacement-cli'
export const inject = ['skills']

function toolFailure(error) {
  if (error instanceof CliPluginError) {
    return { ok: false, error: { code: error.code, message: error.message } }
  }
  return {
    ok: false,
    error: { code: 'INTERNAL_ERROR', message: error instanceof Error ? error.message : String(error) },
  }
}

function createCliTool(ctx) {
  return {
    name: 'dance_replacement_cli',
    description:
      'Install, check, or initialize the local dance-replacement CLI used for Douyin downloads and RunningHub person replacement. ' +
      'The status action is read-only and reports the binary, workspace configuration with a masked API key, and local resources. ' +
      'The install action downloads the latest official GitHub Release asset, requires its published sha256 digest, verifies the executable with --help, and installs it to the default user location without changing PATH. ' +
      'The init action writes non-secret default configuration to .dance-replacement.toml in the session working directory only when that file does not exist. ' +
      'This tool never stores or edits the API key and never submits a RunningHub task.',
    parameters: {
      type: 'object',
      additionalProperties: false,
      properties: {
        action: {
          type: 'string',
          enum: ['status', 'install', 'init'],
          description: 'status reads local state; install downloads and installs or updates the binary; init creates the workspace configuration file.',
        },
        overwrite: {
          type: 'boolean',
          description: 'For install: replace an existing binary. Set this only after the user agrees to update it.',
        },
        cwd: {
          type: 'string',
          description: 'Optional absolute working directory for status or init. Defaults to the calling session working directory.',
        },
      },
      required: ['action'],
    },
    output: {
      schema: { type: 'object' },
      render(_args, value) {
        return [{ type: 'text', text: JSON.stringify(value, null, 2) }]
      },
    },
    async execute(args, exec) {
      try {
        let cwd = null
        if (typeof args?.cwd === 'string' && args.cwd.trim() !== '') {
          if (!path.isAbsolute(args.cwd)) {
            return {
              ok: false,
              error: { code: 'INVALID_CWD', message: 'cwd must be an absolute path' },
            }
          }
          cwd = path.resolve(args.cwd)
        } else {
          const session = exec?.agent?.session
          let resolved
          try {
            resolved = session === undefined ? undefined : ctx.get('workingDirectory')?.get(session)
          } catch {
            resolved = undefined
          }
          const candidate = resolved ?? session?.header?.cwd
          if (typeof candidate === 'string' && candidate !== '') cwd = candidate
        }
        if (args?.action === 'status') return await getStatus({ cwd: cwd ?? process.cwd() })
        if (args?.action === 'install') return await installCli({ overwrite: args.overwrite === true })
        if (args?.action === 'init') {
          if (cwd === null) {
            return {
              ok: false,
              error: {
                code: 'NO_WORKDIR',
                message: 'No session working directory is available; pass an absolute cwd',
              },
            }
          }
          return await initConfig({ cwd })
        }
        return {
          ok: false,
          error: { code: 'UNKNOWN_ACTION', message: `Unknown action: ${String(args?.action)}` },
        }
      } catch (error) {
        return toolFailure(error)
      }
    },
  }
}

function resolveSessionCwd(scope, sessionId) {
  if (typeof sessionId === 'string' && sessionId !== '') {
    const session = scope.sessions.get(sessionId)
    if (session !== undefined) {
      let cwd
      try {
        cwd = scope.get('workingDirectory')?.get(session)
      } catch {
        cwd = undefined
      }
      cwd ??= session.header?.cwd
      if (typeof cwd === 'string' && cwd !== '') return cwd
    }
  }
  return null
}

function writeJson(res, status, payload) {
  if (res.headersSent) return
  res.writeHead(status, {
    'content-type': 'application/json; charset=utf-8',
    'cache-control': 'no-store',
  })
  res.end(JSON.stringify(payload))
}

function writeFailure(res, status, error) {
  const code = error?.code ?? 'INTERNAL_ERROR'
  const message = error instanceof Error ? error.message : String(error)
  writeJson(res, status, { ok: false, error: { code, message } })
}

function readJsonBody(req, limit = 16 * 1024) {
  return new Promise((resolve, reject) => {
    let settled = false
    let size = 0
    const chunks = []
    const fail = (error) => {
      if (settled) return
      settled = true
      reject(error)
    }
    req.on('data', (chunk) => {
      if (settled) return
      size += chunk.length
      if (size > limit) {
        fail(new CliPluginError('REQUEST_TOO_LARGE', 'Request body is too large'))
        req.destroy()
        return
      }
      chunks.push(chunk)
    })
    req.on('end', () => {
      if (settled) return
      settled = true
      if (size === 0) {
        resolve({})
        return
      }
      try {
        const value = JSON.parse(Buffer.concat(chunks).toString('utf8'))
        if (value === null || typeof value !== 'object' || Array.isArray(value)) {
          throw new Error('Expected a JSON object')
        }
        resolve(value)
      } catch (error) {
        reject(new CliPluginError('INVALID_JSON', error instanceof Error ? error.message : String(error)))
      }
    })
    req.on('error', fail)
  })
}

function registerRoutes(scope) {
  return scope.effect(() => scope.webServer.register({
    kind: 'prefix',
    path: '/dance-replacement/api',
    auth: 'required',
    handler: async (req, res, peer) => {
      try {
        if (peer?.principal?.kind !== 'owner') {
          writeJson(res, 403, { ok: false, error: { code: 'FORBIDDEN', message: 'Only the local Host owner may use this route' } })
          return
        }
        const url = new URL(req.url ?? '/', 'http://dsh.internal')
        if (req.method === 'GET' && url.pathname === '/dance-replacement/api/status') {
          const cwd = resolveSessionCwd(scope, url.searchParams.get('sessionId') ?? '') ?? process.cwd()
          writeJson(res, 200, await getStatus({ cwd }))
          return
        }
        if (req.method === 'GET' && url.pathname === '/dance-replacement/api/context') {
          const cwd = resolveSessionCwd(scope, url.searchParams.get('sessionId') ?? '')
          if (cwd === null) {
            writeJson(res, 400, {
              ok: false,
              error: { code: 'NO_WORKDIR', message: 'No session working directory is available' },
            })
            return
          }
          writeJson(res, 200, await inspectWorkspace({ cwd }))
          return
        }
        if (req.method === 'POST' && (url.pathname === '/dance-replacement/api/install' || url.pathname === '/dance-replacement/api/init')) {
          const contentType = String(req.headers['content-type'] ?? '').toLowerCase()
          if (!contentType.startsWith('application/json')) {
            writeJson(res, 415, { ok: false, error: { code: 'UNSUPPORTED_MEDIA_TYPE', message: 'Expected application/json' } })
            return
          }
          const body = await readJsonBody(req)
          const sessionId = typeof body.sessionId === 'string' ? body.sessionId : ''
          if (url.pathname === '/dance-replacement/api/install') {
            const result = await installCli({ overwrite: body.overwrite === true })
            writeJson(res, result.ok ? 200 : 409, result)
            return
          }
          const cwd = resolveSessionCwd(scope, sessionId)
          if (cwd === null) {
            writeJson(res, 400, {
              ok: false,
              error: { code: 'NO_WORKDIR', message: 'No session working directory is available' },
            })
            return
          }
          const result = await initConfig({ cwd })
          writeJson(res, result.ok ? 200 : 400, result)
          return
        }
        writeJson(res, 404, { ok: false, error: { code: 'NOT_FOUND', message: 'Unknown dance-replacement API route' } })
      } catch (error) {
        const status = error instanceof CliPluginError && (error.code === 'INVALID_JSON' || error.code === 'REQUEST_TOO_LARGE') ? 400 : 500
        writeFailure(res, status, error)
      }
    },
  }), 'dance-replacement-cli: HTTP API')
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

export function formatCliStatus(status) {
  const lines = []
  if (status.binary?.found) {
    lines.push(`CLI：${status.binary.version ?? '未知版本'}（${status.binary.path}${status.binary.source ? `，${status.binary.source}` : ''}）`)
    lines.push(`冒烟检查：${status.binary.helpOk ? '--help 通过' : '--help 未通过'}`)
  } else {
    lines.push(`CLI：未安装${status.binary?.error ? `（${status.binary.error}）` : ''}`)
    if (status.binary?.defaultPath) lines.push(`默认安装位置：${status.binary.defaultPath}`)
  }
  if (status.install && status.install.matchesActive === false) {
    lines.push(`安装目标：${status.install.path}（当前使用的 CLI 在其他位置，安装不会修改 PATH 或环境变量）`)
  }
  lines.push(`会话工作目录：${status.workdir}`)
  if (status.config?.show) {
    const show = status.config.show
    lines.push(`工作目录配置：${status.config.workdirFile}（${status.config.workdirExists ? '已存在' : '未初始化'}）`)
    lines.push(`API Key：${show.api_key?.value ? '已设置' : '未设置'}（来源：${show.api_key?.source ?? '未知'}）`)
    lines.push(`输出目录：${show.output_dir?.value ?? '未设置'}`)
    lines.push(`下载目录：${show.download_dir?.value ?? '未设置'}`)
    lines.push(`数据库：${show.database_path?.value ?? '未设置'}`)
    lines.push(`人物参考图：${show.person_image?.builtin ? '内置人物图' : (show.person_image?.value ?? '未设置')}`)
    lines.push(`配置检查：${status.config.doctor?.status ?? '未知'}`)
  } else {
    lines.push('配置：暂不可用')
  }
  if (status.resources) {
    const resources = status.resources
    lines.push(`本地资源：下载 ${resources.downloads.files} 个文件 / ${formatBytes(resources.downloads.bytes)}；输出 ${resources.outputs.files} 个文件 / ${formatBytes(resources.outputs.bytes)}；RunningHub 应用 ${resources.apps.count} 个`)
  }
  if (Array.isArray(status.config?.errors) && status.config.errors.length > 0) {
    lines.push(`配置错误：${status.config.errors.map((error) => `${error.command}: ${error.message}`).join('；')}`)
  }
  return lines.join('\n')
}

async function installProjectSkillsForSession(cwd) {
  const results = []
  for (const definition of skillDefinitions) {
    if (cwd === null) {
      results.push({
        name: definition.name,
        result: {
          ok: false,
          error: { code: 'NO_WORKDIR', message: '当前会话没有可用的工作目录，未安装项目技能。' },
        },
      })
      continue
    }
    try {
      const body = await readFile(definition.bodyUrl, 'utf8')
      const result = await installProjectSkill({
        cwd,
        name: definition.name,
        description: definition.description,
        body,
        disableModelInvocation: definition.disableModelInvocation,
      })
      results.push({ name: definition.name, result })
    } catch (error) {
      results.push({
        name: definition.name,
        result: {
          ok: false,
          error: {
            code: error?.code ?? 'SKILL_INSTALL_FAILED',
            message: error instanceof Error ? error.message : String(error),
          },
        },
      })
    }
  }
  return results
}

function formatProjectSkillResult(result) {
  if (!result?.ok) {
    const code = result?.error?.code ? `（${result.error.code}）` : ''
    return `项目技能安装失败${code}：${result?.error?.message ?? '未知错误'}`
  }
  if (result.created) return `已为当前项目安装技能：${result.path}`
  if (result.updated) return `已更新当前项目技能：${result.path}`
  return `当前项目技能已是最新：${result.path}`
}

function formatConfigSource(source) {
  const labels = {
    workdir: '工作目录',
    home: '用户配置',
    legacy: '旧版配置',
    default: '默认值',
    env: '环境变量',
    command: '命令行',
    cli: '命令行',
  }
  return labels[source] ?? source ?? '未知'
}

export function formatInitGuide({ path: configPath, created, status }) {
  const lines = [
    created
      ? `已初始化工作目录配置：${configPath}`
      : `工作目录配置已存在，未做修改：${configPath}`,
  ]
  if (!status || status.binary?.found !== true) {
    lines.push('')
    lines.push('尚未检测到可用的 dance-replacement CLI。')
    lines.push('请先执行 /dance-cli-install 安装并验证 CLI，然后重新运行 /dance-cli-init 查看并设置配置。')
    lines.push('需要逐项引导安装和配置时，可调用 /dance-replacement-setup。')
    return lines.join('\n')
  }
  const show = status.config?.show
  if (!show) {
    const errors = Array.isArray(status.config?.errors)
      ? status.config.errors.map((error) => `${error.command}: ${error.message}`).join('；')
      : ''
    lines.push('')
    lines.push(`当前无法读取配置值。${errors ? `读取错误：${errors}` : '请运行 dance-replacement config show 或 dance-replacement config doctor 检查原因。'}`)
    return lines.join('\n')
  }
  lines.push('')
  lines.push('请确认或修改以下设置（当前值 / 来源）：')
  lines.push(`- API Key：${show.api_key?.value ? '已设置（脱敏）' : '未设置'}（来源：${formatConfigSource(show.api_key?.source)}）`)
  lines.push(`- 输出目录 output_dir：${show.output_dir?.value ?? '未设置'}（来源：${formatConfigSource(show.output_dir?.source)}）`)
  lines.push(`- 下载目录 download_dir：${show.download_dir?.value ?? '未设置'}（来源：${formatConfigSource(show.download_dir?.source)}）`)
  lines.push(`- 数据库 database_path：${show.database_path?.value ?? '未设置'}（来源：${formatConfigSource(show.database_path?.source)}）`)
  lines.push(`- 输出节点 output_node：${show.output_node?.value ?? '自动选择'}（来源：${formatConfigSource(show.output_node?.source)}）`)
  const person = show.person_image
  const personValue = person?.builtin ? '内置人物图' : (person?.value ?? '未设置')
  lines.push(`- 人物参考图 person_image：${personValue}（来源：${formatConfigSource(person?.source)}）`)
  const doctor = status.config?.doctor
  if (doctor) {
    lines.push('')
    const failing = Array.isArray(doctor.checks)
      ? doctor.checks.filter((check) => check && check.ok === false)
      : []
    if (doctor.status === 'ok' && failing.length === 0) {
      lines.push('配置检查：通过')
    } else {
      lines.push(`配置检查：${doctor.status ?? '需要处理'}`)
      for (const check of failing) {
        lines.push(`- ${check.key}：${check.next ? `下一步 ${check.next}` : '需要处理'}`)
      }
    }
  }
  lines.push('')
  lines.push('设置方式（在会话工作目录执行）：')
  lines.push('  dance-replacement config set output_dir <新路径>')
  lines.push('  dance-replacement config set download_dir <新路径>')
  lines.push('  dance-replacement config set database_path <新路径>')
  lines.push('  dance-replacement config set person_image <图片路径|builtin>')
  lines.push('  dance-replacement config set output_node <节点ID>')
  lines.push('')
  lines.push('API Key 请在本机交互终端中隐藏输入后通过 dance-replacement config set api_key 保存，不要在本聊天中粘贴密钥；设置后运行 dance-replacement config doctor 检查。')
  lines.push('也可以直接回复我你要修改的项，例如：把输出目录改成 ./out，人物图改成 ./person.png。')
  lines.push('需要逐项引导安装和配置时，可调用 /dance-replacement-setup。')
  return lines.join('\n')
}

function registerCommands(scope) {
  const cwdOf = (agent) => {
    const session = scope.sessions.get(agent?.id)
    if (session === undefined) return null
    let cwd
    try {
      cwd = scope.get('workingDirectory')?.get(session)
    } catch {
      cwd = undefined
    }
    cwd ??= session.header?.cwd
    return typeof cwd === 'string' && cwd !== '' ? cwd : null
  }

  scope.effect(() => scope.commands.register({
    definitionId: 'dsh-dance-replacement-cli:status',
    name: 'dance-cli-status',
    description: '检查 dance-replacement CLI、配置和本地资源',
    handler: async (invocation) => {
      if (invocation.rawInput.trim() !== '') {
        return { kind: 'error', text: '用法：/dance-cli-status' }
      }
      const cwd = cwdOf(invocation.agent)
      if (cwd === null) {
        return { kind: 'error', text: '当前会话没有可用的工作目录。' }
      }
      return { kind: 'success', text: formatCliStatus(await getStatus({ cwd })) }
    },
  }), 'dance-replacement-cli: status command')

  scope.effect(() => scope.commands.register({
    definitionId: 'dsh-dance-replacement-cli:install',
    name: 'dance-cli-install',
    description: '安装或更新 dance-replacement CLI（覆盖已有文件需加 --overwrite）',
    input: { hint: '[--overwrite]' },
    handler: async (invocation) => {
      const raw = invocation.rawInput.trim()
      if (raw !== '' && raw !== '--overwrite') {
        return { kind: 'error', text: '用法：/dance-cli-install [--overwrite]' }
      }
      const skillResults = await installProjectSkillsForSession(cwdOf(invocation.agent))
      const skillsOk = skillResults.every(({ result: skillResult }) => skillResult.ok)
      const skillText = skillResults
        .map(({ name, result: skillResult }) => `${name}：${formatProjectSkillResult(skillResult)}`)
        .join('\n')
      const result = await installCli({
        overwrite: raw === '--overwrite',
        signal: invocation.signal,
      })
      if (!result.ok) {
        if (result.error.code === 'ALREADY_INSTALLED') {
          return {
            kind: 'error',
            text: `${skillText}\nCLI 安装失败：${result.error.message}\n请使用 /dance-cli-install --overwrite 明确确认覆盖。`,
          }
        }
        return { kind: 'error', text: `${skillText}\n安装失败（${result.error.code}）：${result.error.message}` }
      }
      const previous = result.previousVersion ? `（原版本 ${result.previousVersion}）` : ''
      const cliText = `已安装 dance-replacement ${result.version ?? '未知版本'} 到 ${result.path}${previous}；--help 检查通过，SHA-256 摘要校验通过（Release ${result.release.tag ?? '未知'}）。`
      return skillsOk
        ? { kind: 'success', text: `${cliText}\n${skillText}` }
        : { kind: 'error', text: `${cliText}\n${skillText}` }
    },
  }), 'dance-replacement-cli: install command')

  scope.effect(() => scope.commands.register({
    definitionId: 'dsh-dance-replacement-cli:init',
    name: 'dance-cli-init',
    description: '在当前会话工作目录初始化 dance-replacement 配置',
    handler: async (invocation) => {
      if (invocation.rawInput.trim() !== '') {
        return { kind: 'error', text: '用法：/dance-cli-init' }
      }
      const cwd = cwdOf(invocation.agent)
      if (cwd === null) {
        return { kind: 'error', text: '当前会话没有可用的工作目录。' }
      }
      const result = await initConfig({ cwd })
      if (!result.ok) {
        return { kind: 'error', text: `初始化失败（${result.error.code}）：${result.error.message}` }
      }
      let status = null
      try {
        status = await getStatus({ cwd })
      } catch (error) {
        return {
          kind: 'success',
          text: `${result.created ? `已初始化工作目录配置：${result.path}` : `工作目录配置已存在，未做修改：${result.path}`}\n无法读取当前配置：${error instanceof Error ? error.message : String(error)}`,
        }
      }
      return { kind: 'success', text: formatInitGuide({ path: result.path, created: result.created, status }) }
    },
  }), 'dance-replacement-cli: init command')
}

export function apply(ctx) {
  ctx.effect(() => ctx.skills.registerProvider(() => provider), 'dance-replacement-cli: skill provider')
  ctx.inject(['tools'], (scope) => {
    scope.effect(() => scope.tools.register(createCliTool(ctx)), 'dance-replacement-cli: agent tool')
  })
  ctx.inject(['webServer', 'sessions'], (scope) => {
    registerRoutes(scope)
  })
  ctx.inject(['commands', 'sessions'], (scope) => {
    registerCommands(scope)
  })
}
