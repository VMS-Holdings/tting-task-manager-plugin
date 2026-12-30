// The look and the common moves of this screen: icons, buttons, values, windows, files.
const ICONS = {
  home: '<path d="M4 5h7v6H4zM13 5h7v3h-7zM13 11h7v8h-7zM4 14h7v5H4z"/>',
  item: '<path d="m12 3 8 4.5v9L12 21l-8-4.5v-9z"/><path d="m4 7.5 8 4.5 8-4.5M12 12v9"/>',
  change: '<path d="M12 4 21 20H3z"/>',
  lot: '<rect x="3" y="12" width="8" height="8" rx="1"/><rect x="13" y="12" width="8" height="8" rx="1"/><rect x="8" y="3" width="8" height="8" rx="1"/>',
  sup: '<path d="M3 20V9l6 4V9l6 4V4h6v16z"/><path d="M8 17h.01M12 17h.01M16 17h.01"/>',
  gear: '<circle cx="12" cy="12" r="3"/><path d="M12 3v3M12 18v3M3 12h3M18 12h3M5.6 5.6l2.1 2.1M16.3 16.3l2.1 2.1M18.4 5.6l-2.1 2.1M7.7 16.3l-2.1 2.1"/>',
  find: '<circle cx="11" cy="11" r="6"/><path d="m20 20-4.5-4.5"/>',
  pen: '<path d="M4 20h4L19 9l-4-4L4 16z"/>',
  copy: '<rect x="8" y="8" width="12" height="12" rx="2"/><path d="M16 8V6a2 2 0 0 0-2-2H6a2 2 0 0 0-2 2v8a2 2 0 0 0 2 2h2"/>',
  bin: '<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>',
  tree: '<rect x="3" y="4" width="6" height="5" rx="1"/><rect x="15" y="4" width="6" height="5" rx="1"/><rect x="15" y="15" width="6" height="5" rx="1"/><path d="M9 6.5h6M12 6.5v11h3"/>',
  out: '<path d="M12 15V4M8 8l4-4 4 4M5 13v6h14v-6"/>',
  clock: '<path d="M4 12a8 8 0 1 0 2.5-5.8L4 8.5M4 4v4.5h4.5"/><path d="M12 8v4.5l3 1.5"/>',
  warn: '<path d="M12 4 21 20H3z"/><path d="M12 10v4M12 17h.01"/>',
  ok: '<path d="m5 12.5 4.5 4.5L19 7.5"/>',
  lock: '<rect x="5" y="11" width="14" height="9" rx="2"/><path d="M8 11V8a4 4 0 0 1 8 0v3"/>',
  right: '<path d="m9 6 6 6-6 6"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  mail: '<rect x="3" y="5" width="18" height="14" rx="2"/><path d="m4 7 8 6 8-6"/>',
  eye: '<path d="M2.5 12S6 5.5 12 5.5 21.5 12 21.5 12 18 18.5 12 18.5 2.5 12 2.5 12z"/><circle cx="12" cy="12" r="2.5"/>',
  plus: '<path d="M12 5v14M5 12h14"/>',
  arrow: '<path d="M5 12h14M14 7l5 5-5 5"/>',
  ai: '<path d="M12 4l1.8 5.2L19 11l-5.2 1.8L12 18l-1.8-5.2L5 11l5.2-1.8z"/>',
  box: '<path d="M4 8h16v12H4zM3 4h18v4H3zM10 12h4"/>',
  x: '<path d="M6 6l12 12M18 6 6 18"/>',
  bad: '<circle cx="12" cy="12" r="8.5"/><path d="M12 8v5M12 16h.01"/>',
  q: '<circle cx="12" cy="12" r="8.5"/><path d="M9.8 9.5a2.3 2.3 0 1 1 3.2 2.2c-.7.3-1 .8-1 1.6M12 16.2h.01"/>',
  up: '<path d="M12 4v11M8 8l4-4 4 4M5 13v6h14v-6"/>',
  get: '<path d="M12 4v11M8 11l4 4 4-4M5 16v4h14v-4"/>',
  pin: '<path d="M12 17v4M8 4h8l-1 6 3 4H6l3-4z"/>',
  paste: '<rect x="5" y="5" width="14" height="16" rx="2"/><path d="M9 5V3h6v2M9 11h6M9 15h4"/>',
  swap: '<path d="M7 8h12l-3-3M17 16H5l3 3"/>',
  dots: '<path d="M5 12h.01M12 12h.01M19 12h.01"/>',
  file: '<path d="M6 3h8l4 4v14H6z"/><path d="M14 3v4h4"/>',
  image: '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="m4 17 5-5 4 4 3-3 4 4"/><circle cx="15" cy="9" r="1.4"/>',
  link: '<path d="M10 14a4 4 0 0 0 6 .4l3-3a4 4 0 0 0-5.700-5.700L12 7"/><path d="M14 10a4 4 0 0 0-6-.4l-3 3a4 4 0 0 0 5.700 5.700L12 17"/>',
  cut: '<path d="M9 7H7a5 5 0 0 0 0 10h2M15 7h2a5 5 0 0 1 0 10h-2M4 4l16 16"/>',
  minus: '<path d="M5 12h14"/>',
  sheet: '<rect x="4" y="4" width="16" height="16" rx="2"/><path d="M4 10h16M4 15h16M10 4v16"/>',
  left: '<path d="m15 6-6 6 6 6"/>',
  sum: '<path d="M17 5H7l6 7-6 7h10"/>',
}
/** Line drawings of what an item is, for items without a photo. */
const PICTURES = {
  made: ['0 0 100 80', '<path d="M12 66V22a8 8 0 0 1 8-8h36v14H30v38z"/><path d="M12 66h76V52H30"/><circle cx="21" cy="26" r="3.4"/><circle cx="46" cy="21" r="3.4"/><circle cx="60" cy="59" r="3.4"/><circle cx="78" cy="59" r="3.4"/><path d="M12 74h76M12 71v6M88 71v6" stroke-width=".9"/>'],
  product: ['0 0 110 90', '<path d="M14 10h12l10 44h54"/><path d="M36 54h54v8H36zM42 40h42v14H42zM52 28h26v12H52z"/><circle cx="46" cy="74" r="8"/><circle cx="82" cy="74" r="8"/><circle cx="46" cy="74" r="2"/><circle cx="82" cy="74" r="2"/>'],
  assembly: ['0 0 100 80', '<rect x="10" y="26" width="34" height="30" rx="3"/><rect x="58" y="12" width="30" height="24" rx="3"/><rect x="58" y="46" width="30" height="24" rx="3"/><path d="M44 41h7M51 24v34M51 24h7M51 58h7"/><circle cx="27" cy="41" r="7"/>'],
  bought: ['0 0 100 80', '<path d="m50 10 32 15v32L50 72 18 57V25z"/><path d="m18 25 32 15 32-15M50 40v32M34 17l32 15v12"/>'],
  electric: ['0 0 100 80', '<rect x="28" y="20" width="44" height="40" rx="3"/><rect x="40" y="31" width="20" height="18"/><path d="M36 20v-9M50 20v-9M64 20v-9M36 60v9M50 60v9M64 60v9M28 30h-9M28 40h-9M28 50h-9M72 30h9M72 40h9M72 50h9"/>'],
  fastener: ['0 0 100 80', '<path d="M18 22h16v36H18zM22 22v36M34 30h46l5 5v10l-5 5H34"/><path d="m44 30 4 20M52 30l4 20M60 30l4 20M68 30l4 20M76 30l4 20" stroke-width="1"/>'],
  raw: ['0 0 100 80', '<ellipse cx="22" cy="40" rx="8" ry="20"/><ellipse cx="22" cy="40" rx="4.500" ry="13"/><path d="M22 20h54c5 0 9 9 9 20s-4 20-9 20H22"/>'],
  other: ['0 0 100 80', '<circle cx="50" cy="40" r="24"/><circle cx="50" cy="40" r="9"/><path d="M50 8v10M50 62v10M18 40h10M72 40h10"/>'],
  doc: ['0 0 100 80', '<rect x="16" y="10" width="68" height="60"/><path d="M52 56h32v14M52 56v14M26 20h22v22H26zM26 48h22"/><circle cx="37" cy="31" r="5"/>'],
}
const WELCOME = `<svg width="380" height="170" viewBox="0 0 380 170" fill="none" stroke="currentColor" stroke-width="1.6"><g transform="translate(6 34) scale(1.15)"><path d="M12 66V22a8 8 0 0 1 8-8h36v14H30v38z"/><path d="M12 66h76V52H30"/><circle cx="21" cy="26" r="3.4"/><circle cx="46" cy="21" r="3.4"/><circle cx="78" cy="59" r="3.4"/><path d="M12 76h76M12 73v6M88 73v6" stroke-width=".9"/></g><path d="M130 84h42" stroke-dasharray="4 4"/><g><rect x="182" y="66" width="62" height="36" rx="6" fill="var(--teal-soft)"/><path d="M244 84h26M270 28v112M270 28h20M270 84h20M270 140h20"/><rect x="290" y="12" width="74" height="32" rx="6" fill="var(--card)"/><rect x="290" y="68" width="74" height="32" rx="6" fill="var(--card)"/><rect x="290" y="124" width="74" height="32" rx="6" fill="var(--card)"/></g><g fill="currentColor" stroke="none" font-size="13" font-weight="700" text-anchor="middle"><text x="213" y="89">B</text><text x="327" y="33">A</text><text x="327" y="89">B</text><text x="327" y="145">2</text></g></svg>`

