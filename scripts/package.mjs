import { execFileSync } from 'node:child_process'
import { copyFileSync, mkdirSync, mkdtempSync, renameSync, rmSync } from 'node:fs'
import { resolve } from 'node:path'

process.chdir(import.meta.dirname + '/..')
const host = execFileSync('rustc', ['-vV'], { encoding: 'utf8' }).match(/^host: (\S+)/m)?.[1]
const platform = {
  'aarch64-apple-darwin': 'macos-arm64',
  'x86_64-apple-darwin': 'macos-x64',
  'x86_64-pc-windows-msvc': 'windows-x64',
}[host]
if (!platform) throw new Error(`不支持的 Rust 平台：${host}`)

const windows = process.platform === 'win32'
const binary = windows ? 'dance-replacement.exe' : 'dance-replacement'
const output = resolve('target/packages')
const archive = `dance-replacement-${platform}.zip`

function run(command, args, cwd) {
  execFileSync(command, args, { cwd, stdio: 'inherit' })
}

for (const args of [['install', '--frozen-lockfile'], ['build']]) {
  run(windows ? 'cmd.exe' : 'pnpm', windows ? ['/d', '/c', 'pnpm', ...args] : args, 'crates/web/frontend')
}
run('cargo', ['build', '--locked', '--release', '--bin', 'dance-replacement', '--target-dir', 'target'])
const executable = resolve('target/release', binary)
run(executable, ['--help'])

mkdirSync(output, { recursive: true })
const stage = mkdtempSync(`${output}/stage-`)
try {
  copyFileSync(executable, resolve(stage, binary))
  copyFileSync('LICENSE', resolve(stage, 'LICENSE'))
  copyFileSync('crates/rh-cli/LICENSE', resolve(stage, 'LICENSE-rh'))
  if (windows) {
    run('powershell.exe', ['-NoProfile', '-Command', `Compress-Archive -Path ${binary},LICENSE,LICENSE-rh -DestinationPath ${archive} -ErrorAction Stop`], stage)
  } else {
    run('zip', ['-q', archive, binary, 'LICENSE', 'LICENSE-rh'], stage)
  }
  renameSync(resolve(stage, archive), resolve(output, archive))
  console.log(resolve(output, archive))
} finally {
  rmSync(stage, { recursive: true, force: true })
}
