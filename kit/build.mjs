// Compiles a Rust plugin's server for one platform. A plugin's build.mjs is two lines: it imports this and calls build('<id>').
import { copyFileSync, mkdirSync } from 'node:fs'
import { dirname, join } from 'node:path'
import { spawnSync } from 'node:child_process'
import { fileURLToPath } from 'node:url'
import { parseArgs } from 'node:util'

// musl links the Linux server statically, so it runs on any glibc version.
const TARGETS = {
  'windows-x64': 'x86_64-pc-windows-msvc',
  'macos-arm64': 'aarch64-apple-darwin',
  'macos-x64': 'x86_64-apple-darwin',
  'linux-x64': 'x86_64-unknown-linux-musl',
  'linux-arm64': 'aarch64-unknown-linux-musl',
}

const ROOT = dirname(dirname(fileURLToPath(import.meta.url)))

/** `node build.mjs --platform <platform> --out <dir>` writes <dir>/bin/<id>. */
export function build(id) {
  const { values } = parseArgs({ options: { platform: { type: 'string' }, out: { type: 'string' } } })
  const target = TARGETS[values.platform]
  if (!target || !values.out) {
    console.error(`usage: node build.mjs --platform <${Object.keys(TARGETS).join('|')}> --out <dir>`)
    process.exit(2)
  }

  // The bundled SQLite is C: musl targets build it with musl-gcc (Debian/Ubuntu package musl-tools) for the runner's own
  // architecture. GitHub runners get the package here because workflow files need a token with the workflow scope.
  const musl = target.endsWith('-musl')
  if (musl && spawnSync('musl-gcc', ['--version']).status !== 0) {
    if (process.env.GITHUB_ACTIONS === 'true') {
      spawnSync('sudo', ['apt-get', 'install', '-y', '--no-install-recommends', 'musl-tools'], { stdio: 'inherit' })
    } else {
      console.error('musl-gcc is missing: install musl-tools')
      process.exit(1)
    }
  }
  const cc = musl ? { [`CC_${target.replaceAll('-', '_')}`]: 'musl-gcc' } : {}
  const targetDir = join(ROOT, 'target')
  const run = (cmd, args) =>
    spawnSync(cmd, args, { cwd: join(ROOT, 'plugins', id), stdio: 'inherit', env: { ...process.env, ...cc, CARGO_TARGET_DIR: targetDir } }).status

  run('rustup', ['target', 'add', target])
  if (run('cargo', ['build', '--release', '--locked', '--target', target]) !== 0) process.exit(1)

  const exe = values.platform === 'windows-x64' ? `${id}.exe` : id
  mkdirSync(join(values.out, 'bin'), { recursive: true })
  copyFileSync(join(targetDir, target, 'release', exe), join(values.out, 'bin', exe))
}
