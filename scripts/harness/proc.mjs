// Runs one plugin's process the way the app does: its storage is made first, `activate` comes next, and `host.*` requests are answered.
// Everything it writes stays in the folder given. There is no model and no other plugin here, so what a plugin does without them shows.
import { existsSync, mkdirSync, readFileSync, readdirSync } from 'node:fs'
import { join } from 'node:path'
import { spawn } from 'node:child_process'
import { createInterface } from 'node:readline'
import { readJson } from '../lib.mjs'

const EXE = process.platform === 'win32' ? '.exe' : ''
export const ACTIVATE_MS = 20_000

/** Null on a Node without SQLite. */
export async function sqliteOf() {
  const warn = process.emitWarning
  process.emitWarning = () => {}
  try { return await import('node:sqlite').catch(() => null) } finally { process.emitWarning = warn }
}

/** The tables the plugin has in its storage, without those SQLite and its full-text search keep for themselves. Null when it cannot be looked at. */
export async function tablesOf(p) {
  const sqlite = await sqliteOf()
  if (!sqlite || !existsSync(p.db)) return null
  const c = new sqlite.DatabaseSync(p.db, { readOnly: true })
  try {
    const all = c.prepare("SELECT name, sql FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'").all()
    const virtual = all.filter((t) => /^CREATE VIRTUAL/i.test(t.sql ?? '')).map((t) => t.name)
    return all.map((t) => t.name).filter((name) => !virtual.some((v) => name === v || name.startsWith(`${v}_`)))
  } finally { c.close() }
}

/**
 * `first`, or when that is over `limit` the quickest of two more tries: a computer that is busy with something else is not held against
 * the plugin.
 */
export async function quickest(first, limit, measure) {
  let best = first
  for (let n = 0; n < 2 && best > limit; n++) {
    await new Promise((r) => setTimeout(r, 300))
    best = Math.min(best, await measure())
  }
  return Math.max(0, Math.round(best))
}

/** Applies `migrations/NNNN_*.sql` like the app, in one transaction. Nothing happens on a Node without SQLite. */
async function prepareStorage(dir, db) {
  const folder = join(dir, 'migrations')
  const files = existsSync(folder) ? readdirSync(folder).filter((f) => f.endsWith('.sql')).sort((a, b) => parseInt(a) - parseInt(b)) : []
  files.forEach((f, i) => { if (parseInt(f) !== i + 1) throw new Error(`migrations/${f} breaks the order 1, 2, 3 …`) })
  const sqlite = await sqliteOf()
  if (!sqlite) return
  const c = new sqlite.DatabaseSync(db)
  try {
    c.exec('PRAGMA journal_mode = WAL')
    c.exec('BEGIN IMMEDIATE')
    const { user_version: found } = c.prepare('PRAGMA user_version').get()
    files.slice(found).forEach((f, i) => {
      try { c.exec(readFileSync(join(folder, f), 'utf8')) } catch (e) { throw new Error(`migrations/${f}: ${e.message}`) }
      c.exec(`PRAGMA user_version = ${found + i + 1}`)
    })
    c.exec('COMMIT')
  } finally { c.close() }
}

const ANSWERS = {
  'host.notify': () => ({ result: null }),
  'host.account': () => ({ result: { country: 'US' } }),
  'host.secret': () => ({ result: { value: null } }),
  'host.set_secret': ({ value }) => ({ result: { set: value != null } }),
  'host.models': () => ({ result: [] }),
}
const refuse = (method) => ({ error: { code: -32000, message: `${method}: not available outside the app` } })

/**
 * `dir` is a folder laid out like the bundle, `data` an empty folder of its own. `before`: what is written in front of the program on its
 * command line. `secret`: the value of every secret the plugin asks for; without it there is none.
 */
