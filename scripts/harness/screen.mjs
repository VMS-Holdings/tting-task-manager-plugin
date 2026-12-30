// Opens a plugin's screen in a headless Chrome the way the app does and looks at it as the assistant would: what can be pressed, and
// what it is called. No dependency: Chrome is driven over its DevTools socket. Without Chrome this part of the check is left out.
import { createReadStream, existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { createServer } from 'node:http'
import { spawn } from 'node:child_process'
import { tmpdir } from 'node:os'
import { extname, join, posix } from 'node:path'
import { flatten, readJson } from '../lib.mjs'

const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png', '.woff2': 'font/woff2' }
const CHROMES = {
  darwin: ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/Applications/Chromium.app/Contents/MacOS/Chromium', '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge'],
  linux: ['/usr/bin/google-chrome', '/usr/bin/chromium', '/usr/bin/chromium-browser', '/opt/google/chrome/chrome'],
  win32: ['C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe', 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe'],
}
export const findChrome = () => [process.env.CHROME, ...(CHROMES[process.platform] ?? [])].find((p) => p && existsSync(p)) ?? null

const merge = (a, b) => { for (const [k, v] of Object.entries(b)) a[k] = v && typeof v === 'object' ? merge({ ...a[k] }, v) : v; return a }
const messages = (dir, lang) => merge(readJson(join(dir, 'locales/en.json')), readJson(join(dir, 'locales', `${lang}.json`)))
/** Enough of the app's colors to draw with. */
const TOKENS = ':root{--bg:#fff;--panel:#fff;--ink:#1c1b1a;--ink2:#5d5a55;--ink3:#8a867f;--line:#dedcd8;--input:#c9c6c0;--hover:#f0efed;--tertiary:#f5f4f2;--ring:#4a78d6;--danger:#b3261e;--shadow-color:#0002}body{font:14px/1.5 system-ui,sans-serif}'

/** The app's side of the frame: a port for the screen, `init`, and answers. The person says yes to every question. */
const shell = (src, id, init) => `<!doctype html><meta charset="utf-8"><style>html,body,iframe{margin:0;width:100%;height:100%;border:0;display:block}</style><iframe id="f" src="${src}"></iframe><script>
const f = document.getElementById('f'), init = ${JSON.stringify(init).replace(/</g, '\\u003c')}
window.calls = 0; window.asked = []; window.linked = null
let port = null, nonce = null
const post = (m) => port ? port.postMessage(m) : f.contentWindow.postMessage(m, '*')
const on = async (m) => {
  if (m.kind === 'ready') return post(init)
  if (m.kind === 'confirm') return post({ kind: 'confirm_result', seq: m.seq, ok: true })
  if (m.kind === 'host') return post({ kind: 'result', seq: m.seq, ok: false, error: { code: 'forbidden', message: 'not available in this check' } })
  if (m.kind !== 'call') return
  window.calls++; window.asked.push(m.method)
  try { const r = await fetch('/rpc', { method: 'POST', body: JSON.stringify({ method: m.method, args: m.args ?? {} }) }); post({ kind: 'result', seq: m.seq, ...(await r.json()) }) } finally { window.calls-- }
}
window.changed = () => post({ kind: 'event', event: { kind: 'changed', data: { scope: 'plugin:${id}' } } })
addEventListener('message', (e) => {
  if (e.source !== f.contentWindow) return
  const m = e.data ?? {}
  if (m.kind === 'ready' && m.port === true) {
    if (m.nonce === nonce) return
    nonce = m.nonce
    const c = new MessageChannel()
    c.port1.onmessage = (x) => { port = c.port1; window.linked = 'port'; on(x.data ?? {}) }
    f.contentWindow.postMessage({ kind: 'connect' }, '*', [c.port2])
  } else if (!port) { window.linked ??= 'window'; on(m) }
})</script>`

function serve(p, lang) {
  const server = createServer((req, res) => {
    const path = new URL(req.url, 'http://local').pathname
    if (path === '/rpc') {
      let body = ''
      req.on('data', (d) => { body += d }).on('end', async () => {
        const { method, args } = JSON.parse(body)
        const out = await p.call(method, args, 30_000).then((value) => ({ ok: true, value }), (e) => ({ ok: false, error: { message: e.message } }))
        res.setHeader('content-type', TYPES['.json'])
        res.end(JSON.stringify(out))
      })
      return
    }
    if (path === '/') {
      res.setHeader('content-type', TYPES['.html'])
      res.end(shell(`/ui/${p.manifest.ui}`, p.manifest.id, { kind: 'init', lang, dir: 'ltr', route: null, view: null, active: true, theme: 'light', tokens_css: TOKENS, locale_messages: messages(p.dir, lang), context: null }))
      return
    }
    const file = join(p.dir, posix.normalize(decodeURIComponent(path)).replace(/^\/ui\//, ''))
    if (!file.startsWith(p.dir) || !existsSync(file)) { res.statusCode = path === '/favicon.ico' ? 204 : 404; res.end(); return }
    res.setHeader('content-type', TYPES[extname(file)] ?? 'application/octet-stream')
    createReadStream(file).pipe(res)
  })
  return new Promise((resolve) => server.listen(0, '127.0.0.1', () => resolve({ base: `http://127.0.0.1:${server.address().port}`, stop: () => { server.close(); server.closeAllConnections() } })))
}

/** Chrome's helper processes go on writing for a moment after it has ended, so the folder is emptied again until it is gone. */
async function clear(home) {
  for (let left = 50; left; left--) {
    try { return rmSync(home, { recursive: true, force: true }) } catch { await new Promise((r) => setTimeout(r, 200)) }
  }
}

/** Chrome with nothing of the person's own in it. */
export async function openChrome(bin = findChrome()) {
  const home = mkdtempSync(join(tmpdir(), 'harness-chrome-'))
  const child = spawn(bin, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${home}`, '--no-first-run', '--no-default-browser-check', '--no-sandbox', '--disable-gpu', '--mute-audio', '--window-size=1280,800', 'about:blank'], { stdio: 'ignore' })
  const ended = new Promise((r) => child.on('close', r))
  const stop = async () => { child.kill(); await ended; await clear(home) }
  const portFile = join(home, 'DevToolsActivePort')
  for (const end = Date.now() + 20_000; !existsSync(portFile) || !readFileSync(portFile, 'utf8').includes('\n');) {
    if (Date.now() > end) { await stop(); throw new Error('Chrome did not start') }
    await new Promise((r) => setTimeout(r, 100))
  }
  const [port, path] = readFileSync(portFile, 'utf8').split('\n')
  const ws = new WebSocket(`ws://127.0.0.1:${port}${path}`)
  await new Promise((resolve, reject) => { ws.onopen = resolve; ws.onerror = () => reject(new Error('cannot talk to Chrome')) })
  const waiting = new Map()
  const listeners = new Map()
  let seq = 0
  ws.onmessage = ({ data }) => {
    const m = JSON.parse(data)
    if (m.id) { const w = waiting.get(m.id); waiting.delete(m.id); if (m.error) w?.reject(new Error(m.error.message)); else w?.resolve(m.result) } else listeners.get(m.sessionId)?.(m)
  }
  const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => { waiting.set(++seq, { resolve, reject }); ws.send(JSON.stringify({ id: seq, method, params, sessionId })) })
  async function page(onEvent) {
    const { targetId } = await send('Target.createTarget', { url: 'about:blank' })
    const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true })
    listeners.set(sessionId, onEvent)
    const cmd = (method, params) => send(method, params, sessionId)
    await cmd('Runtime.enable')
    await cmd('Page.enable')
    return {
      go: (url) => cmd('Page.navigate', { url }),
      async run(fn, ...args) {
        const r = await cmd('Runtime.evaluate', { expression: `(${fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true })
        if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text)
        return r.result.value
      },
      /** Text and keys as a person gives them. */
      input: (method, params) => cmd(`Input.${method}`, params),
      close: () => send('Target.closeTarget', { targetId }),
    }
  }
  return { page, stop }
}

/** Runs in the page: each thing that can be pressed or filled in, with the name the assistant gets, and whether it can be seen. */
function audit() {
  const doc = document.getElementById('f').contentDocument, win = doc.defaultView
  const seen = (e) => { const r = e.getBoundingClientRect(), s = win.getComputedStyle(e); return r.width > 1 && r.height > 1 && s.visibility !== 'hidden' && s.display !== 'none' && !e.closest('[aria-hidden="true"],[hidden],[inert]') }
  const text = (e) => (e?.innerText ?? e?.textContent ?? '').replace(/\s+/g, ' ').trim()
  const words = (s) => /[\p{L}\p{N}]/u.test(s ?? '')
  const name = (e) => {
    const by = (e.getAttribute('aria-labelledby') ?? '').split(/\s+/).filter(Boolean).map((id) => text(doc.getElementById(id))).join(' ')
    const own = /^(INPUT|SELECT|TEXTAREA)$/.test(e.tagName) ? [...(e.labels ?? [])].map(text).join(' ') || e.placeholder || (/^(submit|button|reset)$/.test(e.type) ? e.value : '') : text(e) || e.querySelector('img[alt]')?.alt
    return [e.getAttribute('aria-label'), by, own, e.title].find(words) ?? ''
  }
  const what = (e) => `<${e.tagName.toLowerCase()}${e.id ? ` id=${e.id}` : ''}${typeof e.className === 'string' && e.className ? ` class=${e.className.slice(0, 40)}` : ''}>`
  const PRESS = 'button,a[href],summary,input:not([type=hidden]),select,textarea,[contenteditable=""],[contenteditable=true],[role=button],[role=tab],[role=option],[role=menuitem],[role=menuitemcheckbox],[role=menuitemradio],[role=switch],[role=checkbox],[role=radio],[role=link],[role=combobox],[role=slider],[role=treeitem]'
  const all = [...doc.querySelectorAll(PRESS)].filter(seen)
  const secrets = [...doc.querySelectorAll('input[type=password]')].filter((e) => seen(e) && !e.closest('[data-tting-private]'))
  const tabs = [...doc.querySelectorAll('[role=tab],nav button,nav a[href]')].filter(seen)
  return {
    text: text(doc.body).length, linked: window.linked,
    lines: [
      ...(doc.body.innerText ?? '').split('\n').map((l) => l.trim()).filter(Boolean).slice(0, 120),
      ...all.slice(0, 80).map((e) => `[${e.getAttribute('role') ?? e.tagName.toLowerCase()}${['selected', 'pressed', 'current', 'checked', 'expanded'].filter((k) => !['false', null].includes(e.getAttribute(`aria-${k}`))).map((k) => ` ${k}`).join('')}${e.disabled ? ' disabled' : ''}] ${name(e).slice(0, 100)}`),
    ],
    unnamed: all.filter((e) => !name(e)).map(what), secrets: secrets.map(what), tabs: tabs.map(name),
    keys: [...new Set([...text(doc.body).matchAll(/(?<![\w./@-])[a-z][a-z_]+(\.[a-z][a-z_]+)+(?![\w./@-])/g)].map((m) => m[0]))].slice(0, 5),
  }
}
function pressTab(n) {
  const doc = document.getElementById('f').contentDocument
  const seen = (e) => e.getBoundingClientRect().width > 1 && !e.closest('[aria-hidden="true"],[hidden],[inert]')
  const e = [...doc.querySelectorAll('[role=tab],nav button,nav a[href]')].filter(seen)[n]
  if (e && !e.disabled) e.click()
}

const MOST_TABS = 12
/** Longer than a screen usually waits between two looks at its server. */
const IDLE_MS = 2500
/**
 * The first screen, and with `tabs` each tab of it. What was drawn goes into `screens`. With `changes`, a tool can change the data:
 * the screen has to read it again when the app says so.
 */
export async function screenFindings(p, chrome, { lang = 'en', tabs = true, changes = false, title = '', screens = [] } = {}) {
  const out = new Map()
  // What needs the app itself fails here and is no fault of the screen.
  const add = (rule, text) => { if (rule !== 'screen_error' || !/not available (outside the app|in this check)/.test(text)) out.set(`${rule} ${text}`, { rule, text }) }
  const { base, stop } = await serve(p, lang)
  const page = await chrome.page((m) => {
    if (m.method === 'Runtime.exceptionThrown') { const d = m.params.exceptionDetails; add('screen_error', (d.exception?.description ?? d.text).split('\n')[0]) }
    if (m.method === 'Runtime.consoleAPICalled' && m.params.type === 'error') add('screen_error', m.params.args.map((a) => a.value ?? a.description ?? '').join(' ').split('\n')[0].slice(0, 200))
  })
  const settle = async () => {
    await new Promise((r) => setTimeout(r, 300))
    for (const end = Date.now() + 20_000; Date.now() < end && (await page.run(() => window.calls)) > 0;) await new Promise((r) => setTimeout(r, 100))
    await new Promise((r) => setTimeout(r, 200))
  }
  try {
    await page.go(base)
    let at
    for (const end = Date.now() + 10_000; Date.now() < end; await settle()) {
      at = await page.run(audit).catch(() => null)
      if (at?.linked && at.text) break
    }
    if (!at?.text) { add('screen_blank', 'nothing is drawn after `init`'); return [...out.values()] }
    const known = new Set(Object.keys(flatten(messages(p.dir, lang))))
    const groups = new Set([...known].filter((k) => k.includes('.')).map((k) => k.split('.')[0]))
    const note = (a, tab) => {
      screens.push({ title: [title, tab].filter(Boolean).join(', '), lines: a.lines })
      for (const x of a.unnamed) add('unnamed_live', `${x} has no name on the screen`)
      for (const x of a.secrets) add('open_secret_live', `${x} takes a secret and is not inside data-tting-private`)
      for (const x of a.keys) if (!known.has(x) && groups.has(x.split('.')[0])) add('screen_key', `the screen shows the key "${x}" in place of a text`)
    }
    await settle()
    at = await page.run(audit)
    note(at)
    if (changes) {
      await page.run(() => { window.asked = [] })
      await new Promise((r) => setTimeout(r, IDLE_MS))
      const always = await page.run(() => { const a = window.asked; window.asked = []; window.changed(); return a })
      await settle()
      const then = await page.run(() => window.asked)
      if (!then.some((m) => !always.includes(m))) add('stale', 'a tool can change the data, and the open screen keeps showing what was there before')
    }
    for (let n = 0; tabs && n < Math.min(at.tabs.length, MOST_TABS); n++) {
      await page.run(pressTab, n)
      await settle()
      note(await page.run(audit), at.tabs[n])
    }
    return [...out.values()]
  } finally {
    await page.close().catch(() => {})
    stop()
  }
}
