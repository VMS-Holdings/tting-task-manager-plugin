// What every screen here is built from: pictures, buttons, money, windows, and how the answer of a change is told.
// lucide (ISC)
const ICONS = {
  x: '<path d="M18 6 6 18"/><path d="m6 6 12 12"/>',
  down: '<path d="m6 9 6 6 6-6"/>',
  up: '<path d="m18 15-6-6-6 6"/>',
  right: '<path d="m9 18 6-6-6-6"/>',
  plus: '<path d="M5 12h14"/><path d="M12 5v14"/>',
  check: '<path d="M20 6 9 17l-5-5"/>',
  sparkle: '<path d="m12 3 1.9 5.6 5.6 1.9-5.6 1.9L12 18l-1.9-5.6-5.6-1.9 5.6-1.9z"/>',
  download: '<path d="M12 4v11"/><path d="m7 10 5 5 5-5"/><path d="M5 20h14"/>',
  filter: '<path d="M4 5h16l-6 8v6l-4-2v-4z"/>',
  trash: '<path d="M3 6h18"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6"/><path d="M8 6V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/>',
  warn: '<path d="m21.7 18-8-14a2 2 0 0 0-3.4 0l-8 14A2 2 0 0 0 4 21h16a2 2 0 0 0 1.7-3"/><path d="M12 9v4"/><path d="M12 17h.01"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.75" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
/** A bankbook with its three funds, drawn for this plugin. */
function book(size) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 48 48" fill="none"><rect x="7" y="8" width="34" height="32" rx="5" fill="var(--f1s)" stroke="var(--f1)" stroke-width="2"/><path d="M7 17h34" stroke="var(--f1)" stroke-width="2"/><path d="M13 24h9M13 29h9M13 34h6" stroke="var(--f1)" stroke-width="2" stroke-linecap="round"/><rect x="26" y="28" width="3" height="7" rx="1" fill="var(--f1)"/><rect x="30.5" y="25" width="3" height="10" rx="1" fill="var(--f2)"/><rect x="35" y="31" width="3" height="4" rx="1" fill="var(--f3)"/></svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
const btn = (text, onclick, cls = '', extra = {}) => h('button', { class: `btn ${cls}`.trim(), type: 'button', onclick, ...extra }, text)
/** A button that is only a picture always has its name in `label`. */
const icoBtn = (icon, label, onclick, extra = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon))

// ---------- money and funds ----------
const FUNDS = [1, 2, 3]
const fundName = (n) => t(`fund.${n}`)
const fund = (n) => [h('i', { class: `dot f${n}`, 'aria-hidden': 'true' }), fundName(n)]
/** A sum as text. What is not known yet is a dash, never 0. */
const won = (n) => (n == null ? '–' : n < 0 ? `−${comma(-n)}` : comma(n))
const pct = (n) => (n == null ? '–' : t('word.percent', { n }))
const sum = (a) => a.reduce((x, y) => x + y, 0)
/** How a sum is made up of the three funds. */
const mix = (a) => h('div', { class: 'mix', role: 'img', 'aria-label': FUNDS.filter((n) => a[n - 1] > 0).map((n) => `${fundName(n)} ${won(a[n - 1])}`).join(', ') }, FUNDS.map((n) => a[n - 1] > 0 && h('i', { class: `f${n}`, style: `flex:${a[n - 1]}` })))
const MONEY_MAX = 999999999999
/** What was typed as whole won: null when empty, NaN when it is no amount. */
function toWon(text) {
  const plain = String(text).replace(/[,\s원]/g, '')
  if (!plain) return null
  return /^\d+$/.test(plain) && Number(plain) <= MONEY_MAX ? Number(plain) : NaN
}
/** A field for money. `onmoney` gets whole won, null or NaN at every key; commas come while typing. */
function money(value, onmoney, extra = {}) {
  return h('input', {
    inputmode: 'numeric', autocomplete: 'off', maxlength: 20, ...extra, class: `num ${extra.class ?? ''}`.trim(), value: value == null ? '' : comma(value),
    oninput: (e) => {
      const el = e.target, n = toWon(el.value)
      if (n !== null && !Number.isNaN(n)) {
        const after = el.value.slice(el.selectionEnd).replace(/\D/g, '').length
        el.value = comma(n)
        let at = el.value.length
        for (let left = after; left > 0 && at > 0; at--) if (/\d/.test(el.value[at - 1])) left--
        el.setSelectionRange(at, at)
      }
      el.setAttribute('aria-invalid', Number.isNaN(n))
      onmoney(n)
    },
  })
}
/** A labelled field. `control` has an id. */
const field = (label, control, { need = false, hint = null, error = null } = {}) => h('div', { class: 'field' },
  h('label', { for: control.id }, label, need && ` · ${t('word.required')}`), control, hint && h('span', { class: 'sub' }, hint), error && h('span', { class: 'bad', role: 'alert' }, error))
