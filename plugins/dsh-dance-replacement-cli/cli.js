/**
 * Host-side helpers for the dsh-dance-replacement-cli plugin.
 *
 * Everything that changes the machine is explicit: `installCli` downloads a
 * trusted GitHub Release asset and verifies its published SHA-256 digest, and
 * `initConfig` writes only non-secret defaults into an absent workspace file.
 * No function here submits RunningHub work, handles a raw API key, or edits PATH.
 */
import { createHash } from 'node:crypto'
import { execFile as execFileCallback } from 'node:child_process'
import { promises as fs } from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import { promisify } from 'node:util'

const execFile = promisify(execFileCallback)

export const RELEASE_API_URL =
  'https://api.github.com/repos/awei183/dance-replacement/releases/latest'
export const TRUSTED_DOWNLOAD_PREFIX =
  'https://github.com/awei183/dance-replacement/releases/download/'

const REQUIRED_COMMANDS = ['config', 'model', 'dance', 'rh']
const MAX_ARCHIVE_BYTES = 256 * 1024 * 1024
const MAX_SCAN_ENTRIES = 5000
const USER_AGENT = 'dsh-dance-replacement-cli/0.2.0'
const PLATFORM_ASSETS = {
  'darwin-arm64': { assetName: 'dance-replacement-macos-arm64.zip', binaryName: 'dance-replacement' },
  'darwin-x64': { assetName: 'dance-replacement-macos-x64.zip', binaryName: 'dance-replacement' },
  'win32-x64': { assetName: 'dance-replacement-windows-x64.zip', binaryName: 'dance-replacement.exe' },
}

export class CliPluginError extends Error {
  constructor(code, message, details) {
    super(message)
    this.name = 'CliPluginError'
    this.code = code
    if (details !== undefined) this.details = details
  }
}

function failure(error) {
  if (error instanceof CliPluginError) {
    return {
      ok: false,
      error: { code: error.code, message: error.message, ...(error.details === undefined ? {} : { details: error.details }) },
    }
  }
  return {
    ok: false,
    error: { code: 'INTERNAL_ERROR', message: error instanceof Error ? error.message : String(error) },
  }
}

export function platformAsset(platform = process.platform, arch = process.arch) {
  return PLATFORM_ASSETS[`${platform}-${arch}`] ?? null
}

export function defaultInstallPath({ platform = process.platform, env = process.env, homeDir = os.homedir() } = {}) {
  if (platform === 'win32') {
    const localAppData = env.LOCALAPPDATA || path.join(homeDir, 'AppData', 'Local')
    return path.join(localAppData, 'Programs', 'dance-replacement', 'bin', 'dance-replacement.exe')
  }
  return path.join(homeDir, '.local', 'bin', 'dance-replacement')
}

export function cliCandidates({ platform = process.platform, env = process.env, homeDir = os.homedir() } = {}) {
  const executable = platform === 'win32' ? 'dance-replacement.exe' : 'dance-replacement'
  const candidates = []
  const seen = new Set()
  const add = (candidate, source) => {
    if (typeof candidate !== 'string' || candidate === '') return
    const resolved = path.resolve(candidate)
    if (seen.has(resolved)) return
    seen.add(resolved)
    candidates.push({ path: resolved, source })
  }
  add(env.DANCE_REPLACEMENT_BIN, 'env')
  const pathValue = env.PATH ?? env.Path ?? ''
  for (const directory of pathValue.split(path.delimiter)) {
    if (directory) add(path.join(directory, executable), 'PATH')
  }
  add(defaultInstallPath({ platform, env, homeDir }), 'default')
  return candidates
}

async function isFile(file) {
  try {
    return (await fs.stat(file)).isFile()
  } catch {
    return false
  }
}

async function isExecutable(file, platform = process.platform) {
  if (!(await isFile(file))) return false
  try {
    await fs.access(file, platform === 'win32' ? fs.constants.F_OK : fs.constants.X_OK)
    return true
  } catch {
    return false
  }
}

