// Opens a plugin's screen in a headless Chrome the way the app does and looks at it as the assistant would: what can be pressed, and
// what it is called. No dependency: Chrome is driven over its DevTools pipe. Without Chrome this part of the check is left out.
import { createReadStream, existsSync, mkdtempSync, readFileSync, rmSync } from 'node:fs'
import { createServer } from 'node:http'
import { spawn } from 'node:child_process'
import { tmpdir } from 'node:os'
import { extname, join, posix } from 'node:path'
import { fileURLToPath } from 'node:url'
import { flatten, languages, readJson } from '../lib.mjs'
import { NARROW, lookAt } from './look.mjs'
import { framePolicy } from './policy.mjs'
import { quickest } from './proc.mjs'

const TYPES = { '.html': 'text/html; charset=utf-8', '.js': 'text/javascript', '.mjs': 'text/javascript', '.css': 'text/css', '.json': 'application/json', '.svg': 'image/svg+xml', '.png': 'image/png', '.woff2': 'font/woff2' }
const CHROMES = {
  darwin: ['/Applications/Google Chrome.app/Contents/MacOS/Google Chrome', '/Applications/Chromium.app/Contents/MacOS/Chromium', '/Applications/Microsoft Edge.app/Contents/MacOS/Microsoft Edge'],
  linux: ['/usr/bin/google-chrome', '/usr/bin/chromium', '/usr/bin/chromium-browser', '/opt/google/chrome/chrome'],
  win32: ['C:\\Program Files\\Google\\Chrome\\Application\\chrome.exe', 'C:\\Program Files (x86)\\Microsoft\\Edge\\Application\\msedge.exe'],
}
export const findChrome = () => [process.env.CHROME, ...(CHROMES[process.platform] ?? [])].find((p) => p && existsSync(p)) ?? null

const merge = (a, b) => { for (const [k, v] of Object.entries(b)) a[k] = v && typeof v === 'object' ? merge({ ...a[k] }, v) : v; return a }
const messages = (dir, lang) => merge(readJson(join(dir, 'locales/en.json')), readJson(join(dir, 'locales', `${lang}.json`)))
const TOKENS = readFileSync(fileURLToPath(new URL('./tokens.css', import.meta.url)), 'utf8')

/**
 * The app's side of the frame: a port for the screen, `init`, and answers. The person says yes to every question,
 * or no with `?no` in the address. `at` is the place
 * inside the plugin the app has: the plugin tells it with `place`, `lead` is the app's back and forward, and the address opens there.
 */