function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
function picture(category, width) {
  const [box, body] = PICTURES[category] ?? PICTURES.other
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${width}" viewBox="${box}" fill="none" stroke="currentColor" stroke-width="${width < 40 ? 3.5 : 1.7}" stroke-linejoin="round">${body}</svg>`
  return span
}

// ---------- buttons and fields ----------
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** `why`: the reasons it cannot be pressed now. It stays reachable, says them, and does nothing. */
function btn(text, onclick, { cls = '', icon, why, ...extra } = {}) {
  const reasons = [why].flat().filter(Boolean).join('; ')
  return h('button', { class: `btn ${cls}${reasons ? ' off' : ''}`, type: 'button', title: reasons || null, 'aria-disabled': reasons ? 'true' : null, onclick: (e) => reasons ? say(reasons) : onclick?.(e), ...extra }, icon && svg(icon, 15), text)
}
/** A button that is only a picture always has its name in `label`. */
function icoBtn(icon, label, onclick, { why, cls = '', size = 16, ...extra } = {}) {
  const reasons = [why].flat().filter(Boolean).join('; ')
  return h('button', { class: `icon ${cls}${reasons ? ' off' : ''}`, type: 'button', 'aria-label': label, title: reasons ? `${label}: ${reasons}` : label, 'aria-disabled': reasons ? 'true' : null, onclick: (e) => reasons ? say(reasons) : onclick?.(e), ...extra }, svg(icon, size))
}
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick: (e) => { e.stopPropagation(); onclick(e) }, ...extra }, text)
const label = (text, field, extra = {}) => h('label', extra, h('span', {}, text), field)
const check = (text, on, onchange, extra = {}) => h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: on, onchange: (e) => onchange(e.target.checked), ...extra }), h('span', {}, text))
/** options: [[value, text]] */
const pick = (name, value, options, onchange, extra = {}) => h('select', { 'aria-label': name, onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, text]) => h('option', { value: v, selected: String(v) === String(value) }, text)))
/** options: [[value, text, icon]] */
const seg = (name, value, options, onpick, ids = {}) => h('span', { class: 'seg', role: 'group', 'aria-label': name }, options.map(([v, text, icon]) => h('button', { type: 'button', id: ids[v], 'aria-pressed': v === value, onclick: () => v !== value && onpick(v) }, icon && svg(icon, 14), text)))
/** list: [{ id, key, text, n, bad }] */
const tabs = (list, now, onpick) => h('div', { class: 'tabs', role: 'tablist' }, list.map((x) => h('button', { type: 'button', role: 'tab', id: x.id, 'aria-selected': x.key === now, onclick: () => onpick(x.key) }, x.text, x.bad ? h('span', { class: 'badge' }, x.bad) : x.n != null && h('i', {}, comma(x.n)))))
const searchBox = (name, value, oninput, extra = {}) => h('div', { class: 'find' }, svg('find', 15), h('input', { type: 'search', value, placeholder: name, 'aria-label': name, oninput: (e) => oninput(e.target.value), ...extra }))
const later = (work, ms = 250) => { let timer; return (...a) => { clearTimeout(timer); timer = setTimeout(() => work(...a), ms) } }
const empty = (title, body, ...acts) => h('div', { class: 'empty' }, h('h2', {}, title), body && h('p', {}, body), h('div', { class: 'acts' }, acts))
const note = (kind, icon, ...body) => h('div', { class: `note ${kind}` }, svg(icon), ...body)