async function runExecutable(file, args, { cwd, timeoutMs = 15000, maxBuffer = 4 * 1024 * 1024 } = {}) {
  try {
    const { stdout, stderr } = await execFile(file, args, {
      cwd,
      timeout: timeoutMs,
      maxBuffer,
      encoding: 'utf8',
      windowsHide: true,
    })
    return { ok: true, exitCode: 0, stdout: String(stdout), stderr: String(stderr) }
  } catch (error) {
    const exitCode = typeof error?.code === 'number' ? error.code : null
    return {
      ok: false,
      exitCode,
      stdout: String(error?.stdout ?? ''),
      stderr: String(error?.stderr ?? ''),
      errorCode: typeof error?.code === 'string' ? error.code : null,
      message: error instanceof Error ? error.message : String(error),
    }
  }
}

export async function inspectBinary(binaryPath, { platform = process.platform, timeoutMs = 10000 } = {}) {
  const resolved = path.resolve(binaryPath)
  const result = {
    path: resolved,
    exists: await isFile(resolved),
    executable: false,
    version: null,
    helpOk: false,
    missingCommands: [...REQUIRED_COMMANDS],
    help: '',
    error: null,
  }
  if (!result.exists) {
    result.error = 'dance-replacement CLI was not found'
    return result
  }
  result.executable = await isExecutable(resolved, platform)
  if (!result.executable) {
    result.error = 'The CLI file exists but is not executable'
    return result
  }
  const run = await runExecutable(resolved, ['--help'], { timeoutMs })
  const help = run.stdout || run.stderr || ''
  result.help = help.slice(0, 10000)
  if (!run.ok) {
    result.error = run.message || 'The CLI --help smoke check failed'
    return result
  }
  const firstLine = help.split(/\r?\n/).find((line) => line.trim() !== '') ?? ''
  const version = firstLine.match(/\b(\d+\.\d+\.\d+(?:[-+][0-9A-Za-z.-]+)?)\b/)
  result.version = version?.[1] ?? null
  result.missingCommands = REQUIRED_COMMANDS.filter((command) => !help.includes(command))
  result.helpOk = result.missingCommands.length === 0
  if (!result.helpOk) {
    result.error = `--help is missing required commands: ${result.missingCommands.join(', ')}`
  }
  return result
}

export async function findCli({
  platform = process.platform,
  env = process.env,
  homeDir = os.homedir(),
  candidate,
  timeoutMs = 10000,
} = {}) {
  const defaultPath = defaultInstallPath({ platform, env, homeDir })
  const candidates = candidate
    ? [{ path: path.resolve(candidate), source: 'provided' }]
    : cliCandidates({ platform, env, homeDir })
  let firstExistingInvalid
  for (const entry of candidates) {
    if (!(await isFile(entry.path))) continue
    const info = await inspectBinary(entry.path, { platform, timeoutMs })
    info.source = entry.source
    info.defaultPath = defaultPath
    if (info.helpOk) return info
    if (firstExistingInvalid === undefined) firstExistingInvalid = info
  }
  if (firstExistingInvalid !== undefined) return firstExistingInvalid
  return {
    path: defaultPath,
    source: 'default',
    defaultPath,
    exists: false,
    executable: false,
    version: null,
    helpOk: false,
    missingCommands: [...REQUIRED_COMMANDS],
    help: '',
    error: 'dance-replacement CLI was not found',
  }
}

async function runCliJson(cliPath, args, { cwd, timeoutMs = 15000 } = {}) {
  const run = await runExecutable(cliPath, args, { cwd, timeoutMs, maxBuffer: 8 * 1024 * 1024 })
  if (!run.ok && run.stdout.trim() === '') {
    return {
      ok: false,
      exitCode: run.exitCode,
      error: run.message || run.stderr || `${args.join(' ')} failed`,
    }
  }
  try {
    return { ok: true, data: JSON.parse(run.stdout), exitCode: run.exitCode, stderr: run.stderr.slice(0, 1000) }
  } catch {
    return {
      ok: false,
      exitCode: run.exitCode,
      error: `The CLI did not return JSON for: ${args.join(' ')}`,
      stderr: run.stderr.slice(0, 1000),
    }
  }
}

async function fileSize(file) {
  try {
    return (await fs.stat(file)).size
  } catch {
    return null
  }
}

