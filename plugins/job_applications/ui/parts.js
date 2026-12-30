// What several parts of the screen share: days, letters, drawing again, menus, the drawer and the clipboard.
const STAGES = ['writing', 'submitted', 'doc_pass', 'first_pass', 'second_pass', 'final_pass', 'missed', 'doc_fail', 'first_fail', 'second_fail', 'final_fail']
const COLUMNS = STAGES.slice(0, 6).concat('stopped')
const EMPLOYMENTS = ['new', 'intern', 'experienced', 'contract']
const KINDS = ['result', 'test', 'interview', 'other']
const DEADLINES = ['date', 'always', 'until_filled', 'unknown']
const UNITS = ['chars', 'bytes2', 'bytes3', 'words']
const ANSWER_TOP = 20000
const columnOf = (stage) => COLUMNS.includes(stage) ? stage : 'stopped'
const narrow = matchMedia('(max-width: 899px)')

// ---------- days ----------
const shapes = new Map()
function dates(how) {
  const key = lang + JSON.stringify(how)
  if (!shapes.has(key)) shapes.set(key, new Intl.DateTimeFormat(lang, how))
  return shapes.get(key)
}
const dateOf = (day) => { const [y, m, d] = day.split('-').map(Number); return new Date(y, m - 1, d) }
const isDay = (day) => /^(19[7-9]|2\d\d)\d-\d\d-\d\d$/.test(day ?? '')
/** The year is said only when it could be taken for another one. */
const farAway = (day) => Math.abs(dateOf(day) - dateOf(S.today)) > 180 * 86400000 && { year: 'numeric' }
const dayText = (day) => dates({ month: 'short', day: 'numeric', weekday: 'short', ...farAway(day) }).format(dateOf(day))
const clock = (time) => dates({ hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(new Date(2024, 0, 1, ...time.split(':').map(Number)))
const whenText = (day, time) => [dayText(day), time && clock(time)].filter(Boolean).join(' ')
/** A moment the server wrote, YYYY-MM-DDTHH:MM… of this computer. */
const momentText = (at) => whenText(at.slice(0, 10), at.slice(11, 16))
function dueText(due, event = false) {
  if (['days', 'hours', 'minutes'].includes(due.kind)) return t('due.' + due.kind, { n: due.n })
  if (['today', 'past'].includes(due.kind)) return t(event ? 'due.event_' + due.kind : 'due.' + due.kind)
  return t('deadline.' + due.kind)
}
const dueMark = (due, event = false) => h('span', { class: 'due' + (due.hot ? ' hot' : '') }, due.hot && svg('clock', 13), h('span', {}, dueText(due, event)))

// ---------- letters, counted as the server does ----------
const WHITE = /\p{White_Space}/gu
const BLANK = /〔[^〔〕]*〕/g
function count(text, unit, spaces) {
  let s = text.replace(/\r\n?/g, '\n')
  if (unit === 'words') return s.split(/\p{White_Space}+/u).filter(Boolean).length
  if (!spaces) s = s.replace(WHITE, '')
  let n = 0
  for (const letter of s) {
    const code = letter.codePointAt(0)
    n += unit === 'chars' || code < 0x80 ? 1 : unit === 'bytes2' || code < 0x800 ? 2 : code < 0x10000 ? 3 : 4
  }
  return n
}
const blanksIn = (text) => text.match(BLANK)?.length ?? 0
function statusOf(text, { limit, unit, spaces }) {
  if (!text.replace(WHITE, '')) return 'empty'
  if (limit && count(text, unit, spaces) > limit) return 'over'
  return blanksIn(text) ? 'blank' : 'done'
}
const spacesText = ({ unit, spaces }) => unit === 'words' ? '' : ` (${t(spaces ? 'count.with_spaces' : 'count.without_spaces')})`
const countText = (n, { limit, unit }) => limit ? t('count.of_' + unit, { n, max: limit }) : t('count.' + unit, { n })
const limitText = (q) => q.limit ? t('count.' + q.unit, { n: q.limit }) + spacesText(q) : t('count.no_limit')
const statusMark = (status) => h('span', { class: 'status ' + status }, status === 'done' ? svg('check', 12) : h('i', { 'aria-hidden': 'true' }), h('span', {}, t('status.' + status)))

// ---------- drawing again ----------
const stable = (v) => JSON.stringify(v, (_, x) => x && typeof x === 'object' && !Array.isArray(x) ? Object.fromEntries(Object.entries(x).sort(([a], [b]) => a < b ? -1 : 1)) : x)
const same = (a, b) => stable(a ?? null) === stable(b ?? null)
const typedIn = (el) => document.hasFocus() && document.activeElement === el
const isTyping = (root) => document.hasFocus() && root.contains(document.activeElement) && document.activeElement.matches('textarea, input:not([type=checkbox], [type=radio])')
const FOCUS = ['id', 'data-k']
function handle(el) {
  for (const k of FOCUS) { const v = el?.getAttribute?.(k); if (v) return `[${k}="${CSS.escape(v)}"]` }
  return null
}
let postponed = false
/** Drawn again only when what it shows is different, and never under the hands of someone who is typing in it. */
function paint(at, shown, make, force = false) {
  const root = typeof at === 'string' ? byId(at) : at
  const now = JSON.stringify([lang, narrow.matches, shown])
  if (root.painted === now && !force) return
  if (!force && isTyping(root)) { postponed = true; return }
  root.painted = now
  const focus = root.contains(document.activeElement) ? handle(document.activeElement) : null
  const top = root.scrollTop
  put(root, make())
  root.scrollTop = top
  if (focus) root.querySelector(focus)?.focus({ preventScroll: true })
}
document.addEventListener('focusout', () => setTimeout(() => { if (postponed) { postponed = false; draw() } }))

/** Pressing twice does it once. */
const working = new Set()
async function once(name, work) {
  if (working.has(name)) return
  working.add(name)
  try { await work() } catch (e) { sayError(e) } finally { working.delete(name) }
}

// ---------- a menu ----------
let M = null
function openMenu(anchor, label, items) {
  shutMenu()
  const list = h('div', { class: 'menu', role: 'menu', 'aria-label': label }, items.map((x) => h('button', {
    type: 'button', role: 'checked' in x ? 'menuitemradio' : 'menuitem', 'aria-checked': 'checked' in x ? String(x.checked) : null, disabled: x.disabled, class: x.danger ? 'danger' : null, 'data-value': x.value,
    onclick: () => { shutMenu(); x.run() },
  }, 'checked' in x && h('span', { class: 'tick' }, x.checked && svg('check', 14)), h('span', {}, x.text))))
  list.addEventListener('keydown', (e) => {
    const all = [...list.querySelectorAll('button:not(:disabled)')], n = all.indexOf(document.activeElement)
    const to = { ArrowDown: n + 1, ArrowUp: n - 1, Home: 0, End: -1 }[e.key]
    if (e.key === 'Tab') { e.preventDefault(); shutMenu() }
    if (to == null) return
    e.preventDefault()
    all.at(to % all.length).focus()
  })
  put('pop', h('div', { class: 'behind', onclick: shutMenu }), list)
  M = { anchor, at: handle(anchor) }
  anchor.setAttribute('aria-expanded', 'true')
  const a = anchor.getBoundingClientRect(), r = list.getBoundingClientRect()
  list.style.left = `${Math.max(8, Math.min(a.left, innerWidth - r.width - 8))}px`
  list.style.top = `${a.bottom + 4 + r.height > innerHeight - 8 ? Math.max(8, a.top - r.height - 4) : a.bottom + 4}px`
  ;(list.querySelector('[aria-checked=true]') ?? list.querySelector('button:not(:disabled)'))?.focus({ preventScroll: true })
}
function shutMenu() {
  if (!M) return
  const { anchor, at } = M
  M = null
  put('pop')
  anchor.removeAttribute('aria-expanded')
  ;(anchor.isConnected ? anchor : at && document.querySelector(at))?.focus({ preventScroll: true })
}
addEventListener('resize', shutMenu)

// ---------- the drawer ----------
let P = null
/** `bare`: the title is not shown. `leave`: may it be closed? `back`: where the focus goes after. `sync`: what a new reading changes in it. */
async function openSheet({ id, title, bare = false, body, tools = null, foot = null, wide = false, leave = async () => true, back = null, first = null, sync = null }) {
  if (P && !await closeSheet()) return false
  P = { id, leave, sync, back: back ?? handle(document.activeElement) }
  byId('app').inert = true
  put('panel', h('div', { class: 'scrim', onclick: closeSheet }), h('aside', { class: 'sheet' + (wide ? ' wide' : ''), role: 'dialog', 'aria-modal': 'true', 'aria-label': title, tabindex: -1 },
    h('header', {}, !bare && h('h2', {}, title), h('span', { class: 'gap' }), tools, icoBtn('x', t('common.close'), closeSheet, { id: 'panel-close' })),
    h('div', { class: 'scroll', id }, body), foot && h('footer', {}, foot)))
  ;(first ?? byId('panel').querySelector('.sheet')).focus({ preventScroll: true })
  return true
}
/** False: it stays, because something in it is not saved. */
async function closeSheet() {
  const mine = P
  if (!mine) return true
  if (mine.asking) return false
  mine.asking = true
  const go = await mine.leave()
  mine.asking = false
  if (go !== false && P === mine) shutSheet()
  return go !== false
}
function shutSheet() {
  const back = P?.back
  P = null
  byId('app').inert = false
  put('panel')
  if (back) document.querySelector(back)?.focus({ preventScroll: true })
  marked()
}

// ---------- the clipboard ----------
async function toClipboard(text) {
  let done = false
  try { await navigator.clipboard.writeText(text); done = true } catch {
    const was = document.activeElement
    const area = h('textarea', { class: 'unseen', value: text, readOnly: true })
    document.body.append(area)
    area.select()
    done = document.execCommand('copy')
    area.remove()
    was?.focus({ preventScroll: true })
  }
  say(t(done ? 'common.copied' : 'common.copy_failed'), { error: !done, ms: done ? 2500 : 6000 })
}

// ---------- notices ----------
/** `acts`: `[[label, work, id], …]`. `more` is what stands under them. */
const notice = (text, acts = [], { tone = 'warn', more = null } = {}) => h('div', { class: 'notice ' + tone, role: tone === 'warn' ? 'alert' : null },
  h('span', { class: 'what' }, text), acts.some(Boolean) && h('span', { class: 'acts' }, acts.filter(Boolean).map(([label, work, id]) => btn(label, work, 'small', { id }))), more)
/** The same thing was changed somewhere else. The person chooses which one stays. */
function clashNotice(theirs, { mine, take }) {
  const root = h('div', {})
  const draw = (open) => put(root, notice(t('clash.changed'), [[t('clash.keep_mine'), mine, 'keep-mine'], !open && [t('clash.see_theirs'), () => draw(true), 'see-theirs']], {
    more: open && h('div', { class: 'theirs' }, h('div', { class: 'words' }, theirs || '-'), btn(t('clash.take_theirs'), take, 'small', { id: 'take-theirs' })) }))
  draw(false)
  return root
}
