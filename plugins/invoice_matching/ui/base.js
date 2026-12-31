// What every screen of this plugin shares: pictures, numbers, results and states, buttons, windows and messages.
const ICONS = {
  check: '<circle cx="12" cy="12" r="9"/><path d="m8.500 12.200 2.400 2.400 4.800-5"/>', tick: '<path d="m5 12.500 4.500 4.500L19 7.500"/>', look: '<path d="M12 3.600 21.400 20H2.600Z"/><path d="M12 10v4.400M12 17.200v.1"/>',
  stop: '<path d="M7 12V6.600a1.400 1.400 0 0 1 2.800 0V11m0-5.800a1.400 1.400 0 0 1 2.800 0V11m0-4.600a1.400 1.400 0 0 1 2.800 0V12m0-3a1.400 1.400 0 0 1 2.800 0v5.400c0 4-2.400 6.600-6 6.600-3 0-4.500-1.500-5.700-3.600L4 13.600c-.8-1.500 1.200-2.600 2.200-1.300L7 13.400"/>',
  none: '<circle cx="12" cy="12" r="8.500" stroke-dasharray="3 3.200"/>', lock: '<rect x="6" y="11" width="12" height="8.500" rx="1.500"/><path d="M8.500 11V8a3.500 3.500 0 0 1 7 0v3"/>',
  search: '<circle cx="11" cy="11" r="6.500"/><path d="m16 16 4.500 4.500"/>', left: '<path d="m14.500 5.500-6.500 6.500 6.500 6.500"/>', right: '<path d="m9.500 5.500 6.500 6.500-6.500 6.500"/>', caret: '<path d="m7 10 5 5 5-5"/>', rise: '<path d="m7 14 5-5 5 5"/>',
  up: '<path d="M12 16V4.500m-4.500 4.500L12 4.500 16.500 9M4.500 16v3.500h15V16"/>', down: '<path d="M12 4.500V16m-4.500-4.500L12 16l4.500-4.500M4.500 17v2.500h15V17"/>', plus: '<path d="M12 5v14M5 12h14"/>', minus: '<path d="M5 12h14"/>', x: '<path d="M6 6l12 12M18 6 6 18"/>',
  fit: '<path d="M4 12h16M7.500 8.500 4 12l3.500 3.500M16.500 8.500 20 12l-3.500 3.500"/>', fold: '<path d="M4 5h16v14H4zM14.500 5v14"/>', more: '<path d="M12 6v.1M12 12v.1M12 18v.1" stroke-width="2.600"/>', limits: '<path d="M4 8h10M18 8h2M4 16h2M10 16h10"/><circle cx="16" cy="8" r="2"/><circle cx="8" cy="16" r="2"/>',
  sheet: '<path d="M6 3.500h8.500L19 8v12.500H6zM14 3.500V8.500h5M9 12h7M9 15.500h7M12.300 12v6"/>', pen: '<path d="m4.500 19.500 1-4L16 5l3 3L8.500 18.500z"/>', bin: '<path d="M5 7h14M9.500 7V4.500h5V7M7 7l.8 12.500h8.400L17 7"/>', copy: '<path d="M8.500 8.500h11v11h-11zM5 15.500V4.500h11"/>', link: '<path d="M9.500 14.500l5-5M8 11l-2 2a3.500 3.500 0 0 0 5 5l2-2M16 13l2-2a3.500 3.500 0 0 0-5-5l-2 2"/>', spark: '<path d="M12 4l1.700 5.300L19 11l-5.300 1.700L12 18l-1.700-5.300L5 11l5.300-1.700z"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...extra }, text)
/** A button that is only a picture always has its name in `label`. */
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))