async function fileExists(file) {
  try {
    return (await fs.stat(file)).isFile()
  } catch {
    return false
  }
}

async function pathExists(file) {
  try {
    await fs.stat(file)
    return true
  } catch {
    return false
  }
}

async function directoryStats(directory) {
  if (typeof directory !== 'string' || directory === '') {
    return { path: directory ?? null, exists: false, isDirectory: false, files: 0, bytes: 0, truncated: false, incomplete: false }
  }
  let root
  try {
    root = await fs.stat(directory)
  } catch {
    return { path: directory, exists: false, isDirectory: false, files: 0, bytes: 0, truncated: false, incomplete: false }
  }
  if (!root.isDirectory()) {
    return { path: directory, exists: true, isDirectory: false, files: 0, bytes: 0, truncated: false, incomplete: false }
  }
  let files = 0
  let bytes = 0
  let entries = 0
  let truncated = false
  let unreadable = 0
  const stack = [directory]
  while (stack.length > 0) {
    const current = stack.pop()
    let listing
    try {
      listing = await fs.readdir(current, { withFileTypes: true })
    } catch {
      unreadable += 1
      continue
    }
    for (const entry of listing) {
      if (entries >= MAX_SCAN_ENTRIES) {
        truncated = true
        break
      }
      entries += 1
      const full = path.join(current, entry.name)
      if (entry.isDirectory()) {
        stack.push(full)
      } else if (entry.isFile()) {
        files += 1
        try {
          bytes += (await fs.stat(full)).size
        } catch {
          // A file can disappear between readdir and stat; keep the rest of the summary.
        }
      }
    }
    if (truncated) break
  }
  return { path: directory, exists: true, isDirectory: true, files, bytes, truncated, incomplete: unreadable > 0 }
}

/**
 * Detect whether a workspace belongs to this project or opts into the CLI.
 * Walks from the session working directory toward the filesystem root and
 * recognizes either this repository's source layout or a workspace config.
 */
export async function inspectWorkspace({ cwd = process.cwd() } = {}) {
  const workdir = path.resolve(cwd)
  let current = workdir
  const root = path.parse(current).root
  for (let depth = 0; depth < 64; depth += 1) {
    if (await fileExists(path.join(current, '.dance-replacement.toml'))) {
      return { ok: true, workdir, relevant: true, reason: 'config', projectRoot: current }
    }
    const [hasCli, hasRhCli] = await Promise.all([
      fileExists(path.join(current, 'crates', 'cli', 'Cargo.toml')),
      fileExists(path.join(current, 'crates', 'rh-cli', 'Cargo.toml')),
    ])
    if (hasCli && hasRhCli) {
      return { ok: true, workdir, relevant: true, reason: 'project', projectRoot: current }
    }
    if (current === root) break
    const parent = path.dirname(current)
    if (parent === current) break
    current = parent
  }
  return { ok: true, workdir, relevant: false, reason: 'none', projectRoot: null }
}

function publicBinary(binary) {
  return {
    found: binary.helpOk === true,
    exists: binary.exists === true,
    executable: binary.executable === true,
    path: binary.path,
    source: binary.source ?? null,
    version: binary.version ?? null,
    helpOk: binary.helpOk === true,
    missingCommands: Array.isArray(binary.missingCommands) ? binary.missingCommands : [],
    help: typeof binary.help === 'string' ? binary.help : '',
    defaultPath: binary.defaultPath ?? null,
    error: binary.error ?? null,
  }
}

/**
 * Read binary, configuration, and local-resource state for one workspace.
 * This is read-only: it never runs a command that submits work or writes files.
 */
