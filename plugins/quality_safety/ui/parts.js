// Buttons, fields, windows and pickers that every screen here uses.
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name] ?? ''}</svg>`
  return span
}
function picture(name) {
  const span = h('span', { 'aria-hidden': 'true' })
  span.innerHTML = PICTURES[name] ?? ''
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** `extra.icon` puts a picture before the words. */
function btn(text, onclick, cls = '', { icon, ...extra } = {}) {
  return h('button', { class: `btn ${cls}`, type: 'button', onclick, ...extra }, icon && svg(icon), text)
}
/** A button that is only a picture always has its name in `label`. */
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon, 17))
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const pill = (text, tone = '', icon = null) => h('span', { class: `pill ${tone}` }, icon && svg(icon, 12), text)
const strip = (tone, icon, text, ...more) => h('div', { class: `strip ${tone}` }, icon && svg(icon, 18), h('span', { class: 'gap' }, text), more)
const gap = () => h('span', { class: 'gap' })
const sub = (...c) => h('span', { class: 'sub' }, c)
const has = (key) => typeof raw(key) === 'string'

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it: `act: [words, what]`. */
function say(text, { error = false, act = null, ms = act ? 7000 : 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: `said-now${error ? ' error' : ''}` }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() })))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
/** Why something cannot be done: the `blocked` of an answer, in words. */
const whyText = (b) => t(b.why, Object.fromEntries(Object.entries(b.vars ?? {}).map(([k, v]) => [k, typeof v === 'string' && has(v) ? t(v) : v])))

// ---------- words for values ----------
const STATUS = { risk: { open: 'risk_open' }, permit: { closed: 'permit_closed' }, job: { done: 'finished' }, meeting: { draft: 'meeting_draft' }, control: { stopped: 'control_stopped' } }
const TONES = { open: 'run', approval: 'warn', done: 'good', stopped: 'risk', working: 'run', asked: 'warn', paused: 'risk', expired: 'risk', returned: 'warn', doing: 'run', active: 'good' }
const statusText = (kind, status) => t(`status.${STATUS[kind]?.[status] ?? status}`)
const statusPill = (kind, status) => pill(statusText(kind, status), kind === 'risk' && status === 'open' ? '' : TONES[status] ?? '')
const verdictPill = (v) => v && pill(t(`verdict.${v}`), { in: 'good', out: 'warn', critical: 'risk' }[v])
const healthPill = (v) => pill(t(`health.${v}`), { good: 'good', watch: 'warn', failed: 'risk' }[v] ?? '')
const priorityPill = (v) => v && v !== 'none' ? pill(t(`priority.${v}`), { high: 'risk', medium: 'warn' }[v] ?? '') : null
/** `20 매우 높음` */
const levelPill = (r) => r?.level ? pill(`${r.score} ${t(`level.${r.level}`)}`, `lv${r.level}`) : pill(t('level.0'))
const personName = (w) => w?.name || t('common.none')
const avatar = (name) => h('span', { class: 'who', 'aria-hidden': 'true' }, [...(name || '?')][0])
const whoText = (who) => who === '@ai' ? t('common.ai_helper') : who || t('common.me')
/** Names of the levels of likelihood and severity: the person's own, else the usual ones. */
const scaleName = (which, n) => S.levels?.[which]?.[n - 1] || t(`${which}.${n}`)
const score = (s) => s.pct == null ? t('level.0') : `${dec(s.got)} / ${dec(s.max)} (${percent(s.pct)})`
const percent = (n) => n == null ? '–' : `${dec(n)}%`
const dec = (n) => new Intl.NumberFormat(lang, { maximumFractionDigits: 6 }).format(n)
/** A number for a field: nothing is grouped or rounded, so that reading it again gives the same number. */
const numberText = (n) => n == null ? '' : new Intl.NumberFormat(lang, { maximumFractionDigits: 20, useGrouping: false }).format(n)

// ---------- time ----------
const asDate = (v) => typeof v === 'number' ? new Date(v) : new Date(v.length === 10 ? `${v}T00:00` : v)
const pad = (n) => String(n).padStart(2, '0')
/** `YYYY-MM-DD` of this computer. */
const dayOf = (v) => { const d = asDate(v); return `${d.getFullYear()}-${pad(d.getMonth() + 1)}-${pad(d.getDate())}` }
/** What a `datetime-local` field holds. */
const typedOf = (ms) => { const d = asDate(ms); return `${dayOf(ms)}T${pad(d.getHours())}:${pad(d.getMinutes())}` }
const sameYear = (d) => d.getFullYear() === asDate(S.today).getFullYear()
const day = (v) => { if (!v) return t('common.date_none'); const d = asDate(v); return new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', ...(sameYear(d) ? {} : { year: 'numeric' }) }).format(d) }
const clock = (v) => new Intl.DateTimeFormat(lang, { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(asDate(v))
const when = (v) => v ? `${day(v)} ${clock(v)}` : ''
const daysUntil = (v) => Math.round((asDate(dayOf(v)) - asDate(S.today)) / 864e5)
/** `3시간 20분` */
function span(ms) {
  const all = Math.max(0, Math.ceil(ms / 60000)); const hours = Math.floor(all / 60); const m = all % 60
  return !hours ? t('common.minutes', { m }) : m ? t('common.hours_minutes', { h: hours, m }) : t('common.hours', { h: hours })
}

// ---------- fields ----------
let fieldSeq = 0
/** A name over a field. `must` marks it and says so to a reader. */
function field(label, input, { must = false, all = false, hint = null, error = null } = {}) {
  const target = input.matches?.('input, select, textarea') ? input : input.querySelector?.('input, select, textarea')
  if (target) { target.id ||= `f${++fieldSeq}`; if (must) target.setAttribute('aria-required', 'true') }
  return h('div', { class: `field${all ? ' all' : ''}` }, h(target ? 'label' : 'span', target ? { for: target.id, class: must ? 'must' : null } : { class: must ? 'must' : null }, label), input, hint && h('p', { class: 'hint' }, hint), error && h('p', { class: 'badline' }, error))
}
/** `options`: `[[value, words]]`. */
const select = (value, options, onchange, extra = {}) => h('select', { onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, words]) => h('option', { value: v, selected: String(v) === String(value ?? '') }, words)))
/** A round filter: the first choice is its name and means everything. */
const filter = (name, value, options, onchange, extra = {}) => select(value, [['', name], ...options], onchange, { class: `filter${value ? ' on' : ''}`, 'aria-label': name, ...extra })
/** Buttons of which one is chosen. `options`: `[[value, words, {icon, id}]]`. */
const seg = (value, options, onpick, label) => h('div', { class: 'seg', role: 'group', 'aria-label': label }, options.map(([v, words, { icon, ...extra } = {}]) => h('button', { type: 'button', 'aria-pressed': v === value, onclick: () => onpick(v), ...extra }, icon && svg(icon, 15), words)))
const tabs = (value, options, onpick) => h('div', { class: 'tabs', role: 'tablist' }, options.map(([v, words, extra = {}]) => h('button', { type: 'button', role: 'tab', 'aria-selected': v === value, onclick: () => onpick(v), ...extra }, words)))
const checkbox = (label, checked, onchange, extra = {}) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked, onchange: (e) => onchange(e.target.checked), ...extra }), h('span', {}, label))
/** Searches a moment after the last letter. */
function searchBox(value, onsearch, label, id) {
  let timer
  return h('span', { class: 'search' }, svg('search'), h('input', { id, type: 'search', value: value ?? '', placeholder: label, 'aria-label': label, oninput: (e) => { clearTimeout(timer); timer = setTimeout(() => onsearch(e.target.value), 250) } }))
}
/** A number as this language writes it, grouped or not, or null. The comma is a point only where the language uses it so. */
function readNumber(text) {
  const mark = (type) => new Intl.NumberFormat(lang).formatToParts(1234567.5).find((p) => p.type === type)?.value ?? ''
  const point = mark('decimal'); const between = mark('group').trim()
  const s = String(text).trim().replace(/[\s\u00a0\u202f]/g, '')
  const grouped = between && new RegExp(`^[-+]?[1-9]\\d{0,2}(\\${between}\\d{3})+(\\${point}\\d*)?$`).test(s)
  const plain = (grouped ? s.replaceAll(between, '') : s).replace(point, '.')
  return /^[-+]?(\d+\.?\d*|\.\d+)$/.test(plain) ? Number(plain) : null
}

/** While a button of the mouse is down nothing is drawn over it, or the press would be lost. */
let pressing = null
addEventListener('pointerdown', () => { let up; pressing = new Promise((r) => { up = r }); const end = () => { removeEventListener('pointerup', end, true); removeEventListener('pointercancel', end, true); setTimeout(() => { pressing = null; up() }, 30) }; addEventListener('pointerup', end, true); addEventListener('pointercancel', end, true) }, true)
/**
 * A text field that suggests. `find(q)` gives `[{ words, sub, value, from }]`, at once or later; `onpick(value, words, left)`.
 * `free(text)` makes a value of what was typed without choosing: on Enter, and with `left` true when the field is left.
 */
function suggestBox({ value = '', find, onpick, oninput = () => {}, placeholder = '', label = placeholder, id = null, clear = false, free = null }) {
  const box = h('div', { class: 'pickbox' })
  let list = null; let rows = []; let on = -1; let turn = 0
  const close = () => { list?.remove(); list = null; on = -1; input.setAttribute('aria-expanded', 'false') }
  const pick = (r) => { input.value = clear ? '' : r.words; close(); onpick(r.value, r.words) }
  const take = (left) => { const text = input.value.trim(); if (!free || !text) return false; turn++; input.value = clear ? '' : text; close(); onpick(free(text), text, left); return true }
  const show = async () => {
    const mine = ++turn
    let from = null
    const got = await find(input.value.trim())
    if (mine !== turn || document.activeElement !== input) return
    rows = got
    list?.remove()
    if (!rows.length) return close()
    list = h('div', { class: 'suggest', role: 'listbox' }, rows.flatMap((r, n) => [r.from && r.from !== from && h('div', { class: 'from' }, from = r.from), h('button', { type: 'button', role: 'option', tabindex: -1, 'aria-selected': n === on, onmousedown: (e) => e.preventDefault(), onclick: () => pick(r) }, h('span', { class: 'gap' }, r.words), r.sub && sub(r.sub))]))
    box.append(list)
    input.setAttribute('aria-expanded', 'true')
  }
  const move = (d) => { if (!rows.length || !list) return; on = (on + d + rows.length) % rows.length; [...list.querySelectorAll('button')].forEach((b, n) => { b.setAttribute('aria-selected', n === on); if (n === on) b.scrollIntoView({ block: 'nearest' }) }) }
  const input = h('input', { type: 'text', value, id, placeholder, 'aria-label': label, role: 'combobox', 'aria-expanded': 'false', autocomplete: 'off', maxlength: 200,
    onfocus: show, onchange: () => take(true), oninput: (e) => { on = -1; oninput(e.target.value); show() }, onblur: () => setTimeout(close, 120),
    onkeydown: (e) => {
      if (e.isComposing) return
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); move(e.key === 'ArrowDown' ? 1 : -1) }
      else if (e.key === 'Enter' && list && on >= 0) { e.preventDefault(); pick(rows[on]) }
      else if (e.key === 'Enter' && take(false)) e.preventDefault()
      else if (e.key === 'Escape' && list) { e.stopPropagation(); close() }
    } })
  box.append(input)
  box.again = () => { input.focus(); show() }
  return box
}
const like = (text, q) => text.toLowerCase().includes(q.toLowerCase())
/** One of the texts used before, such as places, or a new one. */
const textBox = (value, used, onchange, { id = null, label = '', placeholder = '' } = {}) => suggestBox({ value: value ?? '', id, label, placeholder, oninput: onchange, onpick: onchange, find: (q) => (used ?? []).filter((x) => like(x, q) && x !== q).slice(0, 8).map((x) => ({ words: x, value: x })) })
/** Finds a person: known ones, a new name, and the ones the employee plugin has. */
async function findPeople(q) {
  const known = S.people.filter((p) => !p.hidden && like(`${p.name} ${p.dept ?? ''}`, q))
  const rows = known.slice(0, 8).map((p) => ({ words: p.name, sub: p.dept, value: { id: p.id, name: p.name } }))
  if (q && !known.some((p) => p.name === q)) rows.push({ words: t('common.person_new', { name: q }), value: { name: q } })
  const staff = await call('staff', { q }).catch(() => ({ rows: [] }))
  const from = staff.at ? `${t('common.from_hr')} · ${t('common.as_of', { date: day(staff.at) })}` : t('common.from_hr')
  return [...rows, ...staff.rows.filter((p) => !S.people.some((k) => k.from?.id === p.from.id && k.from?.plugin === p.from.plugin)).slice(0, 8).map((p) => ({ words: p.name, sub: p.dept, value: p, from }))]
}
/** The person with this name, or a new one. */
const named = (name) => { const known = S.people.find((p) => p.name === name); return known ? { id: known.id, name } : { name } }
/** Chooses one person. `onpick` gets `{id, name}`, `{name}` for a new one, or null when the field is emptied. */
const personBox = (who, onpick, { id = null, label = '' } = {}) => {
  let now = who
  const box = suggestBox({ value: who?.name ?? '', id, label, find: async (q) => (await findPeople(q === now?.name ? '' : q)), onpick: (v) => { now = v; box.querySelector('input').value = v.name; onpick(v) }, oninput: (text) => { if (!text.trim()) { now = null; onpick(null) } } })
  // A name that was typed and left is a new person: nothing the person wrote is dropped.
  box.querySelector('input').addEventListener('change', (e) => { const name = e.target.value.trim(); if (name && name !== now?.name) { now = named(name); onpick(now) } })
  return box
}
/** Chosen things as chips over a field that takes more, chosen or typed. `items` is changed in place. */
function chipsBox(items, onchange, { label, placeholder = label, words, same, find, free }) {
  const chips = h('div', { class: 'bar', style: 'gap:6px' })
  const draw = () => {
    chips.hidden = !items.length
    chips.replaceChildren(...items.map((x, n) => h('span', { class: 'pill' }, words(x), h('button', { type: 'button', class: 'link', 'aria-label': `${t('common.remove')}: ${words(x)}`, onclick: () => { items.splice(n, 1); draw(); onchange(items) } }, svg('x', 12)))))
  }
  const add = async (v, _, left) => {
    const fresh = !items.some((x) => same(x, v))
    if (fresh) items.push(v)
    if (!left) { draw(); input.again() }
    if (fresh) onchange(items)
    // The typed one counts at once, but a chip that moves the button being pressed would lose that press.
    if (left) { await pressing; draw() }
  }
  const input = suggestBox({ label, placeholder, clear: true, find, free, onpick: add })
  draw()
  return h('div', { class: 'stack', style: 'gap:6px' }, chips, input)
}
/** Several people as chips. `people` is changed in place. */
const crewBox = (people, onchange, { label = '' } = {}) => chipsBox(people, onchange, { label, words: (p) => p.name, free: named,
  same: (a, b) => a.name === b.name && (a.id == null || b.id == null || a.id === b.id),
  find: async (q) => (await findPeople(q)).filter((r) => !people.some((p) => p.name === r.value.name && p.id === r.value.id)) })

// ---------- windows ----------
const OPEN = { modal: null, panel: null, menu: null }
/**
 * A window over the page. `body` is drawn once; `draw(…nodes)` puts new nodes in it. `foot` are its buttons.
 * `dirty()` true asks before it closes. `over` keeps the window that is open and comes back to it. Gives back `{ close, draw, foot }`.
 */
function modal({ title, body, foot = [], size = '', dirty = () => false, over = false, onclose = () => {} }) {
  closeMenu()
  const under = over ? OPEN.modal : null; const scrolled = under?.box.querySelector('.in').scrollTop
  let asking = false
  const before = document.activeElement
  const inside = h('div', { class: 'in' }, body)
  const footer = h('footer', {}, foot)
  const close = async (sure = false) => {
    if (OPEN.modal !== me) return true
    if (sure !== true) {
      if (asking) return false
      // A field hands over what was typed when it is left.
      const field = document.activeElement
      if (box.contains(field) && field.matches('input, textarea')) field.blur()
      if (dirty()) {
        asking = true
        const go = await confirmAsk(t('common.unsaved'), t('common.unsaved_body'), t('common.discard'), true)
        asking = false
        if (OPEN.modal !== me) return true
        if (!go) { if (field.isConnected) field.focus({ preventScroll: true }); return false }
      }
    }
    OPEN.modal = under; put('over', under?.node); if (under) under.box.querySelector('.in').scrollTop = scrolled
    before?.isConnected && before.focus?.(); onclose(); return true
  }
  const box = h('div', { class: `box ${size}`, role: 'dialog', 'aria-modal': 'true', 'aria-label': title, tabindex: -1 },
    h('header', {}, h('h1', {}, title), gap(), icoBtn('x', t('common.close'), () => close(), { id: 'modal-close' })), inside, footer)
  const me = { close, draw: (...n) => inside.replaceChildren(...n.flat(Infinity).filter((x) => x != null && x !== false)), foot: (...n) => { footer.replaceChildren(...n.flat(Infinity).filter((x) => x != null && x !== false)); footer.hidden = !footer.childNodes.length }, box }
  footer.hidden = !footer.childNodes.length
  OPEN.modal = me
  me.node = h('div', { id: 'modal', onmousedown: (e) => { if (e.target.id === 'modal') close() } }, box)
  put('over', me.node)
  ;(inside.querySelector('input, select, textarea, button') ?? box).focus({ preventScroll: true })
  return me
}
/** A list of things to do next to a button. `items`: `[words, what, { icon, danger, disabled }]`, or null to leave one out. */
function menu(anchor, items) {
  closeMenu()
  const box = h('div', { class: 'menu', role: 'menu' }, items.filter(Boolean).map(([words, what, { icon, danger, ...extra } = {}]) => h('button', { type: 'button', role: 'menuitem', class: danger ? 'danger' : null, onclick: () => { closeMenu(); what() }, ...extra }, icon && svg(icon), words)))
  document.body.append(box)
  const a = anchor.getBoundingClientRect(); const b = box.getBoundingClientRect()
  box.style.left = `${Math.max(8, Math.min(a.right - b.width, innerWidth - b.width - 8))}px`
  box.style.top = `${a.bottom + b.height + 8 > innerHeight ? Math.max(8, a.top - b.height - 4) : a.bottom + 4}px`
  OPEN.menu = { box, anchor }
  box.querySelector('button')?.focus()
  box.addEventListener('keydown', (e) => {
    const all = [...box.querySelectorAll('button:not(:disabled)')]; const at = all.indexOf(document.activeElement)
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); all[(at + (e.key === 'ArrowDown' ? 1 : -1) + all.length) % all.length]?.focus() }
  })
}
function closeMenu() { if (OPEN.menu) { OPEN.menu.box.remove(); OPEN.menu = null } }
const moreBtn = (items, extra = {}) => { const b = icoBtn('ellipsis', t('common.more'), (e) => { e.stopPropagation(); menu(b, items()) }, extra); return b }
addEventListener('mousedown', (e) => { if (OPEN.menu && !OPEN.menu.box.contains(e.target)) closeMenu() })
addEventListener('keydown', (e) => {
  if (e.key === 'Tab' && OPEN.modal) {
    const all = [...OPEN.modal.box.querySelectorAll('button, input, select, textarea, [tabindex="0"]')].filter((x) => !x.disabled && x.offsetParent)
    const first = all[0]; const last = all.at(-1)
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last?.focus() } else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first?.focus() }
  }
  if (e.key !== 'Escape' || e.isComposing) return
  if (OPEN.menu) { const a = OPEN.menu.anchor; closeMenu(); a.focus() } else if (OPEN.modal) OPEN.modal.close(); else if (OPEN.panel) OPEN.panel.close()
})

// ---------- pictures and signatures ----------
const FILES = new Map()
/** The address of a kept picture, asked for once. */
const fileUrl = (id) => { if (!FILES.has(id)) FILES.set(id, call('file.get', { id, small: true }).then((r) => r.url).catch(() => { FILES.delete(id); return '' })); return FILES.get(id) }
/** A small picture that opens large. */
function photo(id, { onremove = null } = {}) {
  const b = h('button', { class: 'photo', type: 'button', 'aria-label': t('common.photo'), onclick: async () => { const img = h('img', { src: await fileUrl(id), alt: t('common.photo'), style: 'max-width:100%;display:block;margin:auto' }); modal({ title: t('common.photo'), size: 'wide', over: true, body: img, foot: onremove ? [btn(t('common.delete'), () => { OPEN.modal.close(true); onremove() }, 'danger')] : [] }) } })
  fileUrl(id).then((url) => { if (url) b.style.backgroundImage = `url("${url}")` })
  return b
}
/** A picked, dropped or pasted picture, made smaller and kept. Gives its id. */
async function keepPhoto(file) {
  if (file.size > 20 * 1024 * 1024) throw new Error('error.file_big')
  let image
  try { image = await createImageBitmap(file, { imageOrientation: 'from-image' }) } catch {
    const url = URL.createObjectURL(file)
    image = await new Promise((done, fail) => { const i = new Image(); i.onload = () => done(i); i.onerror = () => fail(new Error('error.file')); i.src = url })
  }
  const by = Math.min(1, 1600 / Math.max(image.width, image.height))
  const c = h('canvas', { width: Math.max(1, Math.round(image.width * by)), height: Math.max(1, Math.round(image.height * by)) })
  const g = c.getContext('2d'); g.fillStyle = '#fff'; g.fillRect(0, 0, c.width, c.height); g.drawImage(image, 0, 0, c.width, c.height)
  return (await call('file.add', { name: file.name || 'photo', kind: 'photo', data: c.toDataURL('image/jpeg', 0.86) })).id
}
/** Lets the person choose pictures. */
function pickPhotos(onfiles) {
  const input = h('input', { type: 'file', accept: 'image/*', multiple: true, hidden: true, onchange: () => { onfiles([...input.files]); input.remove() } })
  document.body.append(input); input.click()
}
/** Pictures dropped on the element or pasted while the cursor is in it. */
function takesPhotos(el, onfiles) {
  const pictures = (list) => [...(list ?? [])].filter((f) => f.type.startsWith('image/') || /\.(heic|heif)$/i.test(f.name))
  el.addEventListener('dragover', (e) => { if ([...e.dataTransfer.types].includes('Files')) { e.preventDefault(); el.classList.add('dropping') } })
  el.addEventListener('dragleave', () => el.classList.remove('dropping'))
  el.addEventListener('drop', (e) => { el.classList.remove('dropping'); const f = pictures(e.dataTransfer.files); if (f.length) { e.preventDefault(); onfiles(f) } })
  el.addEventListener('paste', (e) => { const f = pictures(e.clipboardData?.files); if (f.length) { e.preventDefault(); onfiles(f) } })
  return el
}
/** Asks a person who is here to sign. Resolves `{ sign, name }`, or null. */
function askSign(title, name = '') {
  return new Promise((done) => {
    let drawn = false; let down = false; let result = null
    const c = h('canvas', { class: 'sign', width: 1040, height: 240, 'aria-label': t('sign.here') })
    const g = c.getContext('2d'); g.lineWidth = 5; g.lineCap = g.lineJoin = 'round'; g.strokeStyle = '#1c2a3a'
    const at = (e) => { const r = c.getBoundingClientRect(); return [(e.clientX - r.left) * c.width / r.width, (e.clientY - r.top) * c.height / r.height] }
    c.onpointerdown = (e) => { down = true; try { c.setPointerCapture(e.pointerId) } catch { /* a made-up press */ } g.beginPath(); g.moveTo(...at(e)) }
    c.onpointermove = (e) => { if (!down) return; g.lineTo(...at(e)); g.stroke(); drawn = true; go.disabled = !who.value.trim() }
    c.onpointerup = c.onpointercancel = () => { down = false }
    const who = h('input', { type: 'text', value: name, maxlength: 80, oninput: () => { go.disabled = !drawn || !who.value.trim() } })
    const go = btn(t('sign.keep'), async () => { try { result = { sign: (await call('file.add', { kind: 'sign', name: who.value.trim(), data: c.toDataURL('image/png') })).id, name: who.value.trim() }; m.close(true) } catch (e) { sayError(e) } }, 'go', { id: 'modal-go', disabled: true })
    const m = modal({ title, body: h('div', { class: 'stack' }, field(t('sign.name'), who, { must: true }), field(t('sign.here'), c)), foot: [btn(t('sign.clear'), () => { g.clearRect(0, 0, c.width, c.height); drawn = false; go.disabled = true }, 'quiet'), gap(), go], dirty: () => drawn || who.value.trim() !== name.trim(), onclose: () => done(result) })
  })
}
const signed = (file, name) => { const img = h('img', { class: 'signed', alt: t('sign.by', { name: name ?? '' }) }); fileUrl(file).then((url) => { img.src = url }); return img }
/** The app copies the file into the downloads folder. In the preview nobody answers. */
async function saveFile(what) {
  try {
    const { file } = await call('export', what)
    await Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(r, 1500))])
    say(t('common.saved_file'))
  } catch (e) { sayError(e) }
}
