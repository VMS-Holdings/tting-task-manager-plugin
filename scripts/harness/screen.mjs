// Opens a plugin's screen in a headless Chrome the way the app does and looks at it as the assistant would: what can be pressed, and
// what it is called. No dependency: Chrome is driven over its DevTools socket. Without Chrome this part of the check is left out.
import { createReadStream, existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { createServer } from 'node:http'
import { spawn } from 'node:child_process'
import { tmpdir } from 'node:os'
import { extname, join, posix } from 'node:path'
import { flatten, languages, readJson } from '../lib.mjs'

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

/**
 * The app's side of the frame: a port for the screen, `init`, and answers. The person says yes to every question,
 * or no with `?no` in the address. `at` is the place
 * inside the plugin the app has: the plugin tells it with `place`, `lead` is the app's back and forward, and the address opens there.
 */
const shell = (src, id, init, widget) => `<!doctype html><meta charset="utf-8"><style>html,body,iframe{margin:0;width:100%;height:100%;border:0;display:block}${widget ? `iframe{width:${widget.width}px;height:${widget.height}px}` : ''}</style><iframe id="f" src="${src}"></iframe><script>
const f = document.getElementById('f'), init = ${JSON.stringify(init).replace(/</g, '\\u003c')}
window.calls = 0; window.asked = []; window.linked = null; window.at = decodeURIComponent(location.hash.slice(1))
const route = () => (${widget ? JSON.stringify(widget.route) : `{ screen: 'plugin', key: '${id}', ...(window.at && { at: window.at }) }`})
let port = null, nonce = null
const post = (m) => port ? port.postMessage(m) : f.contentWindow.postMessage(m, '*')
const on = async (m) => {
  if (m.kind === 'ready') return post({ ...init, route: route(), places: ${!widget} })
  if (m.kind === 'place') { window.at = m.at; return }
  if (m.kind === 'confirm') return post({ kind: 'confirm_result', seq: m.seq, ok: location.search !== '?no' })
  if (m.kind === 'host') return post({ kind: 'result', seq: m.seq, ok: false, error: { code: 'forbidden', message: 'not available in this check' } })
  if (m.kind !== 'call') return
  window.calls++; window.asked.push(m.method)
  try { const r = await fetch('/rpc', { method: 'POST', body: JSON.stringify({ method: m.method, args: m.args ?? {} }) }); post({ kind: 'result', seq: m.seq, ...(await r.json()) }) } finally { window.calls-- }
}
window.lead = (at) => { window.at = at; post({ kind: 'route', route: route() }) }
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

/** What is left for a widget of `w` by `h` cells under its title in tting-os (shell/os/OsWidgets.tsx). */
export const widgetBox = ({ id, w, h }) => ({ width: w * 148 - 20, height: h * 148 - 62, route: { widget: id, compact: w === 1 && h === 1 } })

export function serve(p, lang, widget) {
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
      res.end(shell(`/ui/${widget?.entry ?? p.manifest.ui}`, p.manifest.id, { kind: 'init', lang, dir: 'ltr', view: null, active: true, theme: 'light', tokens_css: TOKENS, locale_messages: messages(p.dir, lang), context: null }, widget && widgetBox(widget)))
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
  const child = spawn(bin, ['--headless=new', '--remote-debugging-port=0', `--user-data-dir=${home}`, '--no-first-run', '--no-default-browser-check', '--no-sandbox', '--disable-gpu', '--mute-audio', '--window-size=1280,800', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe'] })
  let said = '', gone = false
  child.stderr.on('data', (d) => { said = (said + d).slice(-1000) })
  const ended = new Promise((r) => { const end = () => { gone = true; r() }; child.on('exit', end); child.on('error', (e) => { said = e.message; end() }) })
  // Its helpers may hold the other end of the pipe for a while.
  const stop = async () => { child.kill(); await ended; child.stderr.destroy(); await clear(home) }
  const portFile = join(home, 'DevToolsActivePort')
  // The first Chrome of a machine that has just been started reads all of itself from a cold disk, which took over 20 seconds on CI.
  for (const end = Date.now() + 90_000; !existsSync(portFile) || !readFileSync(portFile, 'utf8').includes('\n');) {
    if (gone || Date.now() > end) { const why = gone ? 'it ended' : 'no answer in 90 seconds'; await stop(); throw new Error(`Chrome did not start: ${why}\n${said}`.trim()) }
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
  // What a shut <details> holds has a size, and no text: `checkVisibility` knows.
  const seen = (e) => { const r = e.getBoundingClientRect(), s = win.getComputedStyle(e); return r.width > 1 && r.height > 1 && s.visibility !== 'hidden' && s.display !== 'none' && e.checkVisibility() && !e.closest('[aria-hidden="true"],[hidden],[inert]') }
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
  const chosen = tabs.filter((e) => ['selected', 'current', 'pressed'].some((k) => !['false', null].includes(e.getAttribute(`aria-${k}`)))).map(name)
  return {
    text: text(doc.body).length, linked: window.linked, at: window.at, chosen, asks: [...doc.querySelectorAll('dialog[open],[role=dialog],[role=alertdialog],[role=menu],[aria-modal=true]')].some(seen),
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

/** Runs in the page: presses the first button outside the tabs of a kind that is not in `done`, those in rows first. Null when there is none. */
function pressNext(done) {
  const doc = document.getElementById('f').contentDocument
  const on = (e) => ['selected', 'current', 'pressed'].some((k) => !['false', null].includes(e.getAttribute(`aria-${k}`)))
  const seen = (e) => e.getBoundingClientRect().width > 1 && e.checkVisibility() && !e.disabled && !on(e) && !e.closest('[aria-hidden="true"],[hidden],[inert],[role=tab],nav')
  const row = (e) => !!e.closest('[data-id],li,tr,article,[role=row],[role=listitem],[role=option]')
  const kind = (e) => [e, e.parentElement].map((x) => `${x.tagName} ${x.className}`).join(' in ')
  const all = [...doc.querySelectorAll('button,a[href],[role=button],[role=link],[role=option],[role=row]')].filter((e) => seen(e) && !done.includes(kind(e)))
  const e = all.find(row) ?? all[0]
  if (!e) return null
  // The button may be gone from the page once it is pressed.
  const it = { kind: kind(e), name: (e.getAttribute('aria-label') || e.innerText || e.title || '').replace(/\s+/g, ' ').trim().slice(0, 60) || 'a button' }
  // What is drawn as a picture has no `click`.
  if (e.click) e.click()
  else e.dispatchEvent(new MouseEvent('click', { bubbles: true, cancelable: true }))
  return it
}
/** What tells two looks apart, or null when they show the same screen: the same tab, and nearly the same lines. Counts and times may have moved on. */
export function apart(before, now, most = 0.15) {
  if (before.at !== now.at) return `the plugin is at "${now.at}" by itself`
  const quote = (l) => (l.length ? l.slice(0, 3).map((x) => `"${x.slice(0, 60)}"`).join(', ') : 'nothing')
  if (before.chosen.join('\n') !== now.chosen.join('\n')) return `${quote(now.chosen)} is chosen, and it was ${quote(before.chosen)}`
  const [x, y] = [before, now].map((s) => s.lines.map((l) => l.replace(/\d+/g, '0')))
  const left = [...y]
  const gone = x.filter((l) => { const i = left.indexOf(l); if (i >= 0) left.splice(i, 1); return i < 0 })
  return Math.max(gone.length, left.length) <= most * Math.max(x.length, y.length) ? null : `it has ${quote(left)} where ${quote(gone)} was`
}

/** Runs in the page: what a widget shows, and what of it is outside its box or cut by an element without a sign of it. */
function auditWidget() {
  const doc = document.getElementById('f').contentDocument, win = doc.defaultView, root = doc.documentElement
  const over = [root.scrollWidth - win.innerWidth, root.scrollHeight - win.innerHeight]
  const cut = [...doc.body.querySelectorAll('*')].filter((e) => {
    const s = win.getComputedStyle(e)
    const own = [...e.childNodes].some((n) => n.nodeType === 3 && n.data.trim())
    return own && s.display !== 'inline' && s.textOverflow !== 'ellipsis' && !(Number(s.webkitLineClamp) > 0) && s.overflowX !== 'visible' && e.scrollWidth > e.clientWidth + 1
  }).map((e) => e.innerText.trim().slice(0, 40))
  const paint = [root, doc.body].map((e) => win.getComputedStyle(e).backgroundColor).find((c) => !/^(transparent|rgba\(.*, 0\))$/.test(c)) ?? null
  return { over, cut, paint }
}

/**
 * Each widget at its size on the desktop, in every language: with an empty storage, and with the sample when it is there. With `changes`
 * it has to read the data again when a tool has changed it.
 */
export async function widgetFindings(p, chrome, { filled = false, changes = false, screens = [] } = {}) {
  const out = new Map()
  const add = (rule, text) => out.set(`${rule} ${text}`, { rule, text })
  const known = new Set(Object.keys(flatten(messages(p.dir, 'en'))))
  const groups = new Set([...known].filter((k) => k.includes('.')).map((k) => k.split('.')[0]))
  for (const w of p.manifest.app?.widgets ?? []) {
    for (const lang of languages().required.filter((l) => existsSync(join(p.dir, 'locales', `${l}.json`)))) {
      const at = `the widget "${w.id}" (${lang}, ${filled ? 'with data' : 'empty storage'})`
      const { base, stop } = await serve(p, lang, w)
      const page = await chrome.page((m) => {
        if (m.method === 'Runtime.exceptionThrown') { const d = m.params.exceptionDetails; add('screen_error', `the widget "${w.id}": ${(d.exception?.description ?? d.text).split('\n')[0]}`) }
      })
      const settle = async () => {
        await new Promise((r) => setTimeout(r, 200))
        for (const end = Date.now() + 10_000; Date.now() < end && (await page.run(() => window.calls)) > 0;) await new Promise((r) => setTimeout(r, 100))
        await new Promise((r) => setTimeout(r, 100))
      }
      try {
        await page.go(base)
        let now
        for (const end = Date.now() + 6000; Date.now() < end; await settle()) {
          now = await page.run(audit).catch(() => null)
          if (now?.linked && now.text) break
        }
        if (!now?.text) { add('screen_blank', `${at} draws nothing after \`init\``); continue }
        await settle()
        now = await page.run(audit)
        if (lang === 'en') screens.push({ title: `widget ${w.id}, ${filled ? 'with data' : 'empty storage'}`, lines: now.lines })
        for (const x of now.unnamed) add('unnamed_live', `${x} in the widget "${w.id}" has no name on the screen`)
        for (const x of now.keys) if (!known.has(x) && groups.has(x.split('.')[0])) add('screen_key', `${at} shows the key "${x}" in place of a text`)
        const { over: [right, down], cut, paint } = await page.run(auditWidget)
        if (right > 1 || down > 1) add('widget_cut', `${at} is ${[right > 1 && `${right} px too wide`, down > 1 && `${down} px too tall`].filter(Boolean).join(' and ')} for ${w.w} by ${w.h}`)
        for (const x of cut) add('widget_cut', `${at} cuts off "${x}"`)
        if (paint) add('widget_cut', `the widget "${w.id}" paints a ground of its own (${paint}): leave html and body transparent, the app draws the card`)
        if (changes && lang === 'en') {
          await page.run(() => { window.asked = [] })
          await new Promise((r) => setTimeout(r, IDLE_MS))
          const always = await page.run(() => { const a = window.asked; window.asked = []; window.changed(); return a })
          await settle()
          const then = await page.run(() => window.asked)
          if (!then.some((m) => !always.includes(m))) add('stale', `a tool can change the data, and the widget "${w.id}" keeps showing what was there before`)
        }
      } finally {
        await page.close().catch(() => {})
        stop()
      }
    }
  }
  return [...out.values()]
}