export async function getStatus({
  cwd = process.cwd(),
  cliPath,
  platform = process.platform,
  env = process.env,
  homeDir = os.homedir(),
  timeoutMs = 12000,
} = {}) {
  const workdir = path.resolve(cwd)
  const workdirFile = path.join(workdir, '.dance-replacement.toml')
  const binary = await findCli({ platform, env, homeDir, candidate: cliPath, timeoutMs })
  const installTarget = defaultInstallPath({ platform, env, homeDir })
  const status = {
    ok: true,
    generatedAt: new Date().toISOString(),
    workdir,
    platform,
    arch: process.arch,
    binary: publicBinary(binary),
    install: {
      path: installTarget,
      exists: await fileExists(installTarget),
      defaultPath: installTarget,
      activePath: binary.path,
      activeSource: binary.source ?? null,
      matchesActive: binary.exists
        ? path.resolve(binary.path) === path.resolve(installTarget)
        : null,
    },
    config: {
      workdirFile,
      homeFile: null,
      workdirExists: await fileExists(workdirFile),
      show: null,
      model: null,
      doctor: null,
      errors: [],
    },
    resources: null,
  }
  if (!binary.helpOk) {
    status.config.errors.push({ command: 'check', message: binary.error || 'dance-replacement CLI is not available' })
    return status
  }

  const [showResult, modelResult, doctorResult] = await Promise.all([
    runCliJson(binary.path, ['config', 'show', '--json'], { cwd: workdir, timeoutMs }),
    runCliJson(binary.path, ['model', 'show', '--json'], { cwd: workdir, timeoutMs }),
    runCliJson(binary.path, ['config', 'doctor', '--json'], { cwd: workdir, timeoutMs }),
  ])

  for (const [command, result] of [
    ['config show', showResult],
    ['model show', modelResult],
    ['config doctor', doctorResult],
  ]) {
    if (!result.ok) status.config.errors.push({ command, message: result.error })
  }
  if (showResult.ok) {
    status.config.show = showResult.data
    if (typeof status.config.show?.files?.home === 'string') status.config.homeFile = status.config.show.files.home
    if (typeof status.config.show?.files?.workdir === 'string') status.config.workdirFile = status.config.show.files.workdir
  }
  if (modelResult.ok) status.config.model = modelResult.data
  if (doctorResult.ok) status.config.doctor = doctorResult.data
  status.config.workdirExists = await fileExists(status.config.workdirFile)
  if (status.config.homeFile !== null) {
    status.config.homeFile = { path: status.config.homeFile, exists: await fileExists(status.config.homeFile) }
  }

  if (!showResult.ok || showResult.data === null || typeof showResult.data !== 'object') {
    return status
  }

  const show = showResult.data
  const downloadDir = show.download_dir?.value
  const outputDir = show.output_dir?.value
  const databasePath = show.database_path?.value
  const [downloads, outputs, databaseExists] = await Promise.all([
    directoryStats(typeof downloadDir === 'string' ? downloadDir : ''),
    directoryStats(typeof outputDir === 'string' ? outputDir : ''),
    typeof databasePath === 'string' ? fileExists(databasePath) : Promise.resolve(false),
  ])
  const databaseBytes = databaseExists && typeof databasePath === 'string' ? await fileSize(databasePath) : null
  const personImage = show.person_image ?? {}
  const personImageBuiltin = personImage.builtin === true || personImage.value === null
  const personImagePath = personImageBuiltin ? null : personImage.value
  const resources = {
    downloads,
    outputs,
    database: {
      path: databasePath ?? null,
      exists: databaseExists,
      bytes: databaseBytes,
    },
    personImage: {
      builtin: personImageBuiltin,
      path: personImagePath,
      exists: personImageBuiltin ? null : await fileExists(personImagePath),
    },
    apps: { count: 0, items: [], error: null, databaseExists },
  }

  if (databaseExists) {
    const registryResult = await runCliJson(binary.path, ['rh', '--json', 'registry', 'list'], {
      cwd: workdir,
      timeoutMs,
    })
    if (registryResult.ok && Array.isArray(registryResult.data)) {
      const apps = registryResult.data
      resources.apps.count = apps.length
      resources.apps.items = apps.slice(0, 50).map((app) => ({
        id: typeof app?.id === 'string' ? app.id : null,
        name: typeof app?.name === 'string' ? app.name : null,
        active: app?.active === true,
        remote_id: app?.remote_id ?? null,
        node_count: typeof app?.node_count === 'number' ? app.node_count : null,
      }))
    } else {
      resources.apps.error = registryResult.ok
        ? 'The CLI returned an unexpected registry list'
        : registryResult.error
    }
  }
  status.resources = resources
  return status
}