// ---------- words for values ----------
const day = (d, long = false) => {
  if (!d) return '-'
  const [y, m, n] = d.split('-').map(Number)
  const far = long || y !== Number(S.today.slice(0, 4)) && Math.abs(new Date(y, m - 1, n) - new Date(S.today)) > 1000 * 60 * 60 * 24 * 180
  return new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', ...(far && { year: 'numeric' }) }).format(new Date(y, m - 1, n))
}
const dayOf = (at) => { const d = new Date(at); return `${d.getFullYear()}-${String(d.getMonth() + 1).padStart(2, '0')}-${String(d.getDate()).padStart(2, '0')}` }
const clock = (at) => new Intl.DateTimeFormat(lang, { hour: '2-digit', minute: '2-digit' }).format(at)
/** Today and yesterday by name, with the time. */
const when = (at) => {
  const d = dayOf(at)
  const gone = Math.round((new Date(S.today) - new Date(d)) / 86400000)
  return `${gone === 0 ? t('common.today') : gone === 1 ? t('common.yesterday') : day(d)} ${clock(at)}`
}
const plusDays = (d, n) => { const x = new Date(`${d}T12:00:00`); x.setDate(x.getDate() + n); return dayOf(x) }
const lotName = (n) => n == null ? '-' : `LOT-${String(n).padStart(5, '0')}`
const amount = (text) => text == null ? '-' : new Intl.NumberFormat(lang, { maximumFractionDigits: 4 }).format(Number(text))
const size = (b) => b < 1024 ? `${b} B` : b < 1048576 ? `${amount((b / 1024).toFixed(0))} KB` : `${amount((b / 1048576).toFixed(1))} MB`
const revText = (r) => r || '-'
const who = (by) => by === 'ai' ? t('common.ai') : S.me || t('common.me')