const select = (options, value, onpick, extra = {}) => {
  const el = h('select', { ...extra, onchange: (e) => onpick(e.target.value) }, options.map(([v, text]) => h('option', { value: v }, text)))
  el.value = value ?? ''
  return el
}
/** `items`: [value, text, id?]. */
const segment = (label, items, value, onpick) => h('div', { class: 'seg', role: 'group', 'aria-label': label }, items.map(([v, text, id]) => h('button', { type: 'button', id, 'aria-pressed': v === value, onclick: () => onpick(v) }, text)))

// ---------- the line at the bottom ----------
let sayTimer
/** A line at the bottom, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 4000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'small')))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
/** Says what was done, with a way back for eight seconds. */
const sayUndo = (text, token) => say(text, { ms: 8000, act: token ? [t('act.undo'), () => change('undo', { token })] : null })

// ---------- changes ----------
const refusedText = ({ key, vars }) => t(key, vars ?? {})
let changing = false
/**
 * One change on the server, then everything on the screen is read again. Returns the answer when it was done, otherwise null.
 * `on.conflict(now)`, `on.gone()` and `on.refused({key, vars, field})` are for a form that wants to say it in its own place.
 */
async function change(method, args, on = {}) {
  if (changing) return null
  changing = true
  try {
    const r = await call(method, args)
    if (r.ok) { await reloadAll(); return r }
    if (r.refused) on.refused ? on.refused(r.refused) : say(refusedText(r.refused), { error: true, ms: 6000 })
    else if (r.gone) { on.gone ? on.gone() : say(t('conflict.gone'), { error: true, ms: 6000 }); await reloadAll() }
    else if (r.conflict) { on.conflict ? on.conflict(r.conflict.now) : say(t('conflict.title'), { error: true, ms: 6000 }); await reloadAll() }
    return null
  } catch (e) { sayError(e); return null } finally { changing = false }
}
/** Someone else changed it first. `rows`: [what, now, mine] of the fields that differ. */
const clash = (rows, keepMine, seeNow) => h('div', { class: 'clash', role: 'alert' },
  h('div', {}, h('b', {}, t('conflict.title')), h('p', {}, t('conflict.body'))),
  h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('conflict.field')), h('th', {}, t('conflict.now')), h('th', {}, t('conflict.mine')))),
    h('tbody', {}, rows.map((r) => h('tr', {}, r.map((c) => h('td', {}, c)))))),
  h('footer', {}, btn(t('conflict.keep_mine'), keepMine, 'main', { id: 'keep-mine' }), btn(t('conflict.see_now'), seeNow, '', { id: 'see-now' })))

/** Makes the file on the server; the app puts it into the person's downloads. */
async function download(args) {
  try {
    const { file } = await call('report.export', args)
    // The app itself tells the person where it is.
    await request('save_file', { file })
  } catch (e) { sayError(e) }
}

// ---------- windows ----------
const DIALOGS = []
/**
 * A window over the screen. `draw(d)` returns `{ body, foot }` and runs again on `d.draw()`. `d.dirty = true` asks before it closes.
 * `d.files(items)` gets files dropped on it. Escape closes the top one, and the focus goes back to where it was.
 */