/**
 * Initialize non-secret workspace configuration. An existing file is never
 * replaced, and no API key is read or written.
 */
export async function initConfig({ cwd = process.cwd() } = {}) {
  const workdir = path.resolve(cwd)
  const configPath = path.join(workdir, '.dance-replacement.toml')
  try {
    const stat = await fs.stat(workdir)
    if (!stat.isDirectory()) {
      return failure(new CliPluginError('INVALID_WORKDIR', `Not a directory: ${workdir}`))
    }
  } catch {
    return failure(new CliPluginError('INVALID_WORKDIR', `Working directory does not exist: ${workdir}`))
  }
  try {
    await fs.access(configPath)
    return { ok: true, created: false, path: configPath }
  } catch (error) {
    if (error?.code !== 'ENOENT') {
      return failure(new CliPluginError('CONFIG_READ_FAILED', error instanceof Error ? error.message : String(error)))
    }
  }
  const content = [
    '# Initialized by the dsh-dance-replacement-cli plugin.',
    '# The API key is intentionally omitted; set it from an interactive terminal.',
    'download_dir = "downloads/douyin"',
    'output_dir = "rh-output"',
    'database_path = ".rh/rh.sqlite3"',
    'person_image = "builtin"',
    '',
  ].join('\n')
  let handle
  try {
    handle = await fs.open(configPath, 'wx')
    await handle.writeFile(content, 'utf8')
  } catch (error) {
    if (error?.code === 'EEXIST') {
      return { ok: true, created: false, path: configPath }
    }
    if (handle) await handle.close().catch(() => {})
    return failure(new CliPluginError('CONFIG_WRITE_FAILED', error instanceof Error ? error.message : String(error)))
  }
  await handle.close()
  return { ok: true, created: true, path: configPath }
}

async function projectRootOf(cwd) {
  const start = path.resolve(cwd)
  let current = start
  const root = path.parse(current).root
  for (let depth = 0; depth < 64; depth += 1) {
    if (await pathExists(path.join(current, '.git'))) return current
    if (current === root) break
    const parent = path.dirname(current)
    if (parent === current) break
    current = parent
  }
  return start
}

/**
 * Install the plugin's skill as a DSH project skill under <projectRoot>/.dsh/skills.
 * The target file is created or refreshed only when it carries this plugin's
 * managed marker, so an unrelated same-name project skill is never overwritten.
 */
export async function installProjectSkill({
  cwd = process.cwd(),
  name = 'dance-replacement-cli',
  description,
  body,
  disableModelInvocation = false,
} = {}) {
  try {
    if (typeof description !== 'string' || description.trim() === '') {
      throw new CliPluginError('INVALID_SKILL', 'Skill description is empty')
    }
    if (typeof body !== 'string' || body.trim() === '') {
      throw new CliPluginError('INVALID_SKILL', 'Skill body is empty')
    }
    const start = path.resolve(cwd)
    const stat = await fs.stat(start).catch(() => null)
    if (stat === null || !stat.isDirectory()) {
      throw new CliPluginError('INVALID_WORKDIR', `Working directory does not exist: ${start}`)
    }
    const projectRoot = await projectRootOf(start)
    const skillDirectory = path.join(projectRoot, '.dsh', 'skills', name)
    const skillPath = path.join(skillDirectory, 'SKILL.md')
    const content = [
      '---',
      `name: ${name}`,
      `description: ${JSON.stringify(description)}`,
      ...(disableModelInvocation ? ['disable-model-invocation: true'] : []),
      'metadata:',
      '  managed-by: dsh-dance-replacement-cli',
      '---',
      '',
      body.trimEnd(),
      '',
    ].join('\n')

    let existing = null
    try {
      existing = await fs.readFile(skillPath, 'utf8')
    } catch (error) {
      if (error?.code !== 'ENOENT') throw error
    }
    if (existing !== null) {
      if (existing === content) {
        return { ok: true, path: skillPath, projectRoot, created: false, updated: false, unchanged: true }
      }
      if (!existing.includes('managed-by: dsh-dance-replacement-cli')) {
        throw new CliPluginError(
          'SKILL_EXISTS_UNMANAGED',
          `Existing project skill is not managed by this plugin and was left unchanged: ${skillPath}`,
        )
      }
      await fs.writeFile(skillPath, content, 'utf8')
      return { ok: true, path: skillPath, projectRoot, created: false, updated: true, unchanged: false }
    }

    await fs.mkdir(skillDirectory, { recursive: true })
    try {
      await fs.writeFile(skillPath, content, { encoding: 'utf8', flag: 'wx' })
    } catch (error) {
      if (error?.code !== 'EEXIST') throw error
      const raced = await fs.readFile(skillPath, 'utf8')
      if (raced === content) {
        return { ok: true, path: skillPath, projectRoot, created: false, updated: false, unchanged: true }
      }
      if (!raced.includes('managed-by: dsh-dance-replacement-cli')) {
        throw new CliPluginError(
          'SKILL_EXISTS_UNMANAGED',
          `Existing project skill is not managed by this plugin and was left unchanged: ${skillPath}`,
        )
      }
      await fs.writeFile(skillPath, content, 'utf8')
      return { ok: true, path: skillPath, projectRoot, created: false, updated: true, unchanged: false }
    }
    return { ok: true, path: skillPath, projectRoot, created: true, updated: false, unchanged: false }
  } catch (error) {
    return failure(error)
  }
}

