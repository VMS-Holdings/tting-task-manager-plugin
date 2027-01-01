// What only this plugin's sections share: their texts and server calls, number formats and the pieces they are drawn from.
function toast(text, level = 'error') { post({ kind: 'toast', text, level }) }
const go = (route) => post({ kind: 'go', route })
/** Asks before something is gone for good. */
const sure = (title, confirm) => confirmAsk(title, '', confirm, true)
const openTask = (ref) => post({ kind: 'open_task', ref })


// ---------- places, see place.js ----------
/** An opened item in a place: `metric-<id>`. The one a list opens by itself, its first, has none. */
const itemPlace = (kind, id, list) => id && id !== list?.[0]?.id ? `${kind}-${encodeURIComponent(id)}` : ''
/** The id of the item of this kind in a place, '' without one. */
function itemIn(parts, kind) {
  const part = parts.find((x) => x.startsWith(kind + '-'))
  return part ? decodeURIComponent(part.slice(kind.length + 1)) : ''
}
/** The id when the list still has it, else the one the list opens by itself. */
const itemOrFirst = (id, list) => list?.some((x) => x.id === id) ? id : list?.[0]?.id ?? null

/** Texts and server calls of one section: `t('ui.save')` reads `<section>.ui.save`. */
function scope(section) {
  const find = (key) => [raw(`${section}.${key}`), raw(key)].find((m) => typeof m === 'string')
  const has = (key) => find(key) !== undefined
  const t = (key, vars = {}) => { const m = find(key); return m === undefined ? key : format(m, vars) }
  const errorText = (err) => {
    const key = err?.message ?? String(err)
    if (has(key)) return t(key)
    console.error(section, key)
    return raw('shell.failed')
  }
  const call = async (method, args = {}) => {
    try {
      return await request('call', { method: `${section}.${method}`, args })
    } catch (e) {
      // The app may wrap the key in its own sentence: `… (data.error.no_file)`.
      const key = /\(([a-z_]+(?:\.[a-z_]+)+)\)$/.exec(e.message)?.[1] ?? e.message
      const own = section + '.'
      throw new Error(key.startsWith(own) ? key.slice(own.length) : key)
    }
  }
  /** One thing that may be gone by now: null when it is, undefined when it could not be read. */
  const readOne = async (method, args) => {
    try { return await call(method, args) } catch (e) { if (e.message === 'error.not_found') return null; toast(errorText(e)) }
  }
  return { t, has, errorText, call, readOne }
}

