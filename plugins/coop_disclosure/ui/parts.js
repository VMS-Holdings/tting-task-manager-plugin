// What the screens share: the state, pictures, buttons, dialogs, numbers, dates and the fields that save when they are left.
let S = null
/** The filing that is open: `S.filing`. */
let F = null
/** What only the screen knows. */
const U = { active: true, id: null, tab: 'due', step: 1, open: null, filter: null, kept: new Set(), fresh: new Set(), side: {}, kinds: {}, meeting: null, pick: null, offers: null, loss: {}, drafts: {}, source: null }

// ---------- pictures ----------
// lucide (ISC), and the marks of a state drawn for this plugin
const ICONS = {
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  copy: '<rect width="14" height="14" x="8" y="8" rx="2"/><path d="M4 16c-1.1 0-2-.9-2-2V4c0-1.1.9-2 2-2h10c1.1 0 2 .9 2 2"/>',
  arrow: '<path d="M5 12h14"/><path d="m12 5 7 7-7 7"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  undo: '<path d="M9 14 4 9l5-5"/><path d="M4 9h10.5a5.5 5.5 0 0 1 0 11H11"/>',
  lock: '<rect width="18" height="11" x="3" y="11" rx="2"/><path d="M7 11V7a5 5 0 0 1 10 0v4"/>',
  file: '<path d="M15 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V7Z"/><path d="M14 2v4a2 2 0 0 0 2 2h4"/>',
  pencil: '<path d="M4 20h4L19 9l-4-4L4 16z"/><path d="m13 7 4 4"/>',
  spark: '<path d="m12 3 1.9 5.8a2 2 0 0 0 1.3 1.3L21 12l-5.8 1.9a2 2 0 0 0-1.3 1.3L12 21l-1.9-5.8a2 2 0 0 0-1.3-1.3L3 12l5.8-1.9a2 2 0 0 0 1.3-1.3z"/>',
  trash: '<path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>',
  pin: '<path d="M12 17v5"/><path d="M9 10.8a2 2 0 0 1-1.1 1.7l-1.8 1A2 2 0 0 0 5 15.2V16a1 1 0 0 0 1 1h12a1 1 0 0 0 1-1v-.8a2 2 0 0 0-1.1-1.7l-1.8-1A2 2 0 0 1 15 10.8V7a1 1 0 0 1 1-1 2 2 0 0 0 0-4H8a2 2 0 0 0 0 4 1 1 0 0 1 1 1z"/>',
  same: '<path d="M7 12h10"/><circle cx="4" cy="12" r="2.6" fill="currentColor"/><circle cx="20" cy="12" r="2.6" fill="currentColor"/>',
  diff: '<path d="M2 12h6M16 12h6M8 7v10M16 7v10"/>',
  ask: '<circle cx="12" cy="12" r="9"/><path d="M9.3 9.4a2.8 2.8 0 0 1 5.4.9c0 1.8-2.7 2.3-2.7 3.9"/><path d="M12 17.3v.1"/>',
  empty: '<rect x="4" y="4" width="16" height="16" rx="1.5" stroke-dasharray="3.6 3.2"/>',
  follow: '<path d="M5 4v8a3 3 0 0 0 3 3h11"/><path d="m15 11 4 4-4 4"/>',
  one: '<circle cx="12" cy="12" r="3.4"/><path d="M2 12h6"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.9" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })

// ---------- buttons ----------
/** Shows that it works for as long as `press` takes, and does not take a second press meanwhile. */
const pressed = (press) => (e) => {
  const el = e.currentTarget
  if (el.getAttribute('aria-busy') === 'true') return
  const r = press(e)
  if (typeof r?.then !== 'function') return
  el.setAttribute('aria-busy', 'true')
  r.finally(() => el.removeAttribute('aria-busy'))
}
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: `btn ${cls}`, type: 'button', onclick: pressed(onclick), ...extra }, text)
/** A button that is only a picture always has its name in `label`. */
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick: pressed(onclick), ...extra }, svg(icon))
const goBtn = (text, at, cls = 'link', extra = {}) => btn([text, svg('arrow', 13)], () => goTo(at), cls, extra)
const tag = (text, cls = '', extra = {}) => h('span', { class: `tag ${cls}`, ...extra }, text)

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act: todo = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => { clearTimeout(sayTimer); put('say') }
  put('say', h('div', { class: `said${error ? ' error' : ''}` }, h('span', {}, text), todo && btn(todo[0], () => { close(); return todo[1]() }, 'small', { id: 'say-act' })))
  // An open dialog lies over the page, and the line has to be seen above it.
  const box = byId('say'), top = [...document.querySelectorAll('dialog[open]')].at(-1) ?? document.body
  if (box.parentElement !== top) top.append(box)
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
/** What was removed comes back within ten seconds. */
const sayUndo = (text, id, removed) => say(text, { ms: 10000, act: [t('ui.undo'), () => act('undo', () => call('restore', { id, removed }))] })

