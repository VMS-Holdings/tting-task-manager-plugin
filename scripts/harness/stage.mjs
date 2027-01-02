// Puts a plugin into a folder laid out like its bundle, with the server built for this computer, so that it runs without a release.
import { chmodSync, copyFileSync, cpSync, existsSync, mkdirSync, readFileSync, readdirSync, renameSync, rmSync, statSync, writeFileSync } from 'node:fs'
import { basename, delimiter, dirname, join } from 'node:path'
import { spawn, spawnSync } from 'node:child_process'
import { BUNDLE_ALLOW, ROOT, readJson, walk } from '../lib.mjs'

const EXE = process.platform === 'win32' ? '.exe' : ''
export const PLATFORM = `${{ win32: 'windows', darwin: 'macos', linux: 'linux' }[process.platform] ?? process.platform}-${process.arch}`

/** cargo is not always on PATH: rustup knows where it is. */
export function withCargo() {
  if (spawnSync('cargo', ['--version']).status === 0) return process.env
  const r = spawnSync('rustup', ['which', 'cargo'], { encoding: 'utf8' })
  if (r.status !== 0) throw new Error('cargo is missing: install a stable Rust toolchain with rustup')
  return { ...process.env, PATH: `${dirname(r.stdout.trim())}${delimiter}${process.env.PATH}` }
}

const run = (cmd, args, opts) => new Promise((resolve, reject) => {
  const p = spawn(cmd, args, { stdio: 'inherit', ...opts })
  p.on('error', reject)
  p.on('exit', (code) => (code === 0 ? resolve() : reject(new Error(`${cmd} ${args.join(' ')} exited with ${code}`))))
})

/** A build.mjs that puts more than the server into the bundle, such as fonts, is run as it is. */
const buildsMore = (dir) => existsSync(join(dir, 'build.mjs')) && /\bcpSync\(|\bwriteFileSync\(|['"]ui['"]/.test(readFileSync(join(dir, 'build.mjs'), 'utf8'))

/**
 * Builds the server for this computer, without the release optimizations, and writes `<out>/bin/`. `locked` builds like a release:
 * from Cargo.lock as it is, without writing to it.
 */
export async function buildServer(dir, out, { locked = false } = {}) {
  const m = readJson(join(dir, 'plugin.json'))
  const name = basename(m.server.bin)
  const to = join(out, dirname(m.server.bin))
  mkdirSync(to, { recursive: true })
  if (existsSync(join(dir, 'Cargo.toml')) && !buildsMore(dir)) {
    const target = join(ROOT, 'target')
    await run('cargo', ['build', '--quiet', ...(locked ? ['--locked'] : [])], { cwd: dir, env: { ...withCargo(), CARGO_TARGET_DIR: target } })
    place(join(target, 'debug', name + EXE), join(to, name + EXE))
  } else if (existsSync(join(dir, 'build.mjs'))) {
    await run(process.execPath, ['build.mjs', '--platform', PLATFORM, '--out', out], { cwd: dir, env: withCargo() })
  } else cpSync(join(dir, 'bin'), join(out, 'bin'), { recursive: true })
}

/** A new file each time: macOS kills a program whose file was changed in place. */
function place(from, to) {
  const next = `${to}.new`
  copyFileSync(from, next)
  chmodSync(next, 0o755)
  rmSync(to, { force: true })
  renameSync(next, to)
}

/**
 * Makes `out` hold the same files as the bundle would, except what the build makes. Writes only what changed; returns the names.
 * What it copied is noted next to `out`, so that a file removed from the plugin goes and one the build made stays.
 */
export function copyFiles(dir, out) {
  const changed = []
  const list = `${out}.files.json`
  const before = existsSync(list) ? readJson(list) : []
  const now = []
  for (const top of BUNDLE_ALLOW.filter((n) => n !== 'bin' || !existsSync(join(dir, 'build.mjs')))) {
    const from = join(dir, top)
    if (existsSync(from) && statSync(from).isFile()) { copy(from, join(out, top), top); continue }
    const have = existsSync(from) ? walk(from) : []
    for (const f of have) copy(join(from, f), join(out, top, f), `${top}/${f}`)
  }
  for (const f of before.filter((f) => !now.includes(f))) {
    rmSync(join(out, f), { force: true })
    changed.push(f)
    for (let d = dirname(join(out, f)); d !== out && existsSync(d) && !readdirSync(d).length; d = dirname(d)) rmSync(d, { recursive: true })
  }
  mkdirSync(out, { recursive: true })
  writeFileSync(list, JSON.stringify(now))
  function copy(a, b, name) {
    now.push(name)
    const next = readFileSync(a)
    if (existsSync(b) && readFileSync(b).equals(next)) return
    mkdirSync(dirname(b), { recursive: true })
    writeFileSync(b, next)
    if (top(name) === 'bin' || top(name) === 'scripts') chmodSync(b, 0o755)
    changed.push(name)
  }
  function top(name) { return name.split('/')[0] }
  return changed
}

/** A `.tar.gz` of `npm run package`, unpacked. */
export function unpack(file, out) {
  mkdirSync(out, { recursive: true })
  if (spawnSync('tar', ['-xzf', file, '-C', out], { stdio: 'inherit' }).status !== 0) throw new Error(`cannot unpack ${file}`)
}
