import assert from 'node:assert/strict'
import { execFileSync } from 'node:child_process'
import { promises as fs } from 'node:fs'
import http from 'node:http'
import os from 'node:os'
import path from 'node:path'
import test from 'node:test'
import {
  getStatus,
  initConfig,
  inspectBinary,
  inspectWorkspace,
  installCli,
  installProjectSkill,
  selectReleaseAsset,
  sha256Hex,
} from '../cli.js'

async function temporaryDirectory(t) {
  const directory = await fs.mkdtemp(path.join(os.tmpdir(), 'dsh-dance-replacement-test-'))
  t.after(() => fs.rm(directory, { recursive: true, force: true }))
  return directory
}

function hasCommand(command, args = ['--version']) {
  try {
    execFileSync(command, args, { stdio: 'ignore' })
    return true
  } catch {
    return false
  }
}

test('inspectBinary validates an executable using --help', { skip: process.platform === 'win32' }, async (t) => {
  const directory = await temporaryDirectory(t)
  const binary = path.join(directory, 'dance-replacement')
  await fs.writeFile(
    binary,
    ['#!/bin/sh', 'echo "dance-replacement 9.9.9 · test"', 'echo "config model dance rh"'].join('\n'),
    { mode: 0o755 },
  )
  const info = await inspectBinary(binary, { platform: 'darwin' })
  assert.equal(info.exists, true)
  assert.equal(info.executable, true)
  assert.equal(info.helpOk, true)
  assert.equal(info.version, '9.9.9')
  assert.deepEqual(info.missingCommands, [])
})

test('initConfig creates defaults once and never overwrites', async (t) => {
  const directory = await temporaryDirectory(t)
  const first = await initConfig({ cwd: directory })
  assert.equal(first.ok, true)
  assert.equal(first.created, true)
  const content = await fs.readFile(first.path, 'utf8')
  assert.match(content, /download_dir = "downloads\/douyin"/)
  assert.match(content, /output_dir = "rh-output"/)
  assert.match(content, /database_path = "\.rh\/rh\.sqlite3"/)
  assert.match(content, /person_image = "builtin"/)
  assert.doesNotMatch(content, /api_key/)

  await fs.writeFile(first.path, 'output_dir = "custom-output"\n')
  const second = await initConfig({ cwd: directory })
  assert.equal(second.ok, true)
  assert.equal(second.created, false)
  assert.equal(await fs.readFile(first.path, 'utf8'), 'output_dir = "custom-output"\n')
})

test('inspectWorkspace detects repository layout and workspace configuration', async (t) => {
  const directory = await temporaryDirectory(t)

  const configured = path.join(directory, 'configured', 'nested')
  await fs.mkdir(configured, { recursive: true })
  await fs.writeFile(path.join(directory, 'configured', '.dance-replacement.toml'), 'download_dir = "downloads/douyin"\n')
  const configResult = await inspectWorkspace({ cwd: configured })
  assert.equal(configResult.relevant, true)
  assert.equal(configResult.reason, 'config')
  assert.equal(configResult.projectRoot, path.join(directory, 'configured'))

  const repository = path.join(directory, 'repository', 'nested')
  await fs.mkdir(path.join(directory, 'repository', 'crates', 'cli'), { recursive: true })
  await fs.mkdir(path.join(directory, 'repository', 'crates', 'rh-cli'), { recursive: true })
  await fs.writeFile(path.join(directory, 'repository', 'crates', 'cli', 'Cargo.toml'), '[package]\nname = "cli"\n')
  await fs.writeFile(path.join(directory, 'repository', 'crates', 'rh-cli', 'Cargo.toml'), '[package]\nname = "rh"\n')
  await fs.mkdir(repository, { recursive: true })
  const repoResult = await inspectWorkspace({ cwd: repository })
  assert.equal(repoResult.relevant, true)
  assert.equal(repoResult.reason, 'project')
  assert.equal(repoResult.projectRoot, path.join(directory, 'repository'))

  const unrelated = path.join(directory, 'unrelated')
  await fs.mkdir(unrelated, { recursive: true })
  const unrelatedResult = await inspectWorkspace({ cwd: unrelated })
  assert.equal(unrelatedResult.relevant, false)
  assert.equal(unrelatedResult.reason, 'none')
  assert.equal(unrelatedResult.projectRoot, null)
})