// ---------- numbers and dates ----------
// The server sends every number as decimal text, "1234.50", so nothing is lost on the way.
const marks = () => { const p = new Intl.NumberFormat(lang).formatToParts(-12345.6); const of = (k) => p.find((x) => x.type === k)?.value ?? ''; return { group: of('group') || ',', point: of('decimal') || '.' } }
/** "1234.50" as this language writes it. An empty value is a dash. */
function num(v, { sign = false } = {}) {
  if (v == null || v === '') return '—'
  const { group, point } = marks()
  const [, minus, whole, part] = /^(-?)(\d+)(?:\.(\d+))?$/.exec(String(v)) ?? []
  if (whole == null) return String(v)
  const zero = !/[1-9]/.test(String(v))
  return (minus ? '-' : sign && !zero ? '+' : '') + whole.replace(/\B(?=(\d{3})+$)/g, group) + (part ? point + part : '')
}
const money = (v, currency) => (v == null || v === '' ? '—' : `${num(v)} ${currency ?? ''}`.trim())
const isNeg = (v) => /^-.*[1-9]/.test(String(v ?? ''))
const isZero = (v) => v == null || v === '' || !/[1-9]/.test(String(v))
/** Month and day. The year is said when it is not this one. */
function day(v) {
  if (!v) return '—'
  const [y, m, d] = v.split('-').map(Number)
  return new Intl.DateTimeFormat(lang, { month: 'numeric', day: 'numeric', ...(y === new Date().getFullYear() ? {} : { year: 'numeric' }) }).format(new Date(y, m - 1, d))
}
const when = (at) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeStyle: 'short' }).format(at)
const daysText = (n) => (n == null ? '—' : n === 0 ? t('days.today') : n < 0 ? t('days.over', { n: -n }) : t('days.left', { n }))

// ---------- results and states ----------
const RESULT_ICON = { ok: 'check', look: 'look', stop: 'stop', none: 'none' }
const result = (k) => h('span', { class: `res ${k}` }, svg(RESULT_ICON[k]), t(`result.${k}`))
const pill = (k) => h('span', { class: `pill ${k}` }, t(`state.${k}`))
/** The name of a kind of cost: a word of this plugin, or what the person wrote. */
const kindName = (key) => { const own = (window.SHARED?.kinds ?? []).find((k) => k.key === key)?.name; return own || (key ? t(`kind.${key}`) : '') }
const NUMBERS = ['amount', 'percent', 'qty']
/** A reason of the server, `{ code, vars }`, as a sentence. */
function reason(r) {
  const vars = { ...r.vars }
  for (const k of NUMBERS) if (vars[k] != null) vars[k] = num(vars[k])
  if (vars.field) vars.field = t(`field.${vars.field}`)
  if (vars.kind) vars.kind = kindName(vars.kind)
  return t(`reason.${r.code}`, vars)
}

// ---------- messages and windows ----------
let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 5000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'small'), icoBtn('x', t('act.close'), close)))
  sayTimer = setTimeout(close, error ? Math.max(ms, 9000) : ms)
}
const sayError = (e) => say(errorText(e), { error: true })

const OPENED = []
/**
 * A window over the screen. `draw(close)` gives { title, body, foot } or, for the panel at the right (`side`), any nodes.
 * `keep()` answers true when there is something typed that would be lost: then the person is asked first.
 * Gives { close, redraw }. Escape and a press outside close it, and the cursor goes back to where it was.
 */
