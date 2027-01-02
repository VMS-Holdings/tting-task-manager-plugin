// Runs one released plugin outside the app: stdio JSON-RPC to its process, a local page that plays the app shell around its UI.
import { execFile, spawn, spawnSync } from 'node:child_process'
import { createReadStream, existsSync, mkdirSync, readFileSync, rmSync } from 'node:fs'
import { createServer } from 'node:http'
import { extname, join, posix } from 'node:path'
import { createInterface } from 'node:readline'
import { ROOT, readJson } from '../lib.mjs'
import { buildServer, copyFiles } from '../harness/stage.mjs'

export const CACHE = join(ROOT, '.cache', 'about')
/** A checkout of the app: its color tokens, its icons and its Playwright are used. */
export const APP = process.env.TTM_APP ?? ['tting-os', 'tting-task-manager'].map((n) => join(ROOT, '..', n, 'apps')).find((d) => existsSync(join(d, 'src/apps/desktop/node_modules'))) ?? join(ROOT, '../tting-os/apps')
const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.mp3': 'audio/mpeg', '.png': 'image/png' }
const PLATFORM = `macos-${process.arch}`
/** Where the person of each language has signed in, for the pictures. */
const COUNTRY = { en: 'US', ja: 'JP', 'zh-Hans': 'CN', ko: 'KR', es: 'ES', fr: 'FR', 'pt-BR': 'BR' }

export function tokensCss() {
  const ui = join(APP, 'src/modules/ui/src')
  return readFileSync(join(ui, 'tokens.css'), 'utf8') + /pluginBaseCss = `([\s\S]*?)`/.exec(readFileSync(join(ui, 'plugin-css.ts'), 'utf8'))[1]
}

/** Plugins taken from plugins/<id> as they are now, before their version is released. */
const built = new Map()
export async function useLocal(id) {
  const from = join(ROOT, 'plugins', id), dir = join(CACHE, 'plugins', `${id}-local`)
  rmSync(dir, { recursive: true, force: true })
  copyFiles(from, dir)
  await buildServer(from, dir, { locked: true })
  built.set(id, dir)
}

/** The released bundle of the version in plugin.json, unpacked once. */
export function bundle(id) {
  if (built.has(id)) return built.get(id)
  const { version } = readJson(join(ROOT, 'plugins', id, 'plugin.json'))
  const dir = join(CACHE, 'plugins', `${id}-${version}`)
  if (existsSync(join(dir, 'plugin.json'))) return dir
  mkdirSync(dir, { recursive: true })
  const file = `${id}-${version}-${PLATFORM}.tar.gz`
  const got = spawnSync('gh', ['release', 'download', `${id}-v${version}`, '-p', file, '-D', dir, '--clobber'], { cwd: ROOT, encoding: 'utf8' })
  if (got.status !== 0) throw new Error(got.stderr)
  if (spawnSync('tar', ['-xzf', join(dir, file), '-C', dir]).status !== 0) throw new Error(`cannot unpack ${file}`)
  rmSync(join(dir, file))
  return dir
}

const answers = new Map()
/** The same question has the same answer in one run: a step that begins with the presses of the step before shows what that one ended with. */
function askModel({ system, input, schema, timeout_s: timeout = 120 }) {
  const key = JSON.stringify([system, input, schema])
  if (answers.has(key)) return answers.get(key)
  const answer = new Promise((resolve) => {
    const args = ['-p', '--model', 'claude-haiku-5-5', '--strict-mcp-config', '--setting-sources', '', '--output-format', 'json', '--json-schema', JSON.stringify(schema), '--system-prompt', system]
    const p = execFile('claude', args, { cwd: CACHE, maxBuffer: 1 << 26, timeout: timeout * 1000 }, (e, out) => {
      try { resolve({ result: { value: JSON.parse(out).structured_output } }) } catch {
        const message = `model: ${e?.killed ? `no answer in ${timeout} s` : e ? `claude exited with ${e.code}` : 'bad answer'}`
        console.error(`[about] ${message}`)
        answers.delete(key)
        resolve({ error: { code: -1, message } })
      }
    })
    p.stdin.end(typeof input === 'string' ? input : JSON.stringify(input))
  })
  answers.set(key, answer)
  return answer
}

const merge = (a, b) => { for (const [k, v] of Object.entries(b)) a[k] = v && typeof v === 'object' ? merge({ ...a[k] }, v) : v; return a }
export const messagesOf = (dir, lang) => merge(readJson(join(dir, 'locales', 'en.json')), readJson(join(dir, 'locales', `${lang}.json`)))
/** `text(messages)('board.ui.drivers')` */
export const text = (messages) => (key) => messages[key] ?? key.split('.').reduce((o, k) => o?.[k], messages) ?? key

export const dataDir = (id, lang) => join(CACHE, 'data', lang, id)
export function freshData(id, lang) {
  rmSync(dataDir(id, lang), { recursive: true, force: true })
  mkdirSync(dataDir(id, lang), { recursive: true })
}