function openDialog({ title, width = 880, draw, files = null }) {
  const from = document.activeElement
  const find = from && from !== document.body ? again(from) : null
  const body = h('div', { class: 'body' }), foot = h('footer')
  const d = { dirty: false, closed: false, files }
  d.draw = () => { if (d.closed) return; drawAround(() => { const out = draw(d); body.replaceChildren(...[out.body].flat(Infinity).filter(Boolean)); foot.replaceChildren(...[out.foot].flat(Infinity).filter(Boolean)) }) }
  d.shut = () => { if (d.closed) return; d.closed = true; d.onclose?.(); DIALOGS.splice(DIALOGS.indexOf(d), 1); d.el.remove(); find?.()?.focus() }
  d.close = async () => { if (!d.dirty || await confirmAsk(t('project.unsaved_ask'), t('project.unsaved_body'), t('project.unsaved_ok'), true)) d.shut() }
  const box = h('div', { class: 'dlg', id: 'dialog', role: 'dialog', 'aria-modal': 'true', 'aria-label': title, tabindex: -1, style: `width:${width}px` },
    h('header', {}, h('h2', {}, title), h('span', { class: 'gap' }), icoBtn('x', t('act.close'), () => d.close(), { id: 'dialog-close' })), body, foot)
  d.el = h('div', { class: 'veil', onmousedown: (e) => { if (e.target === d.el) d.close() } }, box)
  box.addEventListener('keydown', (e) => {
    if (e.key !== 'Tab') return
    const can = [...box.querySelectorAll('button, input, select, textarea, [tabindex="0"]')].filter((x) => !x.disabled && x.offsetParent)
    const [first, last] = [can[0], can.at(-1)]
    if (e.shiftKey && (document.activeElement === first || document.activeElement === box)) { e.preventDefault(); last?.focus() } else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first?.focus() }
  })
  DIALOGS.push(d)
  byId('dialogs').append(d.el)
  d.draw()
  ;(body.querySelector('input:not([type=file]), textarea, select') ?? box).focus()
  return d
}

/** `items`: { text, sub?, on?, current?, danger?, id? } or null for a line between. */
function menu(anchor, items) {
  const close = (back) => { put('menus'); removeEventListener('mousedown', away, true); if (back) anchor.focus() }
  const away = (e) => { if (!e.target.closest('.menu')) close(false) }
  const at = anchor.getBoundingClientRect()
  const el = h('div', { class: 'menu', role: 'menu', onkeydown: (e) => {
    const all = [...el.querySelectorAll('button')], n = all.indexOf(document.activeElement)
    if (e.key === 'Escape') { e.stopPropagation(); close(true) }
    if (e.key === 'Tab') close(false)
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); all[(n + (e.key === 'ArrowDown' ? 1 : all.length - 1)) % all.length]?.focus() }
  } }, items.map((x) => (x ? h('button', { type: 'button', role: 'menuitem', id: x.id, class: x.danger ? 'danger' : null, 'aria-current': x.current ? 'true' : null, onclick: () => { close(true); x.on() } }, h('span', {}, x.text), x.sub && h('span', { class: 'sub' }, x.sub)) : h('hr'))))
  put('menus', el)
  const { width, height } = el.getBoundingClientRect()
  el.style.left = `${Math.max(8, Math.min(at.left, innerWidth - width - 8))}px`
  el.style.top = `${at.bottom + 4 + height > innerHeight - 8 ? Math.max(8, at.top - height - 4) : at.bottom + 4}px`
  addEventListener('mousedown', away, true)
  el.querySelector('button')?.focus()
}

// ---------- files ----------
/** A file field, a place to drop one and a place to paste a table. `onfile` gets `F` of contract.md. */
const fileField = (onfile, accept) => h('input', { type: 'file', id: 'file', accept, 'aria-label': t('import.file'), onchange: async (e) => { const f = e.target.files[0]; e.target.value = ''; if (f) onfile(await asFile(f)) } })
const asFile = (f) => new Promise((resolve, reject) => {
  if (f.size > 10 * 1024 * 1024) { say(t('error.too_big'), { error: true, ms: 6000 }); return }
  const r = new FileReader()
  r.onload = () => resolve({ name: f.name, base64: r.result.slice(r.result.indexOf(',') + 1) })
  r.onerror = () => reject(r.error)
  r.readAsDataURL(f)
})

/** Each tab puts itself here: `{ async load(), draw() }`, and may have `go(to)` and `files(items)`. */
const SCREENS = {}
