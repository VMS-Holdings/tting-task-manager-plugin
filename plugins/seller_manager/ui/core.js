// What every part of the screen stands on: the app's messages, texts and elements.
let lang = 'en'
let messages = {}
let seq = 0
const waiting = new Map()
const byId = (id) => document.getElementById(id)

// ---------- the app ----------
const post = (msg) => parent.postMessage(msg, '*')
function request(kind, body) {
  return new Promise((resolve, reject) => {
    waiting.set(++seq, { resolve, reject })
    post({ kind, seq, ...body })
  })
}
const call = (method, args = {}) => request('call', { method, args })
/** Work that may take minutes: begins it, then asks until the answer is there. */
async function job(method, args = {}) {
  let r = await call('start', { method, args })
  while (r.job) r = await call('wait', { job: r.job })
  return r.value
}
/** Saves one thing as it is written, one save after another. What could not be saved is tried again with the next. */
function keeps(p, send) {
  let timer = 0, last = Promise.resolve()
  p.touch = () => {
    p.dirty = true
    clearTimeout(timer)
    timer = setTimeout(() => p.saving().catch(tell), 700)
  }
  p.saving = () => {
    clearTimeout(timer)
    if (p.gone) return Promise.resolve()
    if (!p.dirty) return last
    p.dirty = false
    last = last.catch(() => {}).then(() => p.gone || send(p)).catch((e) => {
      p.gone ||= /error\.(product|page)_gone/.test(e.message)
      p.dirty = !p.gone
      throw e
    })
    return last
  }
  p.discard = () => { clearTimeout(timer); p.gone = true; return last.catch(() => {}) }
  return p
}
/** Saves what was being written before something else takes its place. What cannot be saved is given up only when the seller says so. */
async function leave(p) {
  try { await p?.saving() } catch (e) {
    if (p.gone) return tell(e)
    if (!await confirmAsk(t('common.unsaved'), errorText(e), t('common.give_up'), true)) throw e
    await p.discard()
  }
}
const saveFile = (file) => request('save_file', { file })
const toast = (text, level = 'ok') => post({ kind: 'toast', text, level })
const tell = (e) => toast(errorText(e), 'error')
const openUrl = (url) => post({ kind: 'open', url })
const confirmAsk = (title, body, confirm, danger = false) => request('confirm', { title, body, confirm, danger }).catch(() => false)
function settle(m) {
  const w = waiting.get(m.seq)
  if (!w) return
  waiting.delete(m.seq)
  if (m.kind === 'confirm_result') w.resolve(!!m.ok)
  else m.ok ? w.resolve(m.value) : w.reject(new Error(m.error?.message ?? m.error))
}