/** `app(method, args)` answers what the plugin asks the app itself, from its process and from its screen. */
export async function start(id, lang, { config = {}, app = () => null } = {}) {
  const dir = bundle(id)
  const data = dataDir(id, lang)
  const vault = join(CACHE, 'vault', lang)
  mkdirSync(data, { recursive: true })
  mkdirSync(vault, { recursive: true })
  const child = spawn(join(dir, 'bin', id), [], { cwd: data, env: { PATH: process.env.PATH, HOME: data, TTING_TASK_MANAGER_PLUGIN_DIR: dir, TTING_TASK_MANAGER_LANG: lang } })
  const pending = new Map()
  let seq = 0
  const send = (m) => child.stdin.write(`${JSON.stringify(m)}\n`)
  const request = (method, params) => new Promise((resolve, reject) => {
    pending.set(`h:${++seq}`, { resolve, reject })
    send({ jsonrpc: '2.0', id: `h:${seq}`, method, params })
  })
  const host = {
    'host.notify': async () => ({ result: null }),
    'host.account': async () => ({ result: { country: COUNTRY[lang] } }),
    'host.secret': async () => ({ result: { value: null } }),
    'host.set_secret': async ({ value }) => ({ result: { set: value != null } }),
    'host.call': async ({ method, args }) => {
      if (method === 'app.capture') return { result: { ref: `task:T-${200 + ++seq}` } }
      try { return { result: app(method, args) } } catch (e) { return { error: { code: -1, message: e.message } } }
    },
    'host.model_json': askModel,
    // Like the app: input ends at once, so a program that asks for a password fails instead of waiting.
    'host.run': ({ cmd, args = [], stdin = '', timeout_ms: timeout = 60000 }) => new Promise((resolve) => {
      const child = execFile(cmd, args, { timeout, cwd: data, maxBuffer: 1 << 26 }, (e, stdout, stderr) => resolve({ result: { code: e ? 1 : 0, stdout, stderr } }))
      child.stdin.on('error', () => {}).end(stdin)
    }),
  }
  createInterface({ input: child.stdout }).on('line', async (line) => {
    const m = JSON.parse(line)
    if (m.method) {
      const reply = host[m.method] ? await host[m.method](m.params ?? {}) : { error: { code: -32601, message: m.method } }
      if (m.id != null) send({ jsonrpc: '2.0', id: m.id, ...reply })
      return
    }
    const w = pending.get(m.id)
    pending.delete(m.id)
    if (m.error) w?.reject(new Error(m.error.message)); else w?.resolve(m.result)
  })
  const manifest = readJson(join(dir, 'plugin.json'))
  const defaults = Object.fromEntries((manifest.settings ?? []).filter((s) => 'default' in s).map((s) => [s.key, s.default]))
  const messages = messagesOf(dir, lang)
  const call = (method, args = {}) => request('call', { method, args })
  const server = createServer((req, res) => {
    const url = new URL(req.url, 'http://local')
    const type = (t) => res.setHeader('content-type', t)
    if (url.pathname === '/rpc') {
      let body = ''
      req.on('data', (d) => { body += d }).on('end', async () => {
        const { kind, method, args } = JSON.parse(body)
        const out = await (kind === 'host' ? (async () => app(method, args))() : call(method, args)).then((value) => ({ ok: true, value }), (e) => ({ ok: false, error: { message: e.message } }))
        type(TYPES['.json'])
        res.end(JSON.stringify(out))
      })
      return
    }
    if (url.pathname === '/') {
      type(TYPES['.html'])
      const init = { kind: 'init', lang, dir: 'ltr', route: null, view: null, active: true, theme: url.searchParams.get('theme') ?? 'light', tokens_css: tokensCss(), locale_messages: messages, context: null }
      res.end(shell(`/ui/${manifest.ui}`, init))
      return
    }
    const file = join(dir, posix.normalize(decodeURIComponent(url.pathname)).replace(/^\/ui\//, ''))
    if (!file.startsWith(dir) || !existsSync(file)) { res.statusCode = 404; res.end(); return }
    type(TYPES[extname(file)] ?? 'application/octet-stream')
    createReadStream(file).pipe(res)
  })
  await new Promise((r) => server.listen(0, '127.0.0.1', r))
  const base = `http://127.0.0.1:${server.address().port}`
  await request('activate', { host: { dir, data_dir: data, lang, config: { ...defaults, ...config }, vaults: { default: vault }, platform: 'macos', page_base_url: base } })
  return { base, data, call, m: text(messages), stop: () => { child.kill(); server.close() } }
}

const shell = (src, init) => `<!doctype html><style>html,body,iframe{margin:0;width:100%;height:100%;border:0;display:block}</style><iframe id="f" src="${src}"></iframe><script>
const frame = document.getElementById('f'), init = ${JSON.stringify(init).replace(/</g, '\\u003c')}
addEventListener('message', async ({ data: m }) => {
  const post = (x) => frame.contentWindow.postMessage(x, '*')
  if (m?.kind === 'ready') post(init)
  if (m?.kind === 'confirm') post({ kind: 'confirm_result', seq: m.seq, ok: true })
  if (m?.kind === 'call' || m?.kind === 'host') post({ kind: 'result', seq: m.seq, ...(await fetch('/rpc', { method: 'POST', body: JSON.stringify({ kind: m.kind, method: m.method, args: m.args ?? {} }) }).then((r) => r.json())) })
})</script>`

export async function until(check, what, ms = 240_000) {
  for (const end = Date.now() + ms; Date.now() < end;) {
    const v = await check()
    if (v) return v
    await new Promise((r) => setTimeout(r, 600))
  }
  throw new Error(`timed out: ${what}`)
}