// ---------- pieces of the drawing table ----------
const status = (s) => h('span', { class: `st ${s}` }, t(`status.${s}`))
const revision = (r, changed) => h('span', { class: 'rev' + (changed ? ' changed' : ''), title: changed ? t('field.updated') : null }, revText(r))
const example = (on) => on && h('span', { class: 'eg' }, t('common.sample'))
const move = (from, to) => h('span', { class: 'next' }, revText(from), svg('arrow', 12), h('b', {}, revText(to)))
/** The version of an item in a list: what it is, or what it is about to be. */
const versionOf = (b) => b.lock?.state === 'open' ? h('span', { class: 'next', title: b.lock.number }, revText(b.rev), svg('arrow', 12), h('b', {}, revText(b.lock.next_rev)), svg('lock', 12)) : revision(b.rev, b.changed)
const itemLink = (b, text = b.number) => link(text, () => go('item', { id: b.id }), { 'aria-label': `${b.number} ${b.name}` })
const PHOTOS = new Map()
/** The photo of an item, or a drawing of what kind it is. */
function thumb(b, big = false) {
  const box = h('span', { class: big ? 'photo' : 'thumb' }, picture(b.category, big ? 92 : 22))
  if (b.photo) photo(b.photo).then((src) => src && box.replaceChildren(h('img', { src, alt: '' })))
  return box
}
function photo(sha) {
  if (!PHOTOS.has(sha)) PHOTOS.set(sha, call('files.data', { sha }).then((f) => `data:${f.mime};base64,${f.base64}`, () => null))
  return PHOTOS.get(sha)
}