function openWindow({ id, label, draw, side = false, width, keep = null, closed = null }) {
  const from = document.activeElement
  const shade = h('div', { class: 'shade', id })
  const me = { close, redraw }
  async function close(sure = false) {
    if (sure !== true && keep?.() && !(await confirmAsk(t('inv.leave_title'), t('inv.leave_body'), t('inv.leave'), true))) return false
    if (!OPENED.includes(me)) return true
    OPENED.splice(OPENED.indexOf(me), 1)
    shade.remove()
    if (!OPENED.length) byId('app').inert = false
    if (from?.isConnected) from.focus({ preventScroll: true })
    closed?.()
    return true
  }
  function redraw() {
    drawAround(() => {
      const d = draw(me)
      const head = side ? d.head : [h('h2', {}, d.title), icoBtn('x', t('act.close'), () => close(), { class: 'icon close' })]
      shade.replaceChildren(h('section', { class: side ? 'side' : 'dialog', role: 'dialog', 'aria-modal': 'true', 'aria-label': label ?? d.title, tabindex: '-1', style: width ? `--w:${width}px` : null },
        h('header', {}, head), h('div', { class: 'in' }, d.body), d.foot && h('footer', {}, d.foot)))
    })
  }
  shade.addEventListener('pointerdown', (e) => { if (e.target === shade) close() })
  shade.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && !e.isComposing) { e.stopPropagation(); close() }
    if (e.key !== 'Tab') return
    const all = [...shade.querySelectorAll('button, input, select, textarea, a[href]')].filter((x) => !x.disabled && x.offsetParent)
    const [first, last] = [all[0], all.at(-1)]
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last?.focus() } else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first?.focus() }
  })
  document.body.append(shade)
  OPENED.push(me)
  byId('app').inert = true
  redraw()
  ;(shade.querySelector('[autofocus]') ?? shade.querySelector('.in input, .in select, .in textarea, .in button') ?? shade.firstChild).focus({ preventScroll: true })
  return me
}

/** A small menu under a button: `items` are [text, action, { danger, disabled }]. */
function openMenu(at, items) {
  document.querySelector('.menu')?.remove()
  const close = () => { menu.remove(); removeEventListener('pointerdown', out, true); at.setAttribute('aria-expanded', 'false') }
  const out = (e) => { if (!menu.contains(e.target)) close() }
  const menu = h('div', { class: 'menu', role: 'menu', onkeydown: (e) => {
    const all = [...menu.querySelectorAll('button:not(:disabled)')], i = all.indexOf(document.activeElement)
    if (e.key === 'Escape') { e.stopPropagation(); close(); at.focus() }
    if (e.key === 'ArrowDown') { e.preventDefault(); all[(i + 1) % all.length].focus() }
    if (e.key === 'ArrowUp') { e.preventDefault(); all[(i - 1 + all.length) % all.length].focus() }
  } }, items.filter(Boolean).map(([text, act, o = {}]) => h('button', { type: 'button', role: 'menuitem', class: o.danger ? 'danger' : '', disabled: o.disabled, id: o.id, onclick: () => { close(); act() } }, text)))
  const r = at.getBoundingClientRect()
  document.body.append(menu)
  menu.style.left = `${Math.max(8, Math.min(r.right - menu.offsetWidth, innerWidth - menu.offsetWidth - 8))}px`
  menu.style.top = `${r.bottom + 4 + menu.offsetHeight > innerHeight ? Math.max(8, r.top - menu.offsetHeight - 4) : r.bottom + 4}px`
  at.setAttribute('aria-expanded', 'true')
  addEventListener('pointerdown', out, true)
  menu.querySelector('button:not(:disabled)')?.focus()
}

/** Reads a file the person picked. */
const base64 = (file) => new Promise((ok, no) => { const r = new FileReader(); r.onload = () => ok(String(r.result).split(',')[1] ?? ''); r.onerror = () => no(r.error); r.readAsDataURL(file) })
/** Gives a file of the plugin's data folder to the person. `kept` is { file, name, path } of the server. An app that cannot save says nothing: then the person is told where it is. */
async function handOver(kept) {
  const slow = new Promise((ok) => setTimeout(() => ok(null), 4000))
  const saved = await Promise.race([request('save_file', { file: kept.file }).catch(() => null), slow])
  say(saved ? t('source.got', { name: saved.name ?? kept.name }) : t('source.kept_at', { path: kept.path }), { ms: 9000 })
}
/** Asks a long job of the server every second until it is over. `stopped()` ends the asking. */
async function follow(job, stopped = () => false) {
  for (;;) {
    const j = await call('job', { job })
    if (j.state === 'done') return j
    if (j.state === 'failed') throw new Error(j.error)
    if (stopped()) return null
    await new Promise((r) => setTimeout(r, 700))
  }
}

/** The screens add themselves here by the first part of their place. main.js calls them. */
const SCREENS = {}