// ---------- numbers and dates ----------
const amount = (n) => (n < 0 ? `−${comma(-n)}` : comma(n))
/** What was typed as a whole number: `{ n }`, `{ n: null }` for nothing, or `{ error }`. A minus, a triangle and brackets are a loss. */
function readNumber(text) {
  let s = text.normalize('NFKC').replace(/[\s,]/g, '')
  // Spanish and Portuguese group the digits with a point.
  if (comma(1000000).includes('.')) s = s.replace(/\.(?=\d{3}(\D|$))/g, '')
  s = s.replaceAll(t('ui.won'), '').replaceAll(t('ui.people_unit'), '')
  if (!s) return { n: null }
  let minus = false
  if (/^\(.*\)$/.test(s)) { minus = true; s = s.slice(1, -1) }
  if (/^[-−–△▲]/.test(s)) { minus = true; s = s.slice(1) }
  if (!/^\d+$/.test(s)) return { error: t('error.number') }
  if (s.length > 16 || Number(s) > 1e15) return { error: t('error.too_big') }
  return { n: minus && Number(s) ? -Number(s) : Number(s) }
}
const dayOf = (iso) => { const [y, m, d] = iso.split('-').map(Number); return new Date(y, m - 1, d) }
const isoOf = (d) => `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}`
const dated = (iso) => (iso ? new Intl.DateTimeFormat(lang, { dateStyle: 'medium' }).format(dayOf(iso)) : '')
const shortDate = (iso) => new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric' }).format(dayOf(iso))
const weekday = (iso) => new Intl.DateTimeFormat(lang, { weekday: 'long' }).format(dayOf(iso))
const daysTo = (from, to) => Math.round((dayOf(to) - dayOf(from)) / 86400000)

// ---------- names ----------
const bizOf = (key) => { const id = key.split('.')[1]; for (const table of F.tables) for (const row of table.rows) if (String(row.id) === id) return { table, row }; return null }
/** What a row of the two service types is called: it has no name of its own. */
const bizName = (row, type) => (['service', 'jobs'].includes(type) ? t(row.main ? 'row.vulnerable' : 'row.others') : row.name || t('item.unnamed'))
function itemName(key) {
  if (!key.startsWith('biz.')) return t(`item.${key}`)
  const biz = bizOf(key)
  if (!biz) return t('item.unnamed')
  return t(`item.${key.endsWith('.plan') ? 'plan' : 'done'}_${biz.table.money ? 'cost' : 'amount'}`, { name: bizName(biz.row, biz.table.type) })
}
const postName = (post) => t(post === 'chair' && F.kind.endsWith('_union') ? 'post.chair_union' : `post.${post}`)
const isGeneral = () => F.kind === 'general' || F.kind === 'general_union'
/** `key` as the server writes it for what a filing still needs. */
function needName({ what, key }) {
  if (what === 'item') return itemName(key)
  if (what === 'text') return t(`text.${key}`)
  if (what === 'officers') return t('ui.items.officers')
  if (what === 'staff') return t('ui.items.staff')
  if (what === 'meeting') return t(`ui.meeting.${String(key).startsWith('plan') ? 'plan_ok' : String(key).startsWith('closing') ? 'closing_ok' : 'any'}`)
  return t('ui.due.write')
}
const sourceOf = (x) => [x?.doc, x?.spot].filter(Boolean).join(' · ')