// ---------- messages ----------
let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act: next = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), next && btn(next[0], () => { close(); next[1]() }, { cls: 'plain small' })))
  sayTimer = setTimeout(close, ms)
}
/** The server's `error.<key>|{"name": …}` in the person's words. */
function problem(e) {
  const [, key, vars] = /((?:error|check)\.[a-z_]+)(?:\|(\{.*\}))?/s.exec(String(e?.message ?? e)) ?? []
  if (!key || typeof raw(key) !== 'string') return errorText(e)
  let words = {}
  try { words = vars ? JSON.parse(vars) : {} } catch { /* no words */ }
  if (words.status) words.status = t(`status.${words.status}`)
  return t(key, words)
}
const sayError = (e) => say(problem(e), { error: true, ms: 7000 })

// ---------- windows ----------
const LAYERS = []
/** What lies under a window cannot be reached with Tab. */
const behind = () => { byId('app').inert = LAYERS.some((l) => l.box.classList.contains('veil')) }
/** `make(close)` gives { title, body, foot }. `sure()` false keeps it open, also when another screen is asked for. Gives { close, draw, box }. */
function dialog(make, { cls = '', sure = () => true, closed } = {}) {
  const from = document.activeElement
  const veil = h('div', { class: 'veil', onmousedown: (e) => { if (e.target === veil) shut() } })
  const me = {
    close() {
      const n = LAYERS.indexOf(me)
      if (n < 0) return
      LAYERS.splice(n, 1); veil.remove(); behind(); closed?.()
      if (from?.isConnected) from.focus({ preventScroll: true })
    },
    draw() {
      const { title, body, foot } = make(me.close)
      const at = veil.querySelector('.dialog-body')?.scrollTop ?? 0
      const paint = () => veil.replaceChildren(h('section', { class: `dialog ${cls}`, role: 'dialog', 'aria-modal': 'true', 'aria-label': title },
        h('header', {}, h('h2', {}, title), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), shut, { id: 'dialog-close' })),
        h('div', { class: 'dialog-body' }, body), foot && h('footer', {}, foot)))
      veil.isConnected && veil.childElementCount ? drawAround(paint) : paint()
      const now = veil.querySelector('.dialog-body')
      if (now) now.scrollTop = at
    },
    shut: () => shut(),
    sure: () => sure(),
    box: veil,
  }
  const shut = async () => { if (await sure()) me.close() }
  LAYERS.push(me)
  document.body.append(veil)
  behind()
  me.draw()
  ;(veil.querySelector('[data-first]') ?? veil.querySelector('.dialog-body input:not([type=checkbox]), .dialog-body textarea, .dialog-body select') ?? veil.querySelector('footer .main') ?? veil.querySelector('button'))?.focus()
  return me
}
/** A panel that hangs from a button. Closes with Escape, a press outside, or `close`. */
function pop(anchor, make, { cls = '', right = true } = {}) {
  const box = h('div', { class: `pop ${cls}`, role: 'dialog' })
  const me = { close() { const n = LAYERS.indexOf(me); if (n < 0) return; LAYERS.splice(n, 1); box.remove(); removeEventListener('mousedown', out, true); if (anchor.isConnected) anchor.focus({ preventScroll: true }) }, shut: () => me.close(), draw: () => box.replaceChildren(...[make(me.close)].flat(Infinity).filter(Boolean)), box }
  const out = (e) => { if (LAYERS.at(-1) === me && !box.contains(e.target) && !anchor.contains(e.target)) me.close() }
  for (const l of LAYERS.filter((l) => l.box.classList.contains('pop'))) l.close()
  LAYERS.push(me)
  me.draw()
  document.body.append(box)
  const a = anchor.getBoundingClientRect()
  const w = box.offsetWidth, tall = box.offsetHeight
  box.style.left = `${Math.max(8, Math.min(right ? a.right - w : a.left, innerWidth - w - 8))}px`
  box.style.top = `${Math.max(8, Math.min(a.bottom + 6, innerHeight - Math.min(tall, innerHeight - 16) - 8))}px`
  addEventListener('mousedown', out, true)
  box.querySelector('input, button')?.focus()
  return me
}
/** items: [{ text, icon, run, danger, why }] */
const menu = (anchor, items) => pop(anchor, (close) => h('div', { class: 'menu', role: 'menu' }, items.filter(Boolean).map((x) => h('button', { type: 'button', role: 'menuitem', class: (x.danger ? 'danger' : '') + (x.why ? ' off' : ''), title: x.why || null, onclick: () => { if (x.why) return say(x.why); close(); x.run() } }, x.icon && svg(x.icon, 15), x.text))))

