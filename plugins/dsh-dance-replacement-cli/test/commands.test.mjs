import assert from 'node:assert/strict'
import { promises as fs } from 'node:fs'
import os from 'node:os'
import path from 'node:path'
import test from 'node:test'
import { defaultInstallPath } from '../cli.js'
import { apply, formatCliStatus, formatInitGuide } from '../index.js'

test('formatCliStatus produces a concise human-readable report', () => {
  const text = formatCliStatus({
    workdir: '/workspace',
    binary: {
      found: true,
      path: '/home/user/.local/bin/dance-replacement',
      source: 'PATH',
      version: '1.2.3',
      helpOk: true,
      defaultPath: '/home/user/.local/bin/dance-replacement',
    },
    install: {
      path: '/home/user/.local/bin/dance-replacement',
      exists: true,
      matchesActive: true,
    },
    config: {
      workdirFile: '/workspace/.dance-replacement.toml',
      workdirExists: true,
      show: {
        api_key: { value: 'abcd****', source: 'workdir' },
        output_dir: { value: '/workspace/rh-output', source: 'workdir' },
        download_dir: { value: '/workspace/downloads/douyin', source: 'workdir' },
        database_path: { value: '/workspace/.rh/rh.sqlite3', source: 'workdir' },
        output_node: { value: null, source: 'default' },
        person_image: { value: null, source: 'workdir', builtin: true },
      },
      doctor: { status: 'ok', checks: [] },
      errors: [],
    },
    resources: {
      downloads: { files: 2, bytes: 2048 },
      outputs: { files: 1, bytes: 4096 },
      apps: { count: 3 },
    },
  })
  assert.match(text, /1\.2\.3/)
  assert.match(text, /--help 通过/)
  assert.match(text, /API Key：已设置（来源：workdir）/)
  assert.match(text, /下载 2 个文件/)
  assert.match(text, /RunningHub 应用 3 个/)
})

test('formatInitGuide guides configuration and reports doctor issues', () => {
  const text = formatInitGuide({
    path: '/project/.dance-replacement.toml',
    created: true,
    status: {
      binary: { found: true },
      config: {
        show: {
          api_key: { value: null, source: 'default' },
          output_dir: { value: '/project/rh-output', source: 'workdir' },
          download_dir: { value: '/project/downloads/douyin', source: 'workdir' },
          database_path: { value: '/project/.rh/rh.sqlite3', source: 'workdir' },
          output_node: { value: null, source: 'default' },
          person_image: { value: null, source: 'workdir', builtin: true },
        },
        doctor: {
          status: 'needs_attention',
          checks: [
            { key: 'api_key', ok: false, next: 'dance-replacement config set api_key' },
            { key: 'output_dir', ok: true },
          ],
        },
        errors: [],
      },
    },
  })
  assert.match(text, /已初始化工作目录配置：\/project\/\.dance-replacement\.toml/)
  assert.match(text, /API Key：未设置（来源：默认值）/)
  assert.match(text, /输出目录 output_dir：\/project\/rh-output（来源：工作目录）/)
  assert.match(text, /人物参考图 person_image：内置人物图/)
  assert.match(text, /配置检查：needs_attention/)
  assert.match(text, /- api_key：下一步 dance-replacement config set api_key/)
  assert.match(text, /dance-replacement config set output_dir <新路径>/)
  assert.match(text, /不要在本聊天中粘贴密钥/)
  assert.match(text, /直接回复我/)
  assert.match(text, /\/dance-replacement-setup/)

  const missingCli = formatInitGuide({
    path: '/project/.dance-replacement.toml',
    created: false,
    status: { binary: { found: false } },
  })
  assert.match(missingCli, /工作目录配置已存在，未做修改/)
  assert.match(missingCli, /请先执行 \/dance-cli-install/)
  assert.match(missingCli, /\/dance-replacement-setup/)
})