// ---------- copying ----------
async function copyText(text, name) {
  let done = false
  // The frame of the app may not have the clipboard. The old way works there within a press.
  const box = h('textarea', { class: 'away', 'aria-hidden': 'true', tabindex: '-1' })
  const from = document.activeElement
  box.value = text
  ;(document.querySelector('dialog[open]') ?? document.body).append(box)
  box.select()
  try { done = document.execCommand('copy') } catch { /* the other way */ }
  box.remove()
  from?.focus?.({ preventScroll: true })
  if (!done) try { await navigator.clipboard.writeText(text); done = true } catch (e) { console.warn(e) }
  if (done) say(name ? t('ui.copied_what', { what: name }) : t('ui.copied'))
  else say(t('ui.copy_failed'), { error: true })
}
const copyBtn = (text, name) => icoBtn('copy', t('ui.copy_what', { what: name }), () => copyText(text, name))

// ---------- dialogs ----------
/** A window over the page. `guard` answers whether it may be closed. The focus goes back to what opened it. */
function modal(id, { title, wide = false, guard = () => true, onclose = () => {} }) {
  byId(id)?.remove()
  const from = document.activeElement && document.activeElement !== document.body ? again(document.activeElement) : () => null
  const body = h('div', { class: 'sheet-body', id: `${id}-body` }), foot = h('footer', { class: 'sheet-foot', id: `${id}-foot` })
  const el = h('dialog', { id, class: wide ? 'sheet wide' : 'sheet', 'aria-labelledby': `${id}-title` })
  const shut = () => { if (byId('say').parentElement === el) document.body.append(byId('say')); el.close(); el.remove(); onclose(); from()?.focus?.({ preventScroll: true }) }
  const leave = async () => { if (await guard()) shut() }
  el.append(h('header', { class: 'sheet-head' }, h('h2', { id: `${id}-title` }, title), icoBtn('x', t('ui.close'), leave, { id: `${id}-close` })), body, foot)
  el.addEventListener('cancel', (e) => { e.preventDefault(); leave() })
  document.body.append(el)
  el.showModal()
  return { el, body, foot, close: shut, leave }
}
/** Two answers, and closing is the first of them. */
const choose = (title, lines, [no, yes]) => new Promise((resolve) => {
  const m = modal('choice', { title, onclose: () => resolve(answer) })
  let answer = false
  m.body.append(...lines)
  m.foot.append(h('span', { class: 'gap' }), btn(no, () => m.close()), btn(yes, () => { answer = true; m.close() }, 'fill', { id: 'choice-yes' }))
})

// ---------- saving ----------
/**
 * Sends one change. When the same thing was changed meanwhile, the person chooses which one stays; when it was removed, whether it
 * is made again. `args(ver, anew)` builds what is sent. `ver` 0 says that nothing was there.
 */
async function store(method, args, { ver = null, mine = '', now = (x) => x.value } = {}) {
  const r = await call(method, args(ver, false))
  if (r?.conflict) {
    const shown = now(r.conflict)
    const use = await choose(t('ui.conflict.title', { now: shown === '' ? t('ui.empty_value') : shown }), [mine !== '' && h('p', { class: 'mine' }, h('span', { class: 'sub' }, t('ui.conflict.mine')), h('b', {}, mine))].filter(Boolean), [t('ui.conflict.keep'), t('ui.conflict.replace')])
    return use ? store(method, args, { ver: r.conflict.ver ?? null, mine, now }) : r
  }
  if (r?.gone) {
    const anew = await choose(t('ui.conflict.gone'), [mine !== '' && h('p', { class: 'mine' }, h('b', {}, mine))].filter(Boolean), [t('ui.close'), t('ui.conflict.again')])
    return anew ? call(method, args(null, true)) : r
  }
  return r
}