// ---------- asking the server ----------
let working = false
/**
 * One change at a time: a second press while it runs does nothing. Gives the answer, or null when it did not happen.
 * `leave`: another screen opens next, so this one is not read again. `again(v)` runs the same change over what came between, when the person chooses to.
 */
async function act(work, { again, seen, leave = false } = {}) {
  if (working) return null
  working = true
  document.body.classList.add('busy')
  let out = null
  try { out = (await work()) ?? {} } catch (e) { sayError(e) }
  working = false
  document.body.classList.remove('busy')
  if (out?.conflict) { conflict(out.conflict, again, seen); return null }
  if (out && !leave) refresh()
  return out
}
const fieldName = (f) => { const [kind, rest] = f.split(/:(.*)/s); return rest ? `${kind === 'bom' ? 'BOM' : t('kind.doc')} ${rest}` : t(`field.${f}`) }
const valueText = (f, v) => v == null || v === '' ? '-' : f === 'status' ? t(`status.${v}`) : f === 'unit' ? t(`unit.${v}`) : f === 'category' ? t(`category.${v}`) : f === 'rev' ? revText(v) : f === 'lot' ? lotName(v) : f === 'start' || f === 'end' ? day(v) : Array.isArray(v) ? v.join(', ') : String(v)
function conflict(c, again, seen) {
  dialog((close) => ({
    title: t(c.gone ? 'conflict.gone' : 'conflict.title'),
    body: c.gone ? h('p', {}, t('conflict.gone_body')) : [
      c.locked?.state === 'open' && note('red', 'lock', t('conflict.locked', { number: c.locked.number })),
      h('p', {}, t(c.by === 'ai' ? 'conflict.by_ai' : 'conflict.by_me', { what: c.diffs.map((d) => fieldName(d.field)).join(', ') || t('field.memo') })),
      h('ul', { class: 'plain-list' }, c.diffs.map((d) => h('li', {}, t('conflict.line', { field: fieldName(d.field), old: valueText(d.field, d.old), new: valueText(d.field, d.new) })))),
    ],
    foot: c.gone ? [h('span', { class: 'gap' }), btn(t('common.close'), close, { cls: 'main' })] : [h('span', { class: 'gap' }),
      seen && btn(t('conflict.see'), () => { close(); seen() }), again && c.locked?.state !== 'open' && btn(t('conflict.mine'), () => { close(); again(c.v) }, { cls: 'main' })],
  }))
}
/** Reads a file in pieces to the server. Gives what methods take as `upload`. */
async function upload(file) {
  if (file.path) return { path: file.path, name: file.name }
  if (file.size > 100 * 1024 * 1024) throw new Error('error.file_big')
  if (!file.size) throw new Error('error.file_empty')
  const token = Array.from(crypto.getRandomValues(new Uint8Array(12)), (b) => b.toString(16).padStart(2, '0')).join('')
  const PART = 1024 * 1024
  for (let n = 0; n * PART < file.size; n++) {
    const url = await new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok(r.result); r.onerror = () => no(new Error('error.file_gone')); r.readAsDataURL(file.slice(n * PART, (n + 1) * PART)) })
    await call('upload.part', { token, n, base64: url.slice(url.indexOf(',') + 1) })
  }
  return { token, name: file.name }
}
/** A hidden file field and the button that opens it. */
function fileButton(text, onfiles, { multiple = false, accept, ...look } = {}) {
  const field = h('input', { type: 'file', hidden: true, multiple, accept, 'aria-label': text, onchange: () => { const files = [...field.files]; field.value = ''; if (files.length) onfiles(files) } })
  return [btn(text, () => field.click(), look), field]
}
/** Files let go over `box`. The app hands over files from outside itself (`on.files` in main.js). */
function dropZone(box, onfiles) {
  box.classList.add('drop')
  box.dropFiles = onfiles
  box.addEventListener('dragover', (e) => { if ([...e.dataTransfer.types].includes('Files')) { e.preventDefault(); box.classList.add('over') } })
  box.addEventListener('dragleave', (e) => { if (!box.contains(e.relatedTarget)) box.classList.remove('over') })
  box.addEventListener('drop', (e) => { box.classList.remove('over'); if (e.dataTransfer.files.length) { e.preventDefault(); onfiles([...e.dataTransfer.files]) } })
  return box
}
/** The app copies files of the plugin into the downloads. Outside the app nobody answers. */
async function keep(files) {
  for (const file of files ?? []) {
    const kept = await Promise.race([request('save_file', { file }).catch(() => null), new Promise((r) => setTimeout(() => r(null), 5000))])
    if (!kept) return say(t('common.keep_failed'), { error: true, ms: 7000 })
    say(t('common.kept', { name: kept.name }))
  }
}
async function copyText(text) {
  try { await navigator.clipboard.writeText(text) } catch {
    const box = h('textarea', { value: text, 'aria-hidden': 'true', style: 'position:fixed;opacity:0' })
    document.body.append(box); box.select(); document.execCommand('copy'); box.remove()
  }
  say(t('common.copied'))
}
/** Waits for an answer of the AI. `stop` forgets it; the person goes on meanwhile. */
function asking(method, args, { done, failed = sayError, over = () => {} }) {
  let live = true
  call(method, args).then((out) => { if (live) { live = false; over(); done(out) } }, (e) => { if (live) { live = false; over(); failed(e) } })
  return { stop() { live = false; over() }, get live() { return live } }
}
const waitingLine = (text, stop) => h('div', { class: 'note teal', role: 'status' }, spin(), h('span', {}, text), h('span', { class: 'gap' }), btn(t('common.stop'), stop, { cls: 'small' }))

