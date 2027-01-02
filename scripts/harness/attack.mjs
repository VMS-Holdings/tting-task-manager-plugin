// Tries on a running plugin what somebody with bad intentions would: words in its storage that are HTML, words in every field that end a
// piece of SQL, and a secret that must not come out again. It runs on a copy of the storage, cut off from the network where the
// computer allows it. HARNESS.md, "Security".
import { cpSync, existsSync, mkdtempSync, readFileSync, rmSync, statSync } from 'node:fs'
import { spawnSync } from 'node:child_process'
import { randomBytes } from 'node:crypto'
import { tmpdir } from 'node:os'
import { join } from 'node:path'
import { walk } from '../lib.mjs'
import { sqliteOf, startPlugin } from './proc.mjs'
import { audit, pressNext, pressTab, serve } from './screen.mjs'
import { calledWith } from './source.mjs'

/** An element nobody has. Where a text stays a text it is read, and where it became HTML it is found. */
const MARK = '<i data-harness-mark></i>'
/** It also ends an attribute it may stand in. */
const HTML = `"'>${MARK}`
/** It ends a value of SQL, a name and a search of FTS5. */
const SQL = `x'")`
export const SECRET = `harness-canary-${randomBytes(6).toString('hex')}`
/** What SQLite says about a statement that is none. */
const BROKEN = /syntax error|unrecognized token|no such column|incomplete input|unterminated string|malformed MATCH|unknown special query|SQL logic error/i
const MOST_ROWS = 300
const MOST_TRIES = 1500
const ATTACK_MS = 45_000
const MOST_PRESSED = 10
/** Pages at once. More of them wait for each other. */
const AT_ONCE = 4

/** The words in front of a program that take its network away, or null where the computer has none. */
export function cutOff() {
  const ways = { darwin: ['sandbox-exec', '-p', '(version 1)(allow default)(deny network*)'], linux: ['unshare', '-rn'] }[process.platform]
  return ways && spawnSync(ways[0], [...ways.slice(1), 'true']).status === 0 ? ways : null
}