export function sha256Hex(buffer) {
  return createHash('sha256').update(buffer).digest('hex')
}

export function selectReleaseAsset(release, { assetName, trustedDownloadPrefix = TRUSTED_DOWNLOAD_PREFIX } = {}) {
  if (release === null || typeof release !== 'object') {
    throw new CliPluginError('INVALID_RELEASE', 'GitHub release response is malformed')
  }
  const assets = Array.isArray(release.assets) ? release.assets : []
  const asset = assets.find((candidate) => candidate?.name === assetName)
  if (asset === undefined) {
    throw new CliPluginError(
      'ASSET_NOT_FOUND',
      `Release ${release.tag_name ?? '(unknown)'} does not provide ${assetName}`,
    )
  }
  const url = asset.browser_download_url
  if (typeof url !== 'string' || !url.startsWith(trustedDownloadPrefix)) {
    throw new CliPluginError('UNTRUSTED_DOWNLOAD_URL', 'The release asset URL is not on the trusted GitHub download host')
  }
  const digest = typeof asset.digest === 'string' ? asset.digest.trim() : ''
  const match = /^sha256:([0-9a-fA-F]{64})$/.exec(digest)
  if (match === null) {
    throw new CliPluginError(
      'MISSING_DIGEST',
      'The release asset has no published sha256 digest; refusing to install an unverified binary',
    )
  }
  return {
    tag: typeof release.tag_name === 'string' ? release.tag_name : null,
    assetName,
    url,
    size: typeof asset.size === 'number' ? asset.size : null,
    digest: `sha256:${match[1].toLowerCase()}`,
    digestHex: match[1].toLowerCase(),
  }
}

function timeoutSignal(signal, ms) {
  const timeout = AbortSignal.timeout(ms)
  return typeof signal === 'undefined' ? timeout : AbortSignal.any([signal, timeout])
}