/**
 * The panel on the right that finds items and adds the checked ones.
 * keep(row): false leaves it out. no: async (rows) => ({ id: reason }) says which cannot be chosen. onnew(name): offers to make what was not found.
 */
function itemPicker({ id = 'picker', title, add, onadd, kind, keep = () => true, no = async () => ({}), onnew, newText, closed }) {
  const P = { q: '', rows: [], total: 0, why: {}, on: new Set(), last: null }
  const list = h('div', { class: 'picks' })
  const bar = h('div', { class: 'tools' })
  const paint = () => {
    const free = P.rows.filter((r) => !P.why[r.id])
    bar.replaceChildren(check(t('common.select_all'), free.length > 0 && free.every((r) => P.on.has(r.id)), (on) => { for (const r of free) on ? P.on.add(r.id) : P.on.delete(r.id); paint() }),
      h('span', { class: 'dim small' }, `${t('common.count', { n: P.total })} · ${t('common.picked', { n: P.on.size })}`), h('span', { class: 'gap' }),
      h('button', { class: 'btn main small', type: 'button', id: `${id}-add`, disabled: !P.on.size, onclick: () => { const all = [...P.on]; P.on.clear(); paint(); onadd(all) } }, add))
    list.replaceChildren(...P.rows.map((r, n) => h('div', { class: 'pick-row', 'data-id': r.id }, h('label', { class: 'pick' + (P.why[r.id] ? ' off' : ''), draggable: P.why[r.id] ? null : 'true', ondragstart: (e) => e.dataTransfer.setData('text/x-item', JSON.stringify(P.on.has(r.id) ? [...P.on] : [r.id])) },
      P.why[r.id] ? svg('lock', 14) : h('input', { type: 'checkbox', checked: P.on.has(r.id), 'aria-label': `${r.number} ${r.name}`, onclick: (e) => {
        const on = e.target.checked
        const span = e.shiftKey && P.last != null ? P.rows.slice(Math.min(P.last, n), Math.max(P.last, n) + 1) : [r]
        for (const x of span) if (!P.why[x.id]) on ? P.on.add(x.id) : P.on.delete(x.id)
        P.last = n; paint()
      } }),
      h('span', { class: 'num dim' }, r.number), h('span', { class: 'cut', title: r.name }, r.name), example(r.sample)), P.why[r.id] && h('div', { class: 'small dim why' }, P.why[r.id]))),
      ...(P.rows.length ? [] : [h('p', { class: 'dim pad' }, t('common.search_none'))]),
      ...(onnew && P.q.trim() ? [btn(newText(P.q.trim()), () => onnew(P.q.trim()), { cls: 'quiet', icon: 'plus' })] : []))
  }
  let asked = 0
  const read = async () => {
    const mine = ++asked
    try {
      const { rows: found, total: all } = await call('items.list', { q: P.q, kind, limit: 100 })
      const rows = found.filter(keep)
      const total = all - (found.length - rows.length)
      const why = await no(rows)
      if (mine !== asked) return
      Object.assign(P, { rows, total, why, last: null })
      paint()
    } catch (e) { sayError(e) }
  }
  const slow = later(read)
  const pane = h('aside', { class: 'pane', id, 'aria-label': title }, h('div', { class: 'head' }, h('h2', {}, title), h('span', { class: 'gap' }), closed && icoBtn('x', t('common.close'), closed)),
    searchBox(t('items.find'), '', (q) => { P.q = q; slow() }, { id: `${id}-find` }), bar, list)
  read()
  pane.reread = read
  return pane
}