test('installProjectSkill writes a managed project skill and protects unmanaged files', async (t) => {
  const directory = await temporaryDirectory(t)
  const repository = path.join(directory, 'repo')
  await fs.mkdir(path.join(repository, '.git'), { recursive: true })
  const nested = path.join(repository, 'sub', 'dir')
  await fs.mkdir(nested, { recursive: true })

  const first = await installProjectSkill({
    cwd: nested,
    name: 'dance-replacement-cli',
    description: 'Use the CLI',
    body: '# dance-replacement CLI\n\nUse the installed CLI.',
  })
  assert.equal(first.ok, true)
  assert.equal(first.created, true)
  assert.equal(first.projectRoot, repository)
  const skillPath = path.join(repository, '.dsh', 'skills', 'dance-replacement-cli', 'SKILL.md')
  let content = await fs.readFile(skillPath, 'utf8')
  assert.match(content, /^---\nname: dance-replacement-cli\n/)
  assert.match(content, /description: "Use the CLI"/)
  assert.match(content, /managed-by: dsh-dance-replacement-cli/)
  assert.match(content, /# dance-replacement CLI/)
  assert.doesNotMatch(content, /disable-model-invocation/)

  const second = await installProjectSkill({
    cwd: nested,
    name: 'dance-replacement-cli',
    description: 'Use the CLI',
    body: '# dance-replacement CLI\n\nUse the installed CLI.',
  })
  assert.equal(second.ok, true)
  assert.equal(second.unchanged, true)

  const updated = await installProjectSkill({
    cwd: nested,
    name: 'dance-replacement-cli',
    description: 'Use the CLI',
    body: '# Updated instructions',
  })
  assert.equal(updated.ok, true)
  assert.equal(updated.updated, true)
  content = await fs.readFile(skillPath, 'utf8')
  assert.match(content, /# Updated instructions/)

  const setup = await installProjectSkill({
    cwd: nested,
    name: 'dance-replacement-setup',
    description: 'Guided setup',
    body: '# Setup instructions',
    disableModelInvocation: true,
  })
  assert.equal(setup.ok, true)
  const setupPath = path.join(repository, '.dsh', 'skills', 'dance-replacement-setup', 'SKILL.md')
  const setupContent = await fs.readFile(setupPath, 'utf8')
  assert.match(setupContent, /disable-model-invocation: true/)
  assert.match(setupContent, /managed-by: dsh-dance-replacement-cli/)

  const other = path.join(directory, 'other')
  await fs.mkdir(path.join(other, '.git'), { recursive: true })
  const otherSkillDirectory = path.join(other, '.dsh', 'skills', 'dance-replacement-cli')
  await fs.mkdir(otherSkillDirectory, { recursive: true })
  const otherSkillPath = path.join(otherSkillDirectory, 'SKILL.md')
  await fs.writeFile(otherSkillPath, 'custom skill\n')
  const blocked = await installProjectSkill({
    cwd: other,
    name: 'dance-replacement-cli',
    description: 'Use the CLI',
    body: '# dance-replacement CLI',
  })
  assert.equal(blocked.ok, false)
  assert.equal(blocked.error.code, 'SKILL_EXISTS_UNMANAGED')
  assert.equal(await fs.readFile(otherSkillPath, 'utf8'), 'custom skill\n')
})

test('selectReleaseAsset requires a trusted URL and a published sha256 digest', () => {
  const digest = `sha256:${'a'.repeat(64)}`
  assert.throws(
    () => selectReleaseAsset({
      tag_name: 'v1.0.0',
      assets: [{
        name: 'dance-replacement-macos-arm64.zip',
        browser_download_url: 'https://evil.example/dance-replacement-macos-arm64.zip',
        digest,
      }],
    }, { assetName: 'dance-replacement-macos-arm64.zip' }),
    (error) => error.code === 'UNTRUSTED_DOWNLOAD_URL',
  )
  assert.throws(
    () => selectReleaseAsset({
      tag_name: 'v1.0.0',
      assets: [{
        name: 'dance-replacement-macos-arm64.zip',
        browser_download_url: 'https://github.com/awei183/dance-replacement/releases/download/v1.0.0/dance-replacement-macos-arm64.zip',
      }],
    }, { assetName: 'dance-replacement-macos-arm64.zip' }),
    (error) => error.code === 'MISSING_DIGEST',
  )
})

test('installCli downloads, verifies, extracts, and installs a release binary', {
  skip: process.platform === 'win32' || !hasCommand('zip') || !hasCommand('unzip', ['-v']),
}, async (t) => {
  const directory = await temporaryDirectory(t)
  const buildDirectory = path.join(directory, 'build')
  await fs.mkdir(buildDirectory, { recursive: true })
  await fs.writeFile(
    path.join(buildDirectory, 'dance-replacement'),
    ['#!/bin/sh', 'echo "dance-replacement 4.5.6 · test"', 'echo "config model dance rh"'].join('\n'),
    { mode: 0o755 },
  )
  const archivePath = path.join(directory, 'release.zip')
  execFileSync('zip', ['-q', archivePath, 'dance-replacement'], { cwd: buildDirectory })
  const archive = await fs.readFile(archivePath)
  const digestHex = sha256Hex(archive)

  let origin = ''
  let publishedDigest = digestHex
  const server = http.createServer((request, response) => {
    if (request.url === '/release') {
      response.writeHead(200, { 'content-type': 'application/json' })
      response.end(JSON.stringify({
        tag_name: 'v4.5.6',
        assets: [{
          name: 'dance-replacement-macos-arm64.zip',
          size: archive.length,
          browser_download_url: `${origin}/download/asset.zip`,
          digest: `sha256:${publishedDigest}`,
        }],
      }))
      return
    }
    if (request.url === '/download/asset.zip') {
      response.writeHead(200, {
        'content-type': 'application/zip',
        'content-length': String(archive.length),
      })
      response.end(archive)
      return
    }
    response.writeHead(404)
    response.end()
  })
  await new Promise((resolve) => server.listen(0, '127.0.0.1', resolve))
  t.after(() => new Promise((resolve) => server.close(resolve)))
  origin = `http://127.0.0.1:${server.address().port}`

  const installPath = path.join(directory, 'bin', 'dance-replacement')
  const options = {
    platform: 'darwin',
    arch: 'arm64',
    installPath,
    releaseApiUrl: `${origin}/release`,
    trustedDownloadPrefix: `${origin}/download/`,
    fetchImpl: fetch,
    homeDir: directory,
  }
  const installed = await installCli({ ...options, overwrite: false })
  assert.equal(installed.ok, true, JSON.stringify(installed))
  assert.equal(installed.installed, true)
  assert.equal(installed.version, '4.5.6')
  assert.equal(installed.release.verified, true)
  const finalInfo = await inspectBinary(installPath, { platform: 'darwin' })
  assert.equal(finalInfo.helpOk, true)
  assert.equal(finalInfo.version, '4.5.6')

  const refused = await installCli({ ...options, overwrite: false })
  assert.equal(refused.ok, false)
  assert.equal(refused.error.code, 'ALREADY_INSTALLED')

  await fs.writeFile(
    installPath,
    ['#!/bin/sh', 'echo "dance-replacement 1.2.3 · old"', 'echo "config model dance rh"'].join('\n'),
    { mode: 0o755 },
  )
  const updated = await installCli({ ...options, overwrite: true })
  assert.equal(updated.ok, true, JSON.stringify(updated))
  assert.equal(updated.replaced, true)
  assert.equal(updated.previousVersion, '1.2.3')
  assert.equal(updated.version, '4.5.6')
  assert.equal((await inspectBinary(installPath, { platform: 'darwin' })).version, '4.5.6')

  publishedDigest = '0'.repeat(64)
  const mismatchPath = path.join(directory, 'bin-2', 'dance-replacement')
  const mismatch = await installCli({ ...options, installPath: mismatchPath, overwrite: false })
  assert.equal(mismatch.ok, false)
  assert.equal(mismatch.error.code, 'DIGEST_MISMATCH')
  await assert.rejects(fs.stat(mismatchPath))
})

test('installCli rejects an archive whose declared size exceeds the limit', async (t) => {
  const directory = await temporaryDirectory(t)
  const digestHex = 'a'.repeat(64)
  const fetchImpl = async (url) => {
    if (String(url).includes('/release')) {
      return new Response(JSON.stringify({
        tag_name: 'v1.0.0',
        assets: [{
          name: 'dance-replacement-macos-arm64.zip',
          browser_download_url: 'https://download.example/asset.zip',
          digest: `sha256:${digestHex}`,
          size: 1,
        }],
      }), { status: 200, headers: { 'content-type': 'application/json' } })
    }
    return new Response('x', { status: 200, headers: { 'content-length': String(1024 * 1024 * 1024) } })
  }
  const result = await installCli({
    platform: 'darwin',
    arch: 'arm64',
    installPath: path.join(directory, 'bin', 'dance-replacement'),
    releaseApiUrl: 'https://release.example/latest',
    trustedDownloadPrefix: 'https://download.example/',
    fetchImpl,
    overwrite: false,
  })
  assert.equal(result.ok, false)
  assert.equal(result.error.code, 'ARCHIVE_TOO_LARGE')
})

test('getStatus reports binary, masked config, and local resources', {
  skip: process.platform === 'win32',
}, async (t) => {
  const directory = await temporaryDirectory(t)
  const downloads = path.join(directory, 'downloads')
  const outputs = path.join(directory, 'out')
  const database = path.join(directory, '.rh', 'rh.sqlite3')
  const homeConfig = path.join(directory, 'home-config.toml')
  await fs.mkdir(downloads, { recursive: true })
  await fs.mkdir(outputs, { recursive: true })
  await fs.mkdir(path.dirname(database), { recursive: true })
  await fs.writeFile(path.join(downloads, 'video.mp4'), '12345')
  await fs.writeFile(path.join(outputs, 'result.mp4'), '1234567')
  await fs.writeFile(database, 'sqlite')
  await fs.writeFile(path.join(directory, '.dance-replacement.toml'), 'download_dir = "downloads"\n')
  const show = {
    files: { workdir: path.join(directory, '.dance-replacement.toml'), home: homeConfig },
    api_key: { value: 'abcd****', source: 'workdir' },
    output_dir: { value: outputs, source: 'workdir' },
    database_path: { value: database, source: 'workdir' },
    download_dir: { value: downloads, source: 'workdir' },
    output_node: { value: null, source: 'default' },
    person_image: { value: null, source: 'workdir', builtin: true },
  }
  const fakeCli = path.join(directory, 'fake-cli')
  const script = [
    '#!/bin/sh',
    'case "$*" in',
    '  "--help") printf \'dance-replacement 2.3.4 · test\\nconfig model dance rh\\n\' ;;',
    `  "config show --json") printf '%s' '${JSON.stringify(show)}' ;;`,
    '  "model show --json") printf \'%s\' \'{"builtin":true,"source":"workdir","value":"builtin"}\' ;;',
    '  "config doctor --json") printf \'%s\' \'{"checks":[],"status":"ok"}\' ;;',
    '  "rh --json registry list") printf \'%s\' \'[{"active":true,"id":"app-1","name":"Demo","remote_id":"123","node_count":4}]\' ;;',
    '  *) echo "unexpected $*" >&2; exit 2 ;;',
    'esac',
  ].join('\n')
  await fs.writeFile(fakeCli, script, { mode: 0o755 })

  const status = await getStatus({ cwd: directory, cliPath: fakeCli, platform: 'darwin' })
  assert.equal(status.ok, true)
  assert.equal(status.binary.found, true)
  assert.equal(status.binary.version, '2.3.4')
  assert.equal(status.install.matchesActive, false)
  assert.equal(status.config.workdirExists, true)
  assert.equal(status.config.show.api_key.value, 'abcd****')
  assert.equal(status.config.doctor.status, 'ok')
  assert.equal(status.resources.downloads.exists, true)
  assert.equal(status.resources.downloads.isDirectory, true)
  assert.equal(status.resources.downloads.files, 1)
  assert.equal(status.resources.outputs.files, 1)
  assert.equal(status.resources.database.exists, true)
  assert.equal(status.resources.personImage.builtin, true)
  assert.equal(status.resources.apps.count, 1)
  assert.equal(status.resources.apps.items[0].name, 'Demo')
})