/** A text as a person writes one: with a space, a capital letter or a letter of another alphabet. A code, a key, a date or an address is none. */
const written = (v) => v.length > 1 && v.length < 20_000 && /\p{L}/u.test(v) && (/\s/.test(v) || /[^\x00-\x7F]/.test(v) || /^\p{Lu}\p{Ll}/u.test(v)) && !/^(https?:|data:|[\w-]+\/[\w.+-]+$|\d{4}-\d\d-\d\dT)/.test(v)
const withMark = (v) => {
  if (typeof v === 'string') return written(v) ? v + HTML : v
  if (Array.isArray(v)) return v.map(withMark)
  return v && typeof v === 'object' ? Object.fromEntries(Object.entries(v).map(([k, x]) => [k, withMark(x)])) : v
}
function marked(text) {
  if (/^\s*[[{]/.test(text)) { try { return JSON.stringify(withMark(JSON.parse(text))) } catch { /* not JSON after all */ } }
  return withMark(text)
}

/** Puts HTML behind every text a person could have written. How many there are. */
export async function spoil(db) {
  const sqlite = await sqliteOf()
  if (!sqlite || !existsSync(db)) return 0
  const c = new sqlite.DatabaseSync(db)
  const q = (name) => `"${name.replaceAll('"', '""')}"`
  let n = 0
  try {
    c.exec('PRAGMA foreign_keys = OFF')
    const all = c.prepare("SELECT name, sql FROM sqlite_master WHERE type = 'table' AND name NOT LIKE 'sqlite_%'").all()
    const virtual = all.filter((t) => /^CREATE VIRTUAL/i.test(t.sql ?? '')).map((t) => t.name)
    c.exec('BEGIN')
    for (const { name } of all.filter((t) => !virtual.some((v) => t.name === v || t.name.startsWith(`${v}_`)))) {
      const keys = new Set(c.prepare(`PRAGMA foreign_key_list(${q(name)})`).all().map((k) => k.from))
      for (const col of c.prepare(`PRAGMA table_info(${q(name)})`).all().filter((x) => !x.pk && !keys.has(x.name))) {
        let rows, write
        try {
          rows = c.prepare(`SELECT rowid AS at, ${q(col.name)} AS v FROM ${q(name)} WHERE typeof(${q(col.name)}) = 'text' LIMIT ${MOST_ROWS}`).all()
          write = c.prepare(`UPDATE ${q(name)} SET ${q(col.name)} = ? WHERE rowid = ?`)
        } catch { continue } // No rowid, or a column that is worked out.
        for (const { at, v } of rows) {
          const next = marked(v)
          if (next === v) continue
          // One of a fixed list, or a limit on its length: the storage refuses it, as it should.
          try { write.run(next, at); n++ } catch { break }
        }
      }
    }
    c.exec('COMMIT')
  } finally { c.close() }
  return n
}

/** HTML the server made, with a text in it that is still HTML. A text that is nothing but that text has no other tag. */
export const madeHtml = (text) => text.includes(MARK) && /<(p|div|span|td|th|tr|li|h[1-6]|svg|text|b|strong|a|section|article|table)[\s>]/i.test(text.replaceAll(MARK, ''))
function* texts(v, at = '') {
  if (typeof v === 'string') yield [at, v]
  else if (v && typeof v === 'object') for (const [k, x] of Object.entries(v)) yield* texts(x, Array.isArray(v) ? at : `${at}${at && '.'}${k}`)
}

/** Runs in the page: where the mark became an element. */
function live() {
  const doc = document.getElementById('f').contentDocument
  const out = []
  for (const e of doc.querySelectorAll('[data-harness-mark]')) {
    const box = e.closest('[id],[class]') ?? e.parentElement
    out.push(`<${box.tagName.toLowerCase()}${box.id ? ` id=${box.id}` : ''}${typeof box.className === 'string' && box.className ? ` class=${box.className.slice(0, 40)}` : ''}>`)
  }
  return [...new Set(out)]
}

/** Runs `jobs`, a few at once. */
async function together(jobs) {
  const left = [...jobs]
  await Promise.all(Array.from({ length: AT_ONCE }, async () => { while (left.length) await left.shift()() }))
}

/** Opens the screens on the spoiled storage: every tab, and one button of each kind there. Each tab has a page of its own. */
async function screens(p, chrome, took, add) {
  const done = []
  const visit = async ({ widget, tab, name }) => {
    const { base, stop } = await serve(p, 'en', { took, widget })
    const page = await chrome.page(() => {})
    const settle = async () => {
      let quiet = 0
      for (const end = Date.now() + 10_000; Date.now() < end && quiet < 3;) { await new Promise((r) => setTimeout(r, 40)); quiet = (await page.run(() => window.calls).catch(() => 1)) > 0 ? 0 : quiet + 1 }
    }
    const look = async (where) => { await settle(); for (const box of await page.run(live)) add('text_runs', `a text from the storage is HTML in ${box} (${where})`, box) }
    const open = async () => {
      await page.go('about:blank')
      await page.go(`${base}/?no`)
      let a = null
      for (const end = Date.now() + 8000; Date.now() < end && !(a?.linked && a.text);) { await settle(); a = await page.run(audit).catch(() => null) }
      if (tab !== undefined) { await page.run(pressTab, tab); await settle() }
      return a
    }
    try {
      const first = await open()
      await look(name)
      for (let n = 0; !widget && n < MOST_PRESSED; n++) {
        if (n) await open()
        const next = await page.run(pressNext, done)
        if (!next) break
        done.push(next.kind)
        await look(`"${next.name.replace(/["'<].*$/, '')}" in ${name}`)
      }
      return first
    } finally { await page.close().catch(() => {}); stop() }
  }
  const first = await visit({ name: 'the first screen' })
  await together([
    ...(p.manifest.app?.widgets ?? []).map((widget) => () => visit({ widget, name: `the widget "${widget.id}"` })),
    ...(first?.tabs ?? []).slice(0, 12).map((name, tab) => () => visit({ tab, name })),
  ])
}

/** One value a schema takes, with the same for everything it asks for. */
function sampleOf(s, key = '') {
  if (!s || typeof s !== 'object') return 'x'
  if (s.enum) return s.enum[0]
  if ('const' in s) return s.const
  const one = s.anyOf ?? s.oneOf
  if (one) return sampleOf(one[0], key)
  const type = Array.isArray(s.type) ? s.type[0] : s.type
  if (type === 'integer' || type === 'number') return Math.max(1, s.minimum ?? 1)
  if (type === 'boolean') return false
  if (type === 'array') return [sampleOf(s.items, key)]
  if (type === 'object' || s.properties) return Object.fromEntries(Object.entries(s.properties ?? {}).map(([k, x]) => [k, sampleOf(x, k)]))
  return /YYYY-MM-DD/.test(s.description ?? '') ? new Date().toISOString().slice(0, 10) : /YYYY-MM/.test(s.description ?? '') ? new Date().toISOString().slice(0, 7) : 'x'
}
/** `args` once for each value in it, with that value spoiled. */
function* each(args, path = []) {
  const at = path.reduce((v, k) => v[k], args)
  for (const [k, v] of Object.entries(at)) {
    if (v && typeof v === 'object') { yield* each(args, [...path, k]); continue }
    if (typeof v === 'boolean') continue
    const next = structuredClone(args)
    path.reduce((x, y) => x[y], next)[k] = SQL
    yield [[...path, k].filter((x) => Number.isNaN(Number(x))).join('.'), next]
  }
}

/** What the screens were not seen to ask, with the names their code gives. What each value is nobody knows, so all of them are a text, then a number. */
function unasked(dir, methods, took) {
  const ui = join(dir, 'ui')
  const asked = new Set(took.map((c) => c.method))
  const out = []
  for (const f of existsSync(ui) ? walk(ui).filter((f) => f.endsWith('.js')) : []) {
    for (const [method, keys] of Object.entries(calledWith(readFileSync(join(ui, f), 'utf8')))) {
      if (methods.includes(method) && !asked.has(method)) for (const v of ['x', 1]) out.push({ method, guessed: true, args: Object.fromEntries(keys.map((k) => [k, v])) })
    }
  }
  return out
}

/** Everything the assistant and the screens can ask, with a quote in each value. What nobody asked comes last and as it is: some of it empties the storage. */
function* questions(answer, took) {
  for (const t of answer.tools ?? []) {
    const props = t.inputSchema?.properties ?? {}
    for (const action of props.action?.enum ?? [null]) {
      const given = Object.fromEntries(Object.entries(props).filter(([k]) => k !== 'action').map(([k, s]) => [k, sampleOf(s, k)]))
      const need = Object.fromEntries(Object.entries(given).filter(([k]) => t.inputSchema.required?.includes(k)))
      for (const k of Object.keys(given)) {
        // One value beside what has to be there: two together are often refused before either is used.
        for (const [at, args] of each({ [k]: given[k] })) yield { name: `${t.name}${action ? ` ${action}` : ''}`, at, kind: 'tool', body: { name: t.name, args: { ...need, ...args, ...(action && { action }) } } }
      }
    }
    if (props.action) yield { name: t.name, at: 'action', kind: 'tool', body: { name: t.name, args: { action: SQL } } }
  }
  const seen = new Set()
  for (const { method, args } of took) {
    for (const [at, next] of each(args ?? {})) {
      const key = `${method} ${at} ${JSON.stringify(args, (_, v) => (v && typeof v === 'object' ? v : typeof v))}`
      if (seen.has(key)) continue
      seen.add(key)
      yield { name: method, at, kind: 'call', body: { method, args: next } }
    }
  }
  for (const method of answer.methods ?? []) if (!took.some((c) => c.method === method && !c.guessed)) yield { name: method, at: '', kind: 'call', body: { method, args: {} } }
}

/** Files of the plugin's folder that hold the secret. */
const holding = (data) => walk(data).filter((f) => { const at = join(data, f); return statSync(at).size < 50e6 && readFileSync(at).includes(SECRET) })

/**
 * `dir` and `data`: a plugin laid out like its bundle, and the storage it has worked with. Nothing of it is changed.
 * `{ findings, tried }`: what went wrong, and how much was tried.
 */
export async function attack(dir, data, chrome) {
  const found = new Map()
  const add = (rule, text, key = text) => { if (!found.has(`${rule} ${key}`)) found.set(`${rule} ${key}`, { rule, text }) }
  const at = mkdtempSync(join(tmpdir(), 'harness-attack-'))
  cpSync(data, at, { recursive: true })
  const alone = cutOff()
  const tried = { texts: 0, questions: 0, offline: !!alone }
  let p
  try {
    tried.texts = await spoil(join(at, `${JSON.parse(readFileSync(join(dir, 'plugin.json'), 'utf8')).id}.sqlite`))
    // Without the network no service gets a key nobody made.
    p = await startPlugin(dir, at, { before: alone ?? [], ...(alone && { secret: SECRET }) })
    const answer = await p.activate()
    const took = []
    const answers = (name, value) => {
      for (const [k, text] of texts(value)) {
        if (alone && text.includes(SECRET)) add('secret_out', `the answer to "${name}" holds a secret${k ? ` in \`${k}\`` : ''}`, name)
        if (madeHtml(text)) add('text_runs', `"${name}" answers with HTML${k ? ` in \`${k}\`` : ''}, and a text from the storage is HTML in it`, name)
      }
    }
    const heard = p.call
    p.call = async (method, ...rest) => { const v = await heard(method, ...rest); answers(method, v); return v }
    if (chrome && p.manifest.ui) await screens(p, chrome, took, add)
    const end = Date.now() + ATTACK_MS
    for (const t of answer.tools ?? []) if (t.annotations?.readOnlyHint) await p.request('tool', { name: t.name, args: {} }, 5000).then((v) => answers(t.name, v), () => {})
    for (const q of questions(answer, [...took, ...unasked(dir, answer.methods ?? [], took)])) {
      if (tried.questions++ >= MOST_TRIES || Date.now() > end || p.ended) break
      const from = p.logged
      const said = await p.request(q.kind, q.body, 5000).then((v) => { answers(q.name, v); return '' }, (e) => e.message)
      // The log comes by another pipe, and may be a moment behind.
      if (said) await new Promise((r) => setTimeout(r, 2))
      const broken = [said, p.logged > from ? p.stderr.slice(from - p.logged) : ''].map((s) => s.split('\n').find((l) => BROKEN.test(l))).find(Boolean)
      if (broken && q.at) add('sql_breaks', `a quote in \`${q.at}\` of "${q.name}" ends the SQL: ${broken.trim().slice(0, 160)}`, `${q.name} ${q.at}`)
    }
    if (p.ended) add('sql_breaks', `the process ended while values with a quote were tried${p.stderr ? `: ${p.stderr.trim().split('\n').at(-1).slice(0, 160)}` : ''}`)
    if (alone && p.stderr.includes(SECRET)) add('secret_out', 'the log of the plugin holds a secret')
    if (alone) for (const f of holding(at)) add('secret_out', `${f.replace(/^.*\.sqlite.*$/, 'the storage')} holds a secret: only the app keeps it`, f.replace(/-(wal|shm)$/, ''))
  } finally {
    if (p && !p.ended) { p.kill(); await p.exit }
    rmSync(at, { recursive: true, force: true, maxRetries: 5, retryDelay: 200 })
  }
  return { findings: [...found.values()], tried }
}