/**
 * A number as people write it, as the server takes it: `1.5`. Null when it is none. The same rule as `number_text` in src/model.rs:
 * a comma before three digits is for thousands, except where the language writes decimals with it.
 */
function decimal(text) {
  const s = String(text ?? '').normalize('NFKC').replace(/[\s'’]/g, '')
  if (!/^\d[\d.,]*$|^[.,]\d+$/.test(s)) return null
  const last = Math.max(s.lastIndexOf('.'), s.lastIndexOf(','))
  if (last < 0) return s
  const mark = s[last], other = mark === '.' ? ',' : '.'
  const count = s.split(mark).length - 1
  const grouped = (t, m) => { const all = t.split(m); return all.length === 1 || (all[0].length >= 1 && all[0].length <= 3 && all.slice(1).every((g) => g.length === 3)) }
  if (s.includes(other)) {
    const whole = s.slice(0, last)
    return count === 1 && grouped(whole, other) && last < s.length - 1 ? `${whole.replaceAll(other, '')}.${s.slice(last + 1)}` : null
  }
  if (count > 1) return grouped(s, mark) ? s.replaceAll(mark, '') : null
  const after = s.length - last - 1
  if (!after) return null
  if (mark === ',' && after === 3 && last > 0 && last <= 3 && s[0] !== '0' && !['es', 'fr', 'pt-BR'].includes(lang)) return s.replace(',', '')
  return `${s.slice(0, last) || '0'}.${s.slice(last + 1)}`
}