export async function startPlugin(dir, data, { lang = 'en', before = [], secret = null } = {}) {
  const m = readJson(join(dir, 'plugin.json'))
  const db = join(data, `${m.id}.sqlite`)
  const tmp = join(data, 'tmp')
  mkdirSync(tmp, { recursive: true })
  await prepareStorage(dir, db)
  const env = { PATH: process.env.PATH, HOME: data, USERPROFILE: data, TMPDIR: tmp, TMP: tmp, TEMP: tmp }
  if (process.env.SystemRoot) env.SystemRoot = process.env.SystemRoot
  for (const [k, v] of Object.entries({ PLUGIN_ID: m.id, PLUGIN_VERSION: m.version, PLUGIN_DIR: dir, PLUGIN_DATA: data, PLUGIN_DB: db, SKILLS_DIR: join(data, 'skills'), LANG: lang })) {
    env[`TTING_OS_${k}`] = v
    env[`TTING_TASK_MANAGER_${k}`] = v
  }
  const bin = join(dir, m.server.bin) + (existsSync(join(dir, m.server.bin)) ? '' : EXE)
  const p = { manifest: m, dir, data, db, env, bin, noise: [], asked: [], stderr: '', logged: 0, ended: false }
  const [cmd, ...args] = [...before, bin, ...(m.server.args ?? [])]
  const child = spawn(cmd, args, { cwd: dir, env })
  p.exit = new Promise((resolve) => child.on('close', (code) => { p.ended = true; for (const w of waiting.values()) w.reject(new Error(`the process ended (${code})`)); waiting.clear(); resolve(code) }))
  child.on('error', (e) => { p.stderr += e.message })
  child.stdin.on('error', () => {})
  child.stderr.on('data', (d) => { p.logged += String(d).length; p.stderr = (p.stderr + d).slice(-20_000) })
  const answers = secret ? { ...ANSWERS, 'host.secret': () => ({ result: { value: secret } }) } : ANSWERS
  const waiting = new Map()
  let seq = 0
  const send = (msg) => child.stdin.write(`${JSON.stringify(msg)}\n`)
  createInterface({ input: child.stdout }).on('line', (line) => {
    let msg
    try { msg = JSON.parse(line) } catch { p.noise.push(line.slice(0, 200)); return }
    if (msg.method) {
      p.asked.push(msg.method)
      if (msg.id != null) send({ jsonrpc: '2.0', id: msg.id, ...(answers[msg.method]?.(msg.params ?? {}) ?? refuse(msg.method)) })
      return
    }
    const w = waiting.get(msg.id)
    waiting.delete(msg.id)
    if (msg.error) w?.reject(Object.assign(new Error(msg.error.message), { code: msg.error.code })); else w?.resolve(msg.result)
  })
  p.request = (method, params, ms = 15_000) => new Promise((resolve, reject) => {
    if (p.ended) { reject(new Error('the process has ended')); return }
    const id = `h:${++seq}`
    const timer = setTimeout(() => { waiting.delete(id); reject(new Error(`${method}: no answer in ${ms / 1000} s`)) }, ms)
    const over = (f) => (v) => { clearTimeout(timer); f(v) }
    waiting.set(id, { resolve: over(resolve), reject: over(reject) })
    send({ jsonrpc: '2.0', id, method, params })
  })
  p.call = (method, args = {}, ms) => p.request('call', { method, args }, ms)
  p.kill = () => child.kill('SIGKILL')
  const config = Object.fromEntries((m.settings ?? []).filter((s) => 'default' in s).map((s) => [s.key, s.default]))
  p.activate = () => p.request('activate', { host: {
    id: m.id, version: m.version, dir, data_dir: data, db_path: db, skills_dir: join(data, 'skills'), skill_dirs: {}, page_base_url: 'http://127.0.0.1:1',
    config, vaults: {}, vault_access: {}, models: [], lang, platform: PLATFORM_NAME, paths_sep: process.platform === 'win32' ? ';' : ':',
  } }, ACTIVATE_MS)
  return p
}
const PLATFORM_NAME = { win32: 'windows', darwin: 'macos' }[process.platform] ?? 'linux'

/** The standalone MCP server of the plugin: what it lists. */
export function mcpTools(p) {
  return new Promise((resolve, reject) => {
    const child = spawn(p.bin, p.manifest.mcp.args ?? [], { cwd: p.dir, env: p.env })
    const timer = setTimeout(() => done(reject, new Error('no answer in 15 s')), 15_000)
    const done = (f, v) => { clearTimeout(timer); child.kill('SIGKILL'); f(v) }
    child.on('error', (e) => done(reject, e))
    child.on('close', () => done(reject, new Error('the process ended')))
    child.stdin.on('error', () => {})
    const send = (msg) => child.stdin.write(`${JSON.stringify({ jsonrpc: '2.0', ...msg })}\n`)
    createInterface({ input: child.stdout }).on('line', (line) => {
      let msg
      try { msg = JSON.parse(line) } catch { done(reject, new Error(`not JSON: ${line.slice(0, 80)}`)); return }
      if (msg.error) done(reject, new Error(msg.error.message))
      else if (msg.id === 1) { send({ method: 'notifications/initialized' }); send({ id: 2, method: 'tools/list' }) } else if (msg.id === 2) done(resolve, msg.result.tools)
    })
    send({ id: 1, method: 'initialize', params: { protocolVersion: '2025-06-18', capabilities: {}, clientInfo: { name: 'harness', version: '1' } } })
  })
}