/** Text that could not be saved, by field: it stays with its reason until it is put right. */
const KEEP = new Map()
/** The number of the change a field was at when the person began to type, by field. */
const BASE = new Map()
/** Where a save of our own has taken a field or its row, for the moment until it is drawn again: `scope|from` to the number after it. */
const LAST = new Map()
let drawing = false
const latest = (scope, ver) => { let v = ver; while (LAST.has(`${scope}|${v}`)) v = LAST.get(`${scope}|${v}`); return v }
const saved = (scope, from, to) => { if (to != null && from != null && to !== from) LAST.set(`${scope}|${from}`, to) }
/** What was removed starts over: the numbers of its saves come again. */
const forget = (scope) => { for (const k of LAST.keys()) if (k.startsWith(`${scope}|`)) LAST.delete(k) }
const verOf = (r) => r?.ver ?? (r?.vers ? Object.values(r.vers)[0] : null)

/**
 * A field that saves when it is left. `save(value, ver)` gets a number for `kind: 'number'`, otherwise the text. With `area` it is
 * several lines high and counts its letters up to `max`. Fields of one row share its number and name it in `scope`.
 */
function field({ id, value, ver = null, label, save, kind = 'text', area = 0, max = 200, cls = '', ph = null, need = false, count = false, scope = id }) {
  const number = kind === 'number'
  const shown = value == null ? '' : number ? amount(value) : String(value)
  const kept = KEEP.get(id)
  const why = h('span', { class: 'bad', id: `${id}-why`, role: 'alert' }, kept?.error)
  const left = area && count ? h('span', { class: 'count num' }, `${comma(shown.length)} / ${comma(max)}`) : null
  const commit = () => {
    if (drawing || !el.isConnected) return
    const typed = el.value
    if (typed === el.dataset.was && !KEEP.has(id)) return
    const read = number ? readNumber(typed) : { n: typed.trim() }
    if (read.error) { KEEP.set(id, { text: typed, error: read.error }); why.textContent = read.error; el.setAttribute('aria-invalid', 'true'); return }
    if (number && read.n === value) { KEEP.delete(id); why.textContent = ''; el.value = shown; return }
    const from = BASE.has(id) ? BASE.get(id) : ver
    BASE.delete(id)
    act(`field ${id} ${typed}`, async () => {
      const at = latest(scope, from)
      try {
        const r = await save(read.n, at)
        KEEP.delete(id)
        saved(scope, at, verOf(r))
      } catch (e) { KEEP.set(id, { text: typed, error: errorText(e) }) }
    })
  }
  const props = {
    id, 'aria-label': label, 'aria-required': need || null, 'aria-invalid': kept ? 'true' : null, 'aria-describedby': kept ? `${id}-why` : null, maxlength: number ? 24 : max, placeholder: ph,
    oninput: () => { if (!BASE.has(id)) BASE.set(id, ver); if (left) left.textContent = `${comma(el.value.length)} / ${comma(max)}` },
    onblur: commit,
    onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && !area) el.blur() },
  }
  const el = area ? h('textarea', { ...props, class: `field ${cls}`, rows: area }) : h('input', { ...props, class: `field ${number ? 'num right' : ''} ${cls}`, type: number ? 'text' : kind, inputmode: number ? 'text' : null, autocomplete: 'off' })
  el.value = kept?.text ?? shown
  el.dataset.was = shown
  return h('span', { class: 'fieldbox' }, el, left, why)
}
/** One of a few, saved at once. */
const select = ({ id, value, label, options, onchange, cls = '', extra = {} }) => {
  const el = h('select', { id, class: `field ${cls}`, 'aria-label': label, onchange: () => { onchange(el.value); TYPED.saved(el) }, ...extra }, options.map(([v, text]) => h('option', { value: v }, text)))
  el.value = value ?? ''
  return el
}
/** A box whose name stands elsewhere, in a target big enough to hit. */
const bareBox = (props) => h('label', { class: 'box' }, h('input', { type: 'checkbox', ...props }))
const check = (id, text, on, onchange, extra = {}) => h('label', { class: 'tick' }, h('input', { type: 'checkbox', id, checked: on, onchange: (e) => onchange(e.target.checked), ...extra }), h('span', {}, text))
/** Several texts side by side, one of them chosen. */
const segments = (label, options, value, pick) => h('div', { class: 'segments', role: 'group', 'aria-label': label }, options.map(([v, text, extra]) => h('button', { type: 'button', 'aria-pressed': v === value, onclick: () => pick(v), ...extra }, text)))