const shell = (src, id, init, widget) => `<!doctype html><meta charset="utf-8"><style>html,body,iframe{margin:0;width:100%;height:100%;border:0;display:block}${widget ? `${TOKENS}html,body{background:var(--panel)}iframe{width:${widget.width}px;height:${widget.height}px}` : ''}</style><iframe id="f" src="${src}"></iframe><script>
const f = document.getElementById('f'), init = ${JSON.stringify(init).replace(/</g, '\\u003c')}
window.calls = 0; window.asked = []; window.linked = null; window.quiet = null; window.at = decodeURIComponent(location.hash.slice(1))
const route = () => (${widget ? JSON.stringify(widget.route) : `{ screen: 'plugin', key: '${id}', ...(window.at && { at: window.at }) }`})
let port = null, nonce = null
const post = (m) => port ? port.postMessage(m) : f.contentWindow.postMessage(m, '*')
const on = async (m) => {
  if (m.kind === 'ready') { waits(performance.now()); return post({ ...init, route: route(), places: ${!widget} }) }
  if (m.kind === 'place') { window.at = m.at; return }
  if (m.kind === 'confirm') return post({ kind: 'confirm_result', seq: m.seq, ok: location.search !== '?no' })
  if (m.kind === 'host') return post({ kind: 'result', seq: m.seq, ok: false, error: { code: 'forbidden', message: 'not available in this check' } })
  if (m.kind !== 'call') return
  window.calls++; window.asked.push(m.method)
  try { const r = await fetch('/rpc', { method: 'POST', body: JSON.stringify({ method: m.method, args: m.args ?? {} }) }); post({ kind: 'result', seq: m.seq, ...(await r.json()) }) } finally { window.calls-- }
}
/** Measures the time until the first screen stands there with everything it asked for: from then on it asks for nothing for a moment. */
const waits = (from) => {
  const drawn = () => (f.contentDocument?.body?.innerText ?? '').trim() && !window.calls
  let since = null
  const next = () => requestAnimationFrame((now) => {
    if (!drawn()) since = null
    else if (now - (since ??= now) > 300) { window.quiet ??= Math.max(0, Math.round(since - from)); return }
    next()
  })
  next()
}
window.lead = (at) => { window.at = at; post({ kind: 'route', route: route() }) }
window.theme = (theme) => { document.documentElement.dataset.theme = theme; post({ kind: 'theme', theme, tokens_css: init.tokens_css }) }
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

/** `took` gets how long each call of the screen needed and how much came back. With `widget` its page is in the frame, on the card the app draws. */
export function serve(p, lang, { took = [], widget } = {}) {
  const policy = framePolicy(p.manifest)
  const server = createServer((req, res) => {
    const path = new URL(req.url, 'http://local').pathname
    if (path === '/rpc') {
      let body = ''
      req.on('data', (d) => { body += d }).on('end', async () => {
        const { method, args } = JSON.parse(body)
        const from = performance.now()
        const out = await p.call(method, args, 30_000).then((value) => ({ ok: true, value }), (e) => ({ ok: false, error: { message: e.message } }))
        const text = JSON.stringify(out)
        took.push({ method, args, ms: Math.round(performance.now() - from), chars: text.length })
        res.setHeader('content-type', TYPES['.json'])
        res.end(text)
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
    res.setHeader('content-security-policy', policy)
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

/**
 * Chrome with nothing of the person's own in it. It is driven over a pipe and not a port: Chrome ends when the other end of its pipe is
 * gone, also when this process is killed and cannot end it. One that stays is the person's browser to macOS, which then opens their links
 * in it, where nobody sees them.
 */
export async function openChrome(bin = findChrome()) {
  const home = mkdtempSync(join(tmpdir(), 'harness-chrome-'))
  const child = spawn(bin, ['--headless=new', '--remote-debugging-pipe', `--user-data-dir=${home}`, '--no-first-run', '--no-default-browser-check', '--no-sandbox', '--disable-gpu', '--mute-audio', '--window-size=1280,800', 'about:blank'], { stdio: ['ignore', 'ignore', 'pipe', 'pipe', 'pipe'] })
  const [, , , to, from] = child.stdio
  let said = '', gone = false
  child.stderr.on('data', (d) => { said = (said + d).slice(-1000) })
  const ended = new Promise((r) => { const end = () => { gone = true; r() }; child.on('exit', end); child.on('error', (e) => { said = e.message; end() }) })
  // Its helpers may hold the other end of the pipe for a while.
  const stop = async () => { child.kill(); await ended; for (const end of [child.stderr, to, from]) end.destroy(); await clear(home) }
  const waiting = new Map()
  const listeners = new Map()
  let seq = 0, rest = ''
  // Each message ends with a zero byte. A picture comes in many pieces.
  from.setEncoding('utf8').on('data', (d) => {
    const parts = d.split('\0')
    parts[0] = rest + parts[0]
    rest = parts.pop()
    for (const part of parts) {
      const m = JSON.parse(part)
      if (m.id) { const w = waiting.get(m.id); waiting.delete(m.id); if (m.error) w?.reject(new Error(m.error.message)); else w?.resolve(m.result) } else listeners.get(m.sessionId)?.(m)
    }
  })
  // What is said to a Chrome that has ended: `ended` tells it.
  for (const end of [to, from]) end.on('error', () => {})
  const send = (method, params = {}, sessionId) => new Promise((resolve, reject) => { waiting.set(++seq, { resolve, reject }); to.write(`${JSON.stringify({ id: seq, method, params, sessionId })}\0`) })
  // The first Chrome of a machine that has just been started reads all of itself from a cold disk, which took over 20 seconds on CI.
  let late
  const up = await Promise.race([send('Browser.getVersion').then(() => true), ended.then(() => false), new Promise((r) => { late = setTimeout(r, 90_000, false) })])
  clearTimeout(late)
  if (!up) {
    const why = gone ? 'it ended' : 'no answer in 90 seconds'
    // What it said last may still be on its way.
    await new Promise((r) => setTimeout(r, 100))
    await stop()
    throw new Error(`Chrome did not start: ${why}\n${said}`.trim())
  }
  async function page(onEvent) {
    const { targetId } = await send('Target.createTarget', { url: 'about:blank' })
    const { sessionId } = await send('Target.attachToTarget', { targetId, flatten: true })
    listeners.set(sessionId, onEvent)
    const cmd = (method, params) => send(method, params, sessionId)
    await cmd('Runtime.enable')
    await cmd('Page.enable')
    await cmd('Log.enable')
    return {
      go: (url) => cmd('Page.navigate', { url }),
      async run(fn, ...args) {
        const r = await cmd('Runtime.evaluate', { expression: `(${fn})(...${JSON.stringify(args)})`, awaitPromise: true, returnByValue: true })
        if (r.exceptionDetails) throw new Error(r.exceptionDetails.exception?.description ?? r.exceptionDetails.text)
        return r.result.value
      },
      size: (width, height) => cmd('Emulation.setDeviceMetricsOverride', { width, height, deviceScaleFactor: 1, mobile: false }),
      /** What is on the page now, as a PNG in base64. */
      picture: () => cmd('Page.captureScreenshot', { format: 'png' }).then((r) => r.data),
      /** Text and keys as a person gives them. */
      input: (method, params) => cmd(`Input.${method}`, params),
      close: () => send('Target.closeTarget', { targetId }),
    }
  }
  return { page, stop }
}

/** Runs in the page: each thing that can be pressed or filled in, with the name the assistant gets, and whether it can be seen. */
export function audit() {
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
export function pressTab(n) {
  const doc = document.getElementById('f').contentDocument
  const seen = (e) => e.getBoundingClientRect().width > 1 && !e.closest('[aria-hidden="true"],[hidden],[inert]')
  const e = [...doc.querySelectorAll('[role=tab],nav button,nav a[href]')].filter(seen)[n]
  if (e && !e.disabled) e.click()
}

/** Runs in the page: presses the first button outside the tabs of a kind that is not in `done`, those in rows first. Null when there is none. */
export function pressNext(done) {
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

/** What the app would not have let the screen load, run or send, in the words of Chrome. Null for any other event. */
export function stopped(m) {
  const text = m.method === 'Log.entryAdded' && m.params.entry.source === 'security' ? m.params.entry.text : ''
  const why = /Content Security Policy/.test(text) && /^(.*?)(?:because|violates|as it violates)[^"]*"([a-z-]+)/s.exec(text)
  return why ? `${why[1].replace(/\s+/g, ' ').trim().slice(0, 160)} (${why[2]})` : null
}

/**
 * Each widget at its size on the desktop, in every language: with an empty storage, and with the sample when it is there. With `changes`
 * it has to read the data again when a tool has changed it. How it looks is measured in English, as that of the screen is.
 */
export async function widgetFindings(p, chrome, { filled = false, changes = false, screens = [], pictures = null } = {}) {
  const out = new Map()
  const add = (rule, text) => out.set(`${rule} ${text}`, { rule, text })
  const known = new Set(Object.keys(flatten(messages(p.dir, 'en'))))
  const groups = new Set([...known].filter((k) => k.includes('.')).map((k) => k.split('.')[0]))
  for (const w of p.manifest.app?.widgets ?? []) {
    for (const lang of languages().required.filter((l) => existsSync(join(p.dir, 'locales', `${l}.json`)))) {
      const at = `the widget "${w.id}" (${lang}, ${filled ? 'with data' : 'empty storage'})`
      const { base, stop } = await serve(p, lang, { widget: w })
      const page = await chrome.page((m) => {
        if (m.method === 'Runtime.exceptionThrown') { const d = m.params.exceptionDetails; add('screen_error', `the widget "${w.id}": ${(d.exception?.description ?? d.text).split('\n')[0]}`) }
        const why = stopped(m)
        if (why) add('screen_stopped', `the widget "${w.id}": ${why}`)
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
        if (lang === 'en') {
          const { width, height } = widgetBox(w)
          const picture = async (name) => { if (pictures) pictures.push({ name: `${filled ? 'with data' : 'empty storage'}, ${name}`, lines: (await page.run(audit)).lines, png: await page.picture() }) }
          // What does not fit is `widget_cut` already.
          await lookAt(page, (rule, text) => { if (rule !== 'sideways') add(rule, text) }, { width, height, name: `the widget "${w.id}" (${w.w} by ${w.h})`, picture })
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
/** Places opened from the tabs that are looked at too. */
const MOST_OPENED = 4
/** What the computer that runs the checks may need, and it is a slow one: the time a person waits before they wonder. */
export const SLOW_CALL_MS = 1000
export const SLOW_SCREEN_MS = 3000
/** Calls an open screen may make in `IDLE_MS` with nobody touching it: twice a second. */
export const MOST_IDLE = 5
/** How many places are looked into for what opens from them, and how many buttons are pressed there. */
const MOST_PLACES = 6
const MOST_KINDS = 8
/** Longer than a screen usually waits between two looks at its server. */
const IDLE_MS = 2500
/**
 * The first screen, and with `tabs` each tab of it and what opens from there: the app's back and forward have to lead through what
 * the plugin told the app. What was drawn goes into `screens`, and each way
 * from one place to another into `went`. With `changes`, a tool can change the data:
 * the screen has to read it again when the app says so. With `look`, how it looks and how long it takes is measured as well: the
 * numbers go into `measured`, and a picture of each look into `pictures`, when there is one.
 */
export async function screenFindings(p, chrome, { lang = 'en', tabs = true, changes = false, title = '', screens = [], went = [], look: looks = false, measured = {}, pictures = null } = {}) {
  const out = new Map()
  // What needs the app itself fails here and is no fault of the screen. `key`: what makes two findings the same one.
  const add = (rule, text, key = text) => { if ((rule !== 'screen_error' || !/not available (outside the app|in this check)/.test(text)) && !out.has(`${rule} ${key}`)) out.set(`${rule} ${key}`, { rule, text, key }) }
  const took = []
  const { base, stop } = await serve(p, lang, { took })
  const page = await chrome.page((m) => {
    if (m.method === 'Runtime.exceptionThrown') { const d = m.params.exceptionDetails; add('screen_error', (d.exception?.description ?? d.text).split('\n')[0]) }
    if (m.method === 'Runtime.consoleAPICalled' && m.params.type === 'error') add('screen_error', m.params.args.map((a) => a.value ?? a.description ?? '').join(' ').split('\n')[0].slice(0, 200))
    const why = stopped(m)
    if (why) add('screen_stopped', why)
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
    const opened = new Set()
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
        if (now.at !== from.at) opened.add(now.at)
        await andBack(from, now, next.name, press)
      }
    }
    if (looks) await measureAll([...opened].slice(0, MOST_OPENED))
    return [...out.values()]
    async function measureAll(opened) {
      const { width, height } = { width: 1280, height: 800, ...p.manifest.app?.window }
      const pale = new Map()
      const picture = async (name) => { if (pictures) pictures.push({ name: [title, name].filter(Boolean).join(', '), lines: (await page.run(audit)).lines, png: await page.picture() }) }
      const each = (name, focus) => lookAt(page, add, { width: Math.max(width, NARROW), height, name, focus, picture, pale })
      await page.size(Math.max(width, NARROW), height)
      const opening = took.length
      const first = await open('')
      const stands = async () => {
        for (const end = Date.now() + 5000; Date.now() < end; await new Promise((r) => setTimeout(r, 100))) { const ms = await page.run(() => window.quiet); if (ms !== null) return ms }
        return null
      }
      let quiet = await stands()
      if (quiet !== null) quiet = await quickest(quiet, SLOW_SCREEN_MS, async () => { await open(''); return await stands() ?? Infinity })
      await page.run(() => { window.asked = [] })
      await new Promise((r) => setTimeout(r, IDLE_MS))
      const idle = await page.run(() => window.asked)
      if (idle.length > MOST_IDLE) add('restless', `the open screen asks its server ${idle.length} times in ${IDLE_MS / 1000} s with nobody touching it: ${[...new Set(idle)].join(', ')}`, 'idle')
      if (quiet > SLOW_SCREEN_MS) add('slow_screen', `the first screen stands there after ${(quiet / 1000).toFixed(1)} s`, 'first')
      await each(tabs && first.tabs.length ? first.chosen[0] ?? 'the first screen' : 'the first screen', tabs)
      for (let n = 0; tabs && n < Math.min(first.tabs.length, MOST_TABS); n++) {
        if (first.chosen.includes(first.tabs[n])) continue
        await open('')
        await page.run(pressTab, n)
        await look()
        await each(first.tabs[n])
      }
      for (const to of opened) { await open(to); await each(to) }
      const slowest = new Map()
      // Only opening a place asked for these, so they read and can be asked again. What a call for nothing needs is the computer's share.
      const now = () => performance.now()
      const own = async ({ method, args }) => {
        const from = now()
        await p.call('harness.nothing').catch(() => {})
        const between = now()
        await p.call(method, args, 30_000).catch(() => {})
        return now() - between - (between - from)
      }
      for (const c of took.slice(opening)) if (!(slowest.get(c.method)?.ms >= c.ms)) slowest.set(c.method, c)
      for (const c of slowest.values()) c.ms = await quickest(c.ms, SLOW_CALL_MS, () => own(c))
      for (const c of slowest.values()) if (c.ms > SLOW_CALL_MS) add('slow_call', `"${c.method}" takes ${(c.ms / 1000).toFixed(1)} s`, c.method)
      Object.assign(measured, { [title || 'screen']: { first_screen_ms: quiet, calls_while_idle: idle.length, pale_texts: [...pale.values()].slice(0, 20), slowest_calls: [...slowest.values()].sort((a, b) => b.ms - a.ms).slice(0, 8).map(({ method, ms, chars }) => ({ method, ms, chars })) } })
    }
  } finally {
    await page.close().catch(() => {})
    stop()
  }
}