// ---------- formats ----------
const CJK = () => ['ko', 'ja', 'zh-Hans'].includes(lang)
const esc = (s) => String(s ?? '').replace(/[&<>"']/g, (c) => ({ '&': '&amp;', '<': '&lt;', '>': '&gt;', '"': '&quot;', "'": '&#39;' })[c])
function clipText(s, n) { s = String(s ?? ''); return s.length > n ? s.slice(0, n - 1) + '…' : s }
function withUnit(text, unit) {
  if (!unit || text === '-') return text
  return CJK() || unit === '%' ? text + unit : text + ' ' + unit
}
function fmtNum(v, unit = '') {
  if (v == null || !isFinite(v)) return '-'
  const a = Math.abs(v)
  const dec = a >= 100 || Number.isInteger(v) ? 0 : a >= 1 ? 2 : 4
  let text = new Intl.NumberFormat(lang, { maximumFractionDigits: dec }).format(v)
  if ((text.match(/\d/g) || []).length > 8) {
    if (lang === 'ko') {
      const [div, u] = a >= 1e12 ? [1e12, '조'] : a >= 1e8 ? [1e8, '억'] : [1e4, '만']
      text = (v < 0 ? '-' : '') + String(Number((a / div).toFixed(2))) + u
    } else {
      text = new Intl.NumberFormat(lang, { notation: 'compact', maximumFractionDigits: 2 }).format(v)
    }
  }
  return withUnit(text, unit)
}
function pct(v) {
  if (v == null || !isFinite(v)) return '-'
  const r = Math.round(v * 10) / 10
  if (r === 0) return '0%'
  return (r > 0 ? '+' : '-') + new Intl.NumberFormat(lang, { maximumFractionDigits: 1 }).format(Math.abs(r)) + '%'
}
function when(iso, tz) {
  if (!iso) return '-'
  const d = new Date(iso)
  if (isNaN(d)) return iso
  const parts = (timeZone) => new Intl.DateTimeFormat('en-CA', { timeZone, month: 'numeric', day: 'numeric', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).formatToParts(d)
  let list
  try { list = parts(tz || undefined) } catch { list = parts(undefined) }
  const p = Object.fromEntries(list.map((x) => [x.type, x.value]))
  return `${Number(p.month)}/${Number(p.day)} ${p.hour}:${p.minute}`
}
function whenShort(iso) {
  const full = when(iso)
  return new Date(iso).toDateString() === new Date().toDateString() ? full.split(' ')[1] : full
}

// ---------- elements ----------
const btn = (cls, text, onclick, extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
/** A name over one control, or over a group of them. */
const field = (label, control) => control instanceof Element && control.matches('input, select, textarea')
  ? h('label', { class: 'field' }, h('span', { class: 'label' }, label), control)
  : h('div', { class: 'field', role: 'group', 'aria-label': label }, h('span', { class: 'label' }, label), control)
function input(value, oninput, extra = {}) { return h('input', { value: value ?? '', oninput: (e) => oninput(e.target.value), ...extra }) }
/** `onchange` keeps what was picked at once, so drawing again must not put the pick back. */
function select(value, options, onchange, extra = {}) {
  return h('select', { onchange: (e) => { TYPED.field = null; onchange(e.target.value) }, ...extra },
    options.map(([v, label]) => h('option', { value: v, selected: String(v) === String(value ?? '') ? 'selected' : null }, label)))
}
/** A line that adds what is typed in it. `label` names it where it has no name of its own. */
function adder(id, label, onadd, extra = {}, button = '') {
  const box = h('input', { id, class: 'sm', maxlength: 40, placeholder: label, 'aria-label': label, ...extra })
  return h('form', { class: 'row', onsubmit: (e) => { e.preventDefault(); const text = box.value.trim(); if (!text) return; TYPED.saved(box); box.value = ''; onadd(text) } }, box, button ? h('button', { class: 'btn outline', type: 'submit' }, button) : null)
}
function seg(value, options, onpick, cls = '') {
  return h('div', { class: 'seg ' + cls }, options.map(([v, label]) => h('button', { type: 'button', class: v === value ? 'on' : '', 'aria-pressed': v === value, onclick: () => onpick(v) }, label)))
}
const badge = (text, cls = '') => h('span', { class: 'badge ' + cls }, text)
const dot = (cls = '', label = '') => h('span', { class: 'dot ' + cls, role: label ? 'img' : null, 'aria-label': label || null })
const sw = (label, on, onclick, cls = '') => h('button', { type: 'button', class: 'switch ' + (on ? 'on ' : '') + cls, role: 'switch', 'aria-label': label, 'aria-checked': !!on, onclick })
const count = (n) => h('span', { class: 'cnt num' }, String(n))
/** What draws itself as markup: lines and marks made of numbers, never a text of a person. */
function drawn(cls, markup) { const el = h('span', { class: cls }); el.innerHTML = markup; return el }
const sec = (title, n, ...right) => h('div', { class: 'sec' }, h('h2', {}, title), n == null ? null : count(n), right.flat().some(Boolean) ? h('div', { class: 'r' }, right) : null)
/** The one empty box: what is missing, what to do, and the button that does it. */
const empty = (title, hint, action) => h('div', { class: 'empty' }, h('b', {}, title), hint ? h('span', {}, hint) : null, action ?? null)
const loading = () => h('div', { class: 'meta pad-y' }, raw('shell.loading'))
const removeX = (label, onclick) => h('button', { type: 'button', class: 'x', 'aria-label': label, title: label, onclick }, '×')
/** A side panel over the screen, closed by its scrim, its button or Escape. */
function drawer(title, onclose, body, foot) {
  return [h('div', { class: 'drawer-scrim', onclick: onclose }),
    h('div', { class: 'drawer', role: 'dialog', 'aria-label': title },
      h('div', { class: 'between' }, h('h2', {}, title), btn('sm ghost', raw('shell.close'), onclose, { id: 'drawer-close' })), body, foot ? h('div', { class: 'foot' }, foot) : null)]
}

/** The button of a table row: the keyboard and the assistant use it, and a press on the rest of the row is a press on it. */
const rowBtn = (text, onclick, extra = {}) => h('button', { type: 'button', class: 'rowbtn', onclick, ...extra }, text)
addEventListener('click', (e) => {
  const cell = e.target.closest?.('td')
  if (cell && !cell.querySelector('input, select') && !e.target.closest('button, a') && String(getSelection()) === '') cell.parentElement.querySelector('.rowbtn')?.click()
})

// ---------- drafts ----------
const isMap = (v) => !!v && typeof v === 'object' && !Array.isArray(v)
const same = (a, b) => a === b || JSON.stringify(a) === JSON.stringify(b)
/** What the person changed in `mine` since it was read as `was`, laid over `now`, which a tool may have changed meanwhile. */
function rebase(was, mine, now) {
  if (same(mine, was) || same(mine, now)) return structuredClone(now)
  if (same(now, was)) return mine
  if (isMap(mine) && isMap(now)) {
    const old = isMap(was) ? was : {}, out = {}
    for (const k of new Set([...Object.keys(now), ...Object.keys(mine)])) {
      const v = rebase(old[k], mine[k], now[k])
      if (v !== undefined) out[k] = v
    }
    return out
  }
  const old = Array.isArray(was) ? was : [], keyOf = (x) => isMap(x) ? x.id : x
  if (Array.isArray(mine) && Array.isArray(now) && [...old, ...mine, ...now].every((x) => typeof keyOf(x) === 'string')) {
    const find = (list, x) => list.find((y) => keyOf(y) === keyOf(x))
    return [...now.filter((x) => find(mine, x) !== undefined || find(old, x) === undefined).map((x) => find(mine, x) === undefined ? x : rebase(find(old, x), find(mine, x), x)),
      ...mine.filter((x) => find(old, x) === undefined && find(now, x) === undefined)]
  }
  // Lists without ids: each item where it was, then what each side has added.
  if (Array.isArray(mine) && Array.isArray(now) && mine.length >= old.length && now.length >= old.length) {
    // What both have added is the draft's own item, saved already.
    const added = now.slice(old.length)
    return [...old.map((x, i) => rebase(x, mine[i], now[i])), ...added, ...mine.slice(old.length).filter((x) => !added.some((y) => same(x, y)))]
  }
  return mine
}
/** Keeps the draft `S[key]` in step with what is saved: what a tool changed comes in, what the person changed stays. */
function follow(S, key, now) {
  S[key] = S[key] ? rebase(S[key + 'Was'], S[key], now) : structuredClone(now)
  S[key + 'Was'] = structuredClone(now)
  return S[key]
}
/** `sent` was saved and the server answered with `now`: what the person changed meanwhile stays. */
function settled(S, key, sent, now) {
  S[key] = rebase(sent, S[key] ?? sent, now)
  S[key + 'Was'] = structuredClone(now)
}
/** For what is read again and again: says whether a reading is still the last one, since answers come in any order. */
const readings = () => { let last = 0; return () => { const mine = ++last; return () => mine === last } }
/** Changes that read what is saved and write it back go one after another: two at once would lose one. */
let turn = Promise.resolve()
const inTurn = (fn) => (turn = turn.then(fn, fn))
/** A new item of a draft needs an id of its own until the server gives it one. */
let fresh = 0
const newId = () => `new-${++fresh}`
const savedId = (x) => String(x.id).startsWith('new-') ? { ...x, id: '' } : x

function copyText(text) {
  const done = () => toast(raw('shell.copied'), 'ok')
  const fallback = () => {
    const ta = h('textarea', { style: 'position:fixed;left:-9999px' })
    ta.value = text
    document.body.append(ta)
    ta.select()
    try { document.execCommand('copy'); done() } catch { toast(raw('shell.failed')) }
    ta.remove()
  }
  if (navigator.clipboard?.writeText) navigator.clipboard.writeText(text).then(done, fallback)
  else fallback()
}
/** Files the person picks, copied into the app's own folder first. */
function pickFiles(accept, multiple = false) {
  return new Promise((resolve, reject) => {
    const el = h('input', { type: 'file', accept, multiple, style: 'display:none' })
    el.addEventListener('cancel', () => { el.remove(); resolve([]) })
    el.addEventListener('change', () => {
      const files = [...el.files].slice(0, 20)
      el.remove()
      if (!files.length) return resolve([])
      request('import_files', { files, x: 0, y: 0 }).then((r) => resolve(r.items ?? []), reject)
    })
    document.body.append(el)
    el.click()
  })
}

/** How series tell apart without colour: tone, width and dash. */
const STROKES = [
  { c: 'var(--ink)', w: 2, d: '' },
  { c: 'var(--ring)', w: 2, d: '' },
  { c: 'var(--ink2)', w: 1.5, d: '5 4' },
  { c: 'var(--ring)', w: 1.5, d: '2 3' },
  { c: 'var(--ink2)', w: 1.5, d: '9 3 2 3' },
  { c: 'var(--ring)', w: 1.5, d: '9 4' },
]
const FILLS = ['var(--ink)', 'var(--ring)', 'var(--line)', 'var(--ink2)', 'var(--input)', 'var(--ink3)']