test('plugin exposes the main and setup skills with their invocation policies', async () => {
  let providerFactory
  const ctx = {
    effect(fn) {
      return fn()
    },
    skills: {
      registerProvider(factory) {
        providerFactory = factory
        return () => {}
      },
    },
    inject() {},
  }
  apply(ctx)
  const provider = providerFactory()
  const list = await provider.list()
  assert.deepEqual(list.map((skill) => skill.name).sort(), ['dance-replacement-cli', 'dance-replacement-setup'])
  const setup = list.find((skill) => skill.name === 'dance-replacement-setup')
  assert.equal(setup.invocation.modelInvocable, false)
  assert.equal(setup.invocation.userInvocable, true)
  const loaded = await provider.get(setup, {})
  assert.equal(loaded.name, 'dance-replacement-setup')
  assert.match(loaded.content, /# 安装和配置 dance-replacement/)
  assert.equal(await provider.get({ name: 'missing' }, {}), undefined)
})

test('commands are registered and can initialize a workspace safely', async (t) => {
  const directory = await fs.mkdtemp(path.join(os.tmpdir(), 'dsh-dance-commands-test-'))
  t.after(() => fs.rm(directory, { recursive: true, force: true }))

  const commands = new Map()
  const disposers = []
  const scope = {
    effect(fn) {
      const disposer = fn()
      if (typeof disposer === 'function') disposers.push(disposer)
      return disposer
    },
    get() { return undefined },
    sessions: {
      get(id) {
        return id === 'session-1' ? { id, header: { cwd: directory } } : undefined
      },
    },
    commands: {
      register(definition) {
        commands.set(definition.name, definition)
        return () => commands.delete(definition.name)
      },
    },
  }
  const ctx = {
    effect(fn) {
      const disposer = fn()
      if (typeof disposer === 'function') disposers.push(disposer)
      return disposer
    },
    skills: { registerProvider() { return () => {} } },
    inject(dependencies, callback) {
      if (dependencies.includes('commands') && dependencies.includes('sessions')) callback(scope)
    },
  }

  apply(ctx)
  assert.deepEqual([...commands.keys()].sort(), ['dance-cli-init', 'dance-cli-install', 'dance-cli-status'])
  assert.equal(commands.get('dance-cli-install').input.hint, '[--overwrite]')

  const invocation = {
    agent: { id: 'session-1' },
    rawInput: '',
    signal: new AbortController().signal,
    attachments: [],
    commandId: 'test-command',
  }
  const initialized = await commands.get('dance-cli-init').handler(invocation)
  assert.equal(initialized.kind, 'success')
  assert.match(initialized.text, /已初始化工作目录配置/)
  assert.match(initialized.text, /\/dance-replacement-setup/)
  assert.match(await fs.readFile(path.join(directory, '.dance-replacement.toml'), 'utf8'), /download_dir = "downloads\/douyin"/)
  const existing = await commands.get('dance-cli-init').handler(invocation)
  assert.equal(existing.kind, 'success')
  assert.match(existing.text, /已存在，未做修改/)

  const badInstall = await commands.get('dance-cli-install').handler({ ...invocation, rawInput: '--bad' })
  assert.equal(badInstall.kind, 'error')
  assert.match(badInstall.text, /用法：\/dance-cli-install \[--overwrite\]/)
  const badStatus = await commands.get('dance-cli-status').handler({ ...invocation, rawInput: 'extra' })
  assert.equal(badStatus.kind, 'error')
  assert.match(badStatus.text, /用法：\/dance-cli-status/)

  for (const dispose of disposers) dispose()
})

test('dance-cli-install also installs a managed DSH project skill', async (t) => {
  const directory = await fs.mkdtemp(path.join(os.tmpdir(), 'dsh-dance-install-skill-test-'))
  const repository = path.join(directory, 'repo')
  await fs.mkdir(path.join(repository, '.git'), { recursive: true })
  const home = path.join(directory, 'home')
  await fs.mkdir(home, { recursive: true })
  const originalHome = process.env.HOME
  const originalLocalAppData = process.env.LOCALAPPDATA
  process.env.HOME = home
  process.env.LOCALAPPDATA = path.join(home, 'AppData', 'Local')
  t.after(async () => {
    if (originalHome === undefined) delete process.env.HOME
    else process.env.HOME = originalHome
    if (originalLocalAppData === undefined) delete process.env.LOCALAPPDATA
    else process.env.LOCALAPPDATA = originalLocalAppData
    await fs.rm(directory, { recursive: true, force: true })
  })

  const installPath = defaultInstallPath({ platform: process.platform, env: process.env, homeDir: home })
  await fs.mkdir(path.dirname(installPath), { recursive: true })
  await fs.writeFile(installPath, 'existing binary')

  const commands = new Map()
  const disposers = []
  const scope = {
    effect(fn) {
      const disposer = fn()
      if (typeof disposer === 'function') disposers.push(disposer)
      return disposer
    },
    get() { return undefined },
    sessions: {
      get(id) {
        return id === 'session-1' ? { id, header: { cwd: repository } } : undefined
      },
    },
    commands: {
      register(definition) {
        commands.set(definition.name, definition)
        return () => commands.delete(definition.name)
      },
    },
  }
  const ctx = {
    effect(fn) {
      const disposer = fn()
      if (typeof disposer === 'function') disposers.push(disposer)
      return disposer
    },
    skills: { registerProvider() { return () => {} } },
    inject(dependencies, callback) {
      if (dependencies.includes('commands') && dependencies.includes('sessions')) callback(scope)
    },
  }
  apply(ctx)
  const install = commands.get('dance-cli-install')
  const invocation = {
    agent: { id: 'session-1' },
    rawInput: '',
    signal: new AbortController().signal,
    attachments: [],
    commandId: 'test-install-command',
  }
  const first = await install.handler(invocation)
  assert.equal(first.kind, 'error')
  assert.match(first.text, /已为当前项目安装技能/)
  assert.match(first.text, /dance-replacement-setup/)
  const skillPath = path.join(repository, '.dsh', 'skills', 'dance-replacement-cli', 'SKILL.md')
  const content = await fs.readFile(skillPath, 'utf8')
  assert.match(content, /name: dance-replacement-cli/)
  assert.match(content, /managed-by: dsh-dance-replacement-cli/)
  assert.doesNotMatch(content, /disable-model-invocation/)
  const setupPath = path.join(repository, '.dsh', 'skills', 'dance-replacement-setup', 'SKILL.md')
  const setupContent = await fs.readFile(setupPath, 'utf8')
  assert.match(setupContent, /name: dance-replacement-setup/)
  assert.match(setupContent, /disable-model-invocation: true/)
  assert.match(setupContent, /managed-by: dsh-dance-replacement-cli/)

  const second = await install.handler(invocation)
  assert.equal(second.kind, 'error')
  assert.match(second.text, /当前项目技能已是最新/)
  for (const dispose of disposers) dispose()
})