// ---------- texts ----------
const raw = (key) => messages[key] ?? key.split('.').reduce((o, k) => o?.[k], messages)
const comma = (n) => new Intl.NumberFormat(lang).format(n)
/** ICU messages with `{name}` and `{n, plural, …}`. */
function format(msg, vars) {
  let out = ''
  for (let i = 0; i < msg.length; i++) {
    if (msg[i] !== '{') { out += msg[i]; continue }
    let depth = 1, j = i + 1
    while (j < msg.length && depth) { if (msg[j] === '{') depth++; if (msg[j] === '}') depth--; j++ }
    const body = msg.slice(i + 1, j - 1)
    const [name, type] = body.split(',', 2).map((s) => s.trim())
    const value = vars[name]
    if (type === 'plural') {
      const options = {}
      const rest = body.slice(body.indexOf(',', body.indexOf(',') + 1) + 1)
      const re = /\s*(=?\w+)\s*\{/g
      let m
      while ((m = re.exec(rest))) {
        let d = 1, k = re.lastIndex
        while (k < rest.length && d) { if (rest[k] === '{') d++; if (rest[k] === '}') d--; k++ }
        options[m[1]] = rest.slice(re.lastIndex, k - 1)
        re.lastIndex = k
      }
      const n = Number(value) || 0
      out += format((options['=' + n] ?? options[new Intl.PluralRules(lang).select(n)] ?? options.other ?? '').replace(/#/g, comma(n)), vars)
    } else out += typeof value === 'number' ? comma(value) : value ?? ''
    i = j - 1
  }
  return out
}
function t(key, vars = {}) { const m = raw(key); return typeof m === 'string' ? format(m, vars) : key }
function errorText(e) {
  const key = /error\.[a-z_]+/.exec(String(e?.message ?? e))?.[0]
  if (key && typeof raw(key) === 'string') return t(key)
  console.error(e)
  return t('error.failed')
}

// ---------- elements ----------
function h(tag, props = {}, ...children) {
  const node = document.createElement(tag)
  for (const [k, v] of Object.entries(props || {})) {
    if (v == null || v === false) continue
    if (k === 'class') node.className = v
    else if (k === 'value') node.value = v
    else if (['checked', 'disabled', 'readOnly', 'multiple', 'selected'].includes(k)) node[k] = !!v
    else if (k.startsWith('on')) node.addEventListener(k.slice(2), v)
    else node.setAttribute(k, v === true ? '' : v)
  }
  for (const c of children.flat(Infinity)) if (c != null && c !== false) node.append(c instanceof Node ? c : String(c))
  return node
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
function copyText(text, then) {
  const done = () => { toast(t('common.copied')); then?.() }
  const byHand = () => {
    const box = h('textarea', { style: 'position:fixed;left:-9999px' })
    box.value = text; document.body.append(box); box.select()
    const ok = document.execCommand('copy')
    box.remove()
    ok ? done() : toast(t('common.copy_failed'), 'error')
  }
  navigator.clipboard?.writeText ? navigator.clipboard.writeText(text).then(done, byHand) : byHand()
}
/** Text for an element that only a screen reader needs. */
const quiet = (text) => h('span', { class: 'sr' }, text)
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', { icon, ...extra } = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, icon && svg(icon), text)
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))

// ---------- shared pieces ----------
/** Replaces what is inside one element, so the box being typed in keeps its place. */
const swap = (id, ...nodes) => byId(id)?.replaceChildren(...nodes.flat(Infinity).filter((n) => n != null && n !== false))
const MARKS = { ok: 'circle-check', wait: 'clock', warn: 'triangle-alert', bad: 'circle-alert', run: 'loader-circle', none: null }
const mark = (kind, text) => h('span', { class: 'state ' + kind }, MARKS[kind] && svg(MARKS[kind], 15), text)
const won = (n) => (Math.round(n) < 0 ? '−' : '') + t('common.won', { n: Math.abs(Math.round(n)) })
/** Won has no decimals, so any mark in it only groups: `15,000` and `15.000` are the same. A percent is never grouped. */
const wonOf = (s) => Number(String(s).replace(/(?!^-)\D/g, '')) || 0
const percentOf = (s) => Number(String(s).replace(',', '.').replace(/[^\d.-]/g, '')) || 0
/** How wide a unit is, in letters: `韩元` takes more room than `₩`, and so does `jours`. */
const unitWidth = (unit) => [...unit].reduce((w, c) => w + (c > '\xff' ? 1 : 0.6), 0)
/** A box for a number, with its unit at the end. */
function numberBox(value, set, { unit = 'common.won_unit', label, id, cls = '', ...extra } = {}) {
  const read = unit === 'common.percent' ? percentOf : wonOf
  return h('div', { class: 'won ' + cls, 'data-unit': t(unit), style: `--unit:${unitWidth(t(unit))}` }, h('input', { class: 't', id, inputmode: 'numeric', autocomplete: 'off', 'aria-label': label, value: value == null ? '' : comma(value), ...extra,
    oninput: (e) => set(e.target.value.trim() === '' ? null : read(e.target.value)),
    onblur: (e) => { if (e.target.value.trim()) e.target.value = comma(read(e.target.value)) } }))
}
const textBox = (value, set, { id, label, ...extra } = {}) => h('input', { class: 't', id, 'aria-label': label, autocomplete: 'off', value: value ?? '', oninput: (e) => set(e.target.value), ...extra })
/** `options`: `[value, text]`. */
const pickBox = (value, options, set, { label, ...extra } = {}) => h('select', { class: 't', 'aria-label': label, onchange: (e) => set(e.target.value), ...extra }, options.map(([v, text]) => h('option', { value: v, selected: String(v) === String(value) }, text)))
const field = (label, body, { id, note, extra } = {}) => h('div', { class: 'field' }, h('div', { class: 'row' }, h(id ? 'label' : 'span', { class: 'lab', for: id }, label, note && h('em', {}, note)), extra), body)
/** A list. In a narrow window its rows become cards, where each cell says itself what its column is. */
function listed(table) {
  const names = [...table.tHead.rows[0].cells].map((c) => c.classList.contains('ck') ? '' : c.textContent)
  for (const row of table.tBodies[0].rows) if (row.cells.length === names.length) names.forEach((name, i) => { if (name) row.cells[i].dataset.label = name })
  return table
}
/** Chooses every row at once. Its words are seen where the names of the columns are not. */
const checkAll = (on, set, label, extra) => h('label', { class: 'all' }, checkBox(on, set, label, extra), h('span', {}, label))
const checkBox = (on, set, label, extra = {}) => h('input', { type: 'checkbox', checked: on, 'aria-label': label, onchange: (e) => set(e.target.checked), ...extra })
const notice = (kind, title, body, end) => h('div', { class: 'alert ' + kind, role: kind === 'bad' ? 'alert' : null }, svg(kind === 'bad' ? 'circle-alert' : 'triangle-alert'), h('div', {}, h('strong', {}, title), body && h('p', {}, body)), end && h('span', { class: 'push' }, end))
const foot = (note, ...ends) => h('div', { class: 'foot' }, h('span', { class: 'sub', id: 'foot-note' }, note), h('div', { class: 'acts push' }, ends))
const emptyBox = (title, body, ...ends) => h('div', { class: 'empty' }, h('h3', {}, title), body && h('p', { class: 'sub' }, body), ends.length > 0 && h('div', { class: 'acts' }, ends))
const bigBtn = (text, onclick, { busy, id, disabled } = {}) => h('button', { class: 'btn primary lg', type: 'button', id, disabled: disabled || busy, 'aria-busy': busy ? 'true' : null, onclick }, busy && spin(), text)
/** Buttons that show one part of a list, or one of several screens. */
const segments = (now, list, set) => h('div', { class: 'tabs', role: 'group' }, list.map(([id, text, n]) => h('button', { type: 'button', 'aria-pressed': String(id === now), 'data-k': 'seg-' + id, onclick: () => set(id) }, text, n > 0 && [' ', h('span', { class: 'num' }, comma(n))])))
/** What went wrong at a marketplace, in our words and in its own. */
const whyText = ({ code, words }, market) => [t(`why.${code}.title`, { market }), words && t('why.words', { market, words })].filter(Boolean)
const radios = (name, now, options, set) => h('div', { class: 'radio', role: 'radiogroup' }, options.map(([value, text, tag]) => h('label', {}, h('input', { type: 'radio', name, value, checked: value === now, 'data-k': `${name}-${value}`, onchange: () => set(value) }), h('span', {}, text), tag && h('span', { class: 'tag' }, tag))))