const MOST_TABS = 12
/** How many places are looked into for what opens from them, and how many buttons are pressed there. */
const MOST_PLACES = 6
const MOST_KINDS = 8
/** Longer than a screen usually waits between two looks at its server. */
const IDLE_MS = 2500
/**
 * The first screen, and with `tabs` each tab of it and what opens from there: the app's back and forward have to lead through what
 * the plugin told the app. What was drawn goes into `screens`, and each way
 * from one place to another into `went`. With `changes`, a tool can change the data:
 * the screen has to read it again when the app says so.
 */
export async function screenFindings(p, chrome, { lang = 'en', tabs = true, changes = false, title = '', screens = [], went = [] } = {}) {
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
    const look = async () => { await settle(); return page.run(audit) }
    const lead = async (to) => { await page.run((to) => window.lead(to), to); return look() }
    /** What tells two looks apart. A screen that goes on changing with nobody pressing is told by its tab only. */
    const differs = async (before, now) => {
      const text = apart(before, now)
      if (!text) return null
      const still = await look()
      for (let n = 0; n < 3; n++) {
        await new Promise((r) => setTimeout(r, IDLE_MS))
        if (apart(still, await look(), 0)) return apart(before, now, 1)
      }
      return text
    }
    /**
     * Back to where the person was and forward again, by the app. When a screen is another one, the same way is gone once more:
     * what was pressed may have changed the data, and what was loading then may be there now.
     */
    const andBack = async (from, now, pressed, press) => {
      if (now.at === from.at) return
      went.push(`${from.at || 'the first screen'} → ${now.at}`)
      const led = await lead(from.at)
      const back = apart(from, led) && await differs(await open(from.at), led)
      if (back) add('no_return', `"${pressed}" at "${from.at}" opens "${now.at}", and the app's way back shows another screen: ${back}`)
      if (!apart(now, await lead(now.at))) return
      await open(from.at)
      await press()
      const again = await look(), then = again.at === from.at ? now : again
      await lead(from.at)
      const forth = await differs(then, await lead(then.at))
      if (forth) add('no_return', `"${pressed}" at "${from.at}" opens "${now.at}", and the app's way forward shows another screen: ${forth}`)
    }
    /** The plugin opened anew at a place, as after another plugin was on the screen. From here on the person says no: the data has to stay. */
    const open = async (to) => {
      await page.go('about:blank')
      await page.go(`${base}/?no#${encodeURIComponent(to)}`)
      let now
      for (const end = Date.now() + 10_000; Date.now() < end; ) { now = await look().catch(() => null); if (now?.linked && now.text) break }
      return look()
    }
    const places = new Map([[at.at, { before: at, press: () => {} }]])
    let was = at
    for (let n = 0; tabs && n < Math.min(at.tabs.length, MOST_TABS); n++) {
      const press = () => page.run(pressTab, n)
      await press()
      const now = await look()
      note(now, at.tabs[n])
      if (now.at === was.at && now.chosen.join() !== was.chosen.join()) add('no_place', `"${at.tabs[n]}" opens another tab, and the app's back button does not know of it`)
      await andBack(was, now, at.tabs[n], press)
      if (now.at !== was.at) places.set(now.at, { before: now, press })
      // A menu that was opened stands over the place, and is none.
      was = now.asks ? await open(now.at) : now
    }
    const told = [...places].filter(([to]) => tabs && to).slice(0, MOST_PLACES)
    for (const [to, { before, press }] of told) {
      if (!apart(before, await open(to))) continue
      await open('')
      await press()
      const again = await look()
      const other = await differs(again.at === to ? again : before, await open(to))
      if (other) add('no_return', `the plugin opened at "${to}" shows another screen than when the person went there: ${other}`)
    }
    const done = []
    for (const [to] of told) {
      for (let n = 0; n < MOST_KINDS; n++) {
        const from = await open(to)
        const press = ((before) => () => page.run(pressNext, before))([...done])
        const next = await press()
        if (!next) break
        done.push(next.kind)
        const now = await look()
        // Not a finding: a sample that is removed changes the screen as much. The author reads it.
        if (now.at === from.at && !now.asks && apart(from, now, 0.6)) went.push(`"${next.name}" at ${from.at} changes most of the screen and is no other place`)
        await andBack(from, now, next.name, press)
      }
    }
    return [...out.values()]
  } finally {
    await page.close().catch(() => {})
    stop()
  }
}