async function requestArchive(url, { fetchImpl, digestHex, signal }) {
  let response
  try {
    response = await fetchImpl(url, {
      redirect: 'follow',
      headers: { 'User-Agent': USER_AGENT, Accept: 'application/octet-stream' },
      signal: timeoutSignal(signal, 120000),
    })
  } catch (error) {
    throw new CliPluginError('DOWNLOAD_FAILED', error instanceof Error ? error.message : String(error))
  }
  if (!response.ok) {
    throw new CliPluginError('DOWNLOAD_FAILED', `Download failed with HTTP ${response.status}`)
  }
  const declared = Number(response.headers.get('content-length') ?? 0)
  if (Number.isFinite(declared) && declared > MAX_ARCHIVE_BYTES) {
    throw new CliPluginError('ARCHIVE_TOO_LARGE', 'The release archive exceeds the size limit')
  }
  const chunks = []
  let total = 0
  if (response.body !== null && typeof response.body?.getReader === 'function') {
    const reader = response.body.getReader()
    try {
      for (;;) {
        const { done, value } = await reader.read()
        if (done) break
        if (value === undefined) continue
        total += value.byteLength
        if (total > MAX_ARCHIVE_BYTES) {
          await reader.cancel().catch(() => {})
          throw new CliPluginError('ARCHIVE_TOO_LARGE', 'The release archive exceeds the size limit')
        }
        chunks.push(Buffer.from(value))
      }
    } finally {
      reader.releaseLock()
    }
  } else {
    const buffered = Buffer.from(await response.arrayBuffer())
    total = buffered.length
    if (total > MAX_ARCHIVE_BYTES) {
      throw new CliPluginError('ARCHIVE_TOO_LARGE', 'The release archive exceeds the size limit')
    }
    chunks.push(buffered)
  }
  const buffer = Buffer.concat(chunks, total)
  if (sha256Hex(buffer) !== digestHex) {
    throw new CliPluginError('DIGEST_MISMATCH', 'The downloaded archive does not match its published SHA-256 digest')
  }
  return buffer
}

async function extractArchive(zipPath, destination, platform) {
  try {
    await fs.mkdir(destination, { recursive: true })
    if (platform === 'win32') {
      const escape = (value) => value.replaceAll("'", "''")
      const command = `Expand-Archive -LiteralPath '${escape(zipPath)}' -DestinationPath '${escape(destination)}' -Force`
      await execFile('powershell.exe', ['-NoProfile', '-NonInteractive', '-Command', command], {
        timeout: 60000,
        maxBuffer: 1024 * 1024,
        windowsHide: true,
      })
    } else {
      await execFile('unzip', ['-oq', zipPath, '-d', destination], {
        timeout: 60000,
        maxBuffer: 1024 * 1024,
      })
    }
  } catch (error) {
    const detail = error?.stderr ? String(error.stderr).trim() : error instanceof Error ? error.message : String(error)
    throw new CliPluginError('EXTRACT_FAILED', `Could not extract the release archive: ${detail}`)
  }
}

async function replaceBinary(extractedBinary, destination, { platform, overwrite, extractedInfo }) {
  const directory = path.dirname(destination)
  await fs.mkdir(directory, { recursive: true })
  const tempPath = path.join(directory, `.${path.basename(destination)}.${process.pid}.${Date.now()}.tmp`)
  const backupPath = `${destination}.bak-${process.pid}-${Date.now()}`
  let previousMode = null
  let hadDestination = false
  try {
    try {
      const stat = await fs.stat(destination)
      hadDestination = stat.isFile()
      if (hadDestination && platform !== 'win32') previousMode = stat.mode & 0o777
    } catch {
      hadDestination = false
    }
    if (hadDestination && !overwrite) {
      throw new CliPluginError('ALREADY_INSTALLED', `dance-replacement already exists at ${destination}; confirm overwrite to replace it`)
    }
    await fs.copyFile(extractedBinary, tempPath)
    if (platform !== 'win32') await fs.chmod(tempPath, previousMode ?? 0o755)
    if (hadDestination) await fs.rename(destination, backupPath)
    try {
      await fs.rename(tempPath, destination)
    } catch (error) {
      if (hadDestination) await fs.rename(backupPath, destination).catch(() => {})
      throw error
    }
    const installedInfo = await inspectBinary(destination, { platform })
    if (!installedInfo.helpOk) {
      await fs.unlink(destination).catch(() => {})
      if (hadDestination) await fs.rename(backupPath, destination).catch(() => {})
      throw new CliPluginError(
        'INSTALL_VERIFICATION_FAILED',
        installedInfo.error || 'The installed binary failed its --help smoke check',
      )
    }
    if (hadDestination) await fs.unlink(backupPath).catch(() => {})
    return { installedInfo, hadDestination, extractedInfo }
  } catch (error) {
    await fs.unlink(tempPath).catch(() => {})
    throw error
  }
}

/**
 * Download and install the latest official release binary. Requires a published
 * SHA-256 digest and an executable that passes the --help smoke check. Does not
 * modify PATH, configuration, downloads, or RunningHub resources.
 */