/** Amounts a person writes as a profit or as a loss. */
const EITHER = new Set(['gross', 'operating', 'pretax', 'net', 'carried', 'retained'])
/** A number of one source. Empty removes it, and that can be taken back. */
function valueField(key, side, extra = {}) {
  const it = F.items[key], now = it?.sides[side], id = `v-${key}-${side}`.replaceAll('.', '_')
  const own = now && now.ver != null ? now : null
  const either = EITHER.has(key)
  const loss = () => U.loss[id] ?? (own ? own.value < 0 : false)
  const input = field({
    id, kind: 'number', value: own ? (either ? Math.abs(own.value) : own.value) : null, ver: own?.ver ?? 0, label: `${itemName(key)}, ${t(`side.${side}`)}`, scope: `${key}/${side}`, ...extra,
    save: async (n, ver) => {
      const r = await putValue(key, side, either && loss() && n > 0 ? -n : n, ver, own)
      delete U.loss[id]
      return r
    },
  })
  if (!either) return input
  return h('span', { class: 'either' }, select({
    id: `${id}-sign`, value: loss() ? 'loss' : 'profit', label: t('ui.items.sign', { what: itemName(key) }), options: [['profit', t('sheet.profit')], ['loss', t('sheet.loss')]],
    onchange: (v) => {
      U.loss[id] = v === 'loss'
      if (own && own.value !== 0 && own.value < 0 !== U.loss[id]) act(`sign ${id}`, async () => { await putValue(key, side, -own.value, own.ver, own); delete U.loss[id] })
    },
  }), input)
}
/** Where in the paper a value stands: the name of the paper and the place in it. */
const sourceField = (key, side, part) => {
  const own = F.items[key].sides[side]
  return field({
    id: `${part}-${key}-${side}`.replaceAll('.', '_'), value: own[part], ver: own.ver, scope: `${key}/${side}`, max: 80, ph: t(`ui.compare.${part}`), label: `${itemName(key)}, ${t(`side.${side}`)}, ${t(`ui.compare.${part}`)}`,
    save: (text, ver) => { const now = F.items[key].sides[side]; return store('value.put', (v) => ({ id: F.id, rows: [{ item: key, side, value: now.value, unit: now.unit, doc: now.doc, spot: now.spot, around: now.around, by: now.by, [part]: text, ver: v }] }), { ver, mine: text, now: (x) => amount(x.value) }) },
  })
}
async function putValue(key, side, n, ver, own) {
  const id = F.id
  if (n === null) {
    if (!own) return {}
    const r = await store('value.clear', (v) => ({ id, item: key, side, ver: v }), { ver, now: (x) => amount(x.value) })
    if (r?.removed) forget(`${key}/${side}`)
    if (r?.removed) sayUndo(t('ui.value_cleared', { what: itemName(key) }), id, r.removed)
    return r
  }
  // A number typed over one that was read is the person's own: the place in the paper stays, what stood around it does not.
  return store('value.put', (v) => ({ id, rows: [{ item: key, side, value: n, unit: 1, doc: own?.doc || t('doc.typed'), spot: own?.spot ?? '', by: 'person', ver: v }] }), { ver, mine: amount(n), now: (x) => amount(x.value) })
}