export async function installCli({
  overwrite = false,
  platform = process.platform,
  arch = process.arch,
  env = process.env,
  homeDir = os.homedir(),
  installPath,
  fetchImpl = globalThis.fetch,
  releaseApiUrl = RELEASE_API_URL,
  trustedDownloadPrefix = TRUSTED_DOWNLOAD_PREFIX,
  signal,
  timeoutMs = 15000,
} = {}) {
  const destination = installPath
    ? path.resolve(installPath)
    : defaultInstallPath({ platform, env, homeDir })
  try {
    const platformInfo = platformAsset(platform, arch)
    if (platformInfo === null) {
      throw new CliPluginError(
        'UNSUPPORTED_PLATFORM',
        `No release asset is configured for ${platform}-${arch}`,
      )
    }
    if (await isFile(destination)) {
      if (!overwrite) {
        throw new CliPluginError(
          'ALREADY_INSTALLED',
          `dance-replacement already exists at ${destination}; confirm overwrite to replace it`,
        )
      }
    }
    if (typeof fetchImpl !== 'function') {
      throw new CliPluginError('NO_FETCH', 'This Host has no HTTP fetch implementation')
    }
    let release
    try {
      const response = await fetchImpl(releaseApiUrl, {
        headers: {
          'User-Agent': USER_AGENT,
          Accept: 'application/vnd.github+json',
          'X-GitHub-Api-Version': '2022-11-28',
        },
        signal: timeoutSignal(signal, timeoutMs),
      })
      if (!response.ok) {
        throw new CliPluginError('RELEASE_LOOKUP_FAILED', `GitHub release lookup failed with HTTP ${response.status}`)
      }
      release = await response.json()
    } catch (error) {
      if (error instanceof CliPluginError) throw error
      throw new CliPluginError(
        'RELEASE_LOOKUP_FAILED',
        `Could not read the latest GitHub release: ${error instanceof Error ? error.message : String(error)}`,
      )
    }
    const asset = selectReleaseAsset(release, {
      assetName: platformInfo.assetName,
      trustedDownloadPrefix,
    })
    const archive = await requestArchive(asset.url, {
      fetchImpl,
      digestHex: asset.digestHex,
      signal,
    })
    const temporaryRoot = await fs.mkdtemp(path.join(os.tmpdir(), 'dsh-dance-replacement-'))
    try {
      const archivePath = path.join(temporaryRoot, asset.assetName)
      const extractDirectory = path.join(temporaryRoot, 'extract')
      await fs.writeFile(archivePath, archive)
      await extractArchive(archivePath, extractDirectory, platform)
      const extractedPath = path.join(extractDirectory, platformInfo.binaryName)
      if (!(await isFile(extractedPath))) {
        throw new CliPluginError('EXTRACT_FAILED', `The archive did not contain ${platformInfo.binaryName}`)
      }
      if (platform !== 'win32') await fs.chmod(extractedPath, 0o755)
      const extractedInfo = await inspectBinary(extractedPath, { platform, timeoutMs: 10000 })
      if (!extractedInfo.helpOk) {
        throw new CliPluginError(
          'INVALID_RELEASE_BINARY',
          extractedInfo.error || 'The downloaded binary failed its --help smoke check',
        )
      }
      let previousInfo = null
      if (await isFile(destination)) {
        previousInfo = await inspectBinary(destination, { platform, timeoutMs: 10000 })
      }
      const { installedInfo, hadDestination } = await replaceBinary(extractedPath, destination, {
        platform,
        overwrite,
        extractedInfo,
      })
      return {
        ok: true,
        installed: true,
        path: destination,
        replaced: hadDestination,
        previousVersion: previousInfo?.version ?? null,
        version: installedInfo.version,
        release: {
          tag: asset.tag,
          assetName: asset.assetName,
          digest: asset.digest,
          verified: true,
        },
        binary: publicBinary({ ...installedInfo, source: 'default', defaultPath: destination }),
      }
    } finally {
      await fs.rm(temporaryRoot, { recursive: true, force: true }).catch(() => {})
    }
  } catch (error) {
    return failure(error)
  }
}
