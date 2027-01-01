// What the screens draw with: icons, states, money, windows, menus, files.

// ---------- icons, drawn on a 16 grid ----------
const ICONS = {
  card: '<rect x="1.5" y="3" width="13" height="10" rx="2"/><path d="M1.5 6.5h13M4 10.5h3"/>',
  tray: '<path d="M1.5 9 3.5 3h9l2 6v4h-13zM1.5 9H5l1 2h4l1-2h3.5"/>',
  eye: '<path d="M1.5 8S4 3.5 8 3.5 14.5 8 14.5 8 12 12.5 8 12.5 1.5 8 1.5 8z"/><circle cx="8" cy="8" r="2"/>',
  say: '<path d="M2 3h12v8H7l-3 2.5V11H2z"/>',
  stack: '<path d="M8 2 14 5 8 8 2 5zM2 8l6 3 6-3M2 11l6 3 6-3"/>',
  list: '<path d="M2 4l1 1 2-2M2 11l1 1 2-2M8 4h6M8 11h6"/>',
  find: '<circle cx="7" cy="7" r="4.5"/><path d="m10.5 10.5 3.5 3.5"/>',
  cols: '<path d="M2 3h12v10H2zM6 3v10M10 3v10"/>',
  down: '<path d="m4 6 4 4 4-4"/>', up: '<path d="m4 10 4-4 4 4"/>', left: '<path d="m10 3-5 5 5 5"/>', right: '<path d="m6 3 5 5-5 5"/>',
  x: '<path d="m4 4 8 8M12 4l-8 8"/>', plus: '<path d="M8 3v10M3 8h10"/>', dots: '<path d="M3.5 8h.01M8 8h.01M12.5 8h.01" stroke-width="2.4"/>',
  split: '<path d="M2 8h4l3-4h5M6 8l3 4h5"/>', edit: '<path d="M10.5 2.5 13.5 5.5 6 13H3v-3z"/>', trash: '<path d="M2.5 4h11M6 4V2.5h4V4M4 4l.7 9.5h6.6L12 4"/>',
  save: '<path d="M8 2v8M4.5 7 8 10.5 11.5 7M2.5 13.5h11"/>', turn: '<path d="M13 8a5 5 0 1 1-1.6-3.7M13 2v3h-3"/>', copy: '<rect x="5.5" y="5.5" width="8" height="8" rx="1"/><path d="M3 10.5H2.5v-8h8V3"/>',
  star: '<path d="m8 2 1.8 3.8 4.2.6-3 2.9.7 4.2L8 11.5l-3.7 2 .7-4.2-3-2.9 4.2-.6z"/>', link: '<path d="M6.5 9.5 9.5 6.5M7 4.5 8.5 3a3 3 0 0 1 4.5 4.5L11.5 9M9 11.5 7.5 13A3 3 0 0 1 3 8.5L4.5 7"/>',
  spark: '<path d="M8 2v3M8 11v3M2 8h3M11 8h3M4 4l1.5 1.5M10.5 10.5 12 12M12 4l-1.5 1.5M5.5 10.5 4 12"/>', print: '<path d="M4.5 6V2.5h7V6M4.5 11.5h-2V6h11v5.5h-2M4.5 9.5h7v4h-7z"/>',
  blank: '<path d="M10.5 2.5 13.5 5.5 6 13H3v-3z"/>', short: '<path d="M4 2h8v12l-2-1.5L8 14l-2-1.5L4 14z" stroke-dasharray="2 2"/>', check: '<path d="M8 2 14.5 13.5h-13zM8 6.5v3M8 11.6v.01"/>',
  asked: '<path d="M2 3h12v8H7l-3 2.5V11H2z"/>', ready: '<path d="m3 8.5 3.2 3.2L13 5"/>', done: '<rect x="3.5" y="7" width="9" height="6.5" rx="1"/><path d="M5.5 7V5a2.5 2.5 0 0 1 5 0v2"/>',
  receipt: '<path d="M4 2h8v12l-2-1.4L8 14l-2-1.4L4 14zM6 5.5h4M6 8h4"/>', approval: '<path d="M4 2h5l3 3v9H4zM9 2v3h3M6 9l1.3 1.3L10 7.6"/>',
  decision: '<path d="M4 2h8v12H4zM6 5h4M6 7.5h4M6 11h1.5"/>', other: '<path d="M10.5 5 6 9.5a1.4 1.4 0 0 0 2 2l5-5a2.8 2.8 0 0 0-4-4l-5 5a4.2 4.2 0 0 0 6 6L14 9.5"/>',
}
function icon(name, size = 16) {
  const box = document.createElement('template')
  box.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 16 16" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${ICONS[name]}</svg>`
  return box.content.firstChild
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })

// ---------- controls ----------
/** `cls`: main, bare, small, icon. */
const btn = (text, onclick, cls = '', props = {}) => h('button', { class: 'btn ' + cls, type: 'button', onclick, ...props }, text)
/** A button that is only a picture. Its name is always given. */
const iconBtn = (name, label, onclick, props = {}) => h('button', { class: 'btn bare icon', type: 'button', 'aria-label': label, title: label, onclick, ...props }, icon(name))
/** A named field. `bad` is the key of what is wrong with it. */
const field = (label, control, { required = false, wide = false, bad = null, hint = null } = {}) => {
  if (bad) control.setAttribute('aria-invalid', 'true')
  return h('label', { class: 'field' + (wide ? ' wide' : '') }, h('span', {}, label, required && h('span', { class: 'req' }, t('field.required'))), control, bad && h('span', { class: 'hint bad', role: 'alert' }, t(bad)), hint && h('span', { class: 'hint' }, hint))
}
/** `options`: [value, text]. Values are compared as texts; '' is nothing chosen. */
const select = (value, options, onchange, props = {}) => {
  const el = h('select', { onchange: (e) => onchange?.(e.target.value), ...props }, options.map(([v, text, off]) => h('option', { value: v ?? '', disabled: off }, text)))
  el.value = String(value ?? '')
  return el
}
const dateInput = (value, onchange, props = {}) => h('input', { type: 'date', class: 'num', value: value ?? '', max: '9999-12-31', onchange: (e) => onchange?.(e.target.value || null), ...props })
/** Digits and a minus. `null` when empty, `NaN` when it is no amount. */
function amountOf(text, currency) {
  const clean = String(text).replace(/[,\s]/g, '').replace(/[−–]/g, '-')
  if (!clean) return null
  if (!/^-?\d+(\.\d+)?$/.test(clean)) return NaN
  const n = Number(clean) * 10 ** digitsOf(currency)
  return Math.abs(n - Math.round(n)) < 1e-6 && Math.abs(n) < 1e12 ? Math.round(n) : NaN
}

// ---------- money and dates ----------
const digitsOf = (currency) => { try { return new Intl.NumberFormat('en', { style: 'currency', currency }).resolvedOptions().maximumFractionDigits } catch { return 0 } }
/** The amount without the currency, as in a column. */
const moneyNumber = (n, currency) => { const d = digitsOf(currency); return new Intl.NumberFormat(lang, { minimumFractionDigits: d, maximumFractionDigits: d }).format(n / 10 ** d).replace('-', '−') }
const moneyText = (n, currency) => {
  if (currency === 'KRW' && lang === 'ko') return moneyNumber(n, currency) + '원'
  try { return new Intl.NumberFormat(lang, { style: 'currency', currency, currencyDisplay: 'narrowSymbol' }).format(n / 10 ** digitsOf(currency)).replace('-', '−') } catch { return `${moneyNumber(n, currency)} ${currency}` }
}
const money = (n, currency, cls = '') => h('span', { class: 'num ' + (n < 0 ? 'minus ' : '') + cls }, moneyText(n, currency))
const dateOf = (day) => { const [y, m, d] = day.split('-').map(Number); return new Date(y, m - 1, d) }
/** `style`: short (12. 31.), full (2026. 12. 31.), long (with the day of the week). */
const dayText = (day, style = 'full') => !day ? '' : new Intl.DateTimeFormat(lang, style === 'short' ? { month: '2-digit', day: '2-digit' } : { year: 'numeric', month: '2-digit', day: '2-digit', ...(style === 'long' && { weekday: 'short' }) }).format(dateOf(day))
const dayTime = (day, time, style = 'short') => [dayText(day, style), time].filter(Boolean).join(' ')

// ---------- states and reasons ----------
const STATES = ['blank', 'short', 'check', 'asked', 'ready', 'done']
const PROOFS = ['receipt', 'decision', 'approval', 'other']
const stateMark = (s) => h('span', { class: `mark is-${s}` }, icon(s, 12))
const stateTag = (s, more = null) => h('span', { class: `state is-${s}` }, icon(s, 14), h('span', { class: 'cut' }, t('state.' + s)), more)
const whyText = (w, currency) => w.code === 'custom' ? w.vars.text : t('why.' + w.code, {
  ...w.vars, ...(w.vars?.field && { field: t('field.' + w.vars.field) }), ...(w.vars?.proof && { proof: t('proof.' + w.vars.proof) }),
  ...(w.vars?.amount != null && { amount: moneyText(w.vars.amount, currency) }),
})
/** The small sign of a kind of proof in a row: solid when it is there, dashed when it is needed and missing. */
const proofSign = ({ kind, have }) => { const label = t(have ? 'proof.have' : 'proof.need', { proof: t('proof.' + kind) }); return h('span', { class: 'proof' + (have ? '' : ' none'), role: 'img', 'aria-label': label, title: label }, icon(kind, 13)) }
const dot = (color) => h('i', { class: 'dot', style: `--dot:var(--p${(color ?? 0) % 8})` })
const projectName = (p) => h('span', { class: 'proj-cell' }, dot(p.color), h('span', { class: 'cut', title: p.name }, p.name))

// ---------- what just happened ----------
let sayTimer
/** A line at the bottom of the screen, with one thing to do about it: `act: [text, work]`. */
function say(text, { act = null, ms = 6000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('span', {}, text), act && h('button', { type: 'button', onclick: () => { close(); act[1]() } }, act[0]))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { ms: 8000 })
/** For `say`: takes back what was just done. */
const undoAct = (token) => token && [t('act.undo'), () => run(async () => { await call('undo', { token }); say(t('act.undone')) })]

// ---------- windows ----------
/**
 * A window in the middle. `body` and `foot` are functions that draw anew on `win.draw()`. Esc and the cross ask `canClose` first.
 * The focus goes in, stays in, and goes back to where it was.
 */
function dialog(id, { title, width = 640, body, foot, canClose = () => true, onclose }) {
  const from = document.activeElement
  const head = h('header', {}), main = h('div', { class: 'body' }), end = h('footer', {})
  const box = h('section', { class: 'dialog', id, role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': id + '-title', tabindex: '-1', style: `--w:${width}px`, onkeydown: (e) => {
    if (e.key === 'Escape' && !e.isComposing) { e.stopPropagation(); win.close() }
    keepIn(box, e)
  } }, head, main, end)
  const veil = h('div', { class: 'veil high' })
  const win = {
    box,
    draw() {
      const text = (x) => (typeof x === 'function' ? x() : x)
      drawAround(() => {
        head.replaceChildren(h('h2', { id: id + '-title' }, text(title)), iconBtn('x', t('act.close'), () => win.close()))
        main.replaceChildren(...[text(body)].flat(9).filter((x) => x != null && x !== false))
        end.replaceChildren(...[text(foot)].flat(9).filter((x) => x != null && x !== false))
        end.hidden = !end.childNodes.length
      })
    },
    async close(force = false) {
      if (!force && !(await canClose())) return false
      veil.remove()
      box.remove()
      win.closed = true
      from?.isConnected && from.focus()
      onclose?.()
      return true
    },
  }
  byId('dialog-place').append(veil, box)
  win.draw()
  ;(main.querySelector('[autofocus], input:not([type=hidden]), select, textarea') ?? box).focus()
  return win
}
/** Tab goes round inside `box`. */
function keepIn(box, e) {
  if (e.key !== 'Tab') return
  const all = [...box.querySelectorAll('button, input, select, textarea, [href], [tabindex="0"]')].filter((x) => !x.disabled && x.offsetParent)
  const [first, last] = [all[0], all.at(-1)]
  if (e.shiftKey && (document.activeElement === first || document.activeElement === box)) { e.preventDefault(); last?.focus() }
  else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first?.focus() }
}
/** A menu under `anchor`. `items`: {text, icon, act, off, node} or a node of its own. */
function menu(anchor, items, { id = 'menu' } = {}) {
  closeMenu()
  const box = h('div', { class: 'menu', id, role: 'menu', onkeydown: (e) => {
    const all = [...box.querySelectorAll('button:not(:disabled), input')], n = all.indexOf(document.activeElement)
    if (e.key === 'Escape') { e.stopPropagation(); closeMenu(); anchor.focus() }
    if (e.key === 'ArrowDown') { e.preventDefault(); all[(n + 1) % all.length]?.focus() }
    if (e.key === 'ArrowUp') { e.preventDefault(); all.at(n - 1)?.focus() }
  } }, items.filter(Boolean).map((i) => i instanceof Node ? i : h('button', { type: 'button', role: 'menuitem', disabled: i.off, ...i.props, onclick: () => { closeMenu(); i.act() } }, i.icon && icon(i.icon), h('span', { class: 'cut' }, i.text))))
  put('menu-place', box)
  const at = anchor.getBoundingClientRect()
  const top = at.bottom + 4 + box.offsetHeight > innerHeight ? Math.max(8, at.top - 4 - box.offsetHeight) : at.bottom + 4
  Object.assign(box.style, { top: `${top}px`, left: `${Math.max(8, Math.min(at.left, innerWidth - box.offsetWidth - 8))}px` })
  anchor.setAttribute('aria-expanded', 'true')
  box.anchor = anchor
  ;(box.querySelector('button:not(:disabled), input') ?? box).focus()
  return box
}
function closeMenu() {
  const box = byId('menu-place').firstChild
  box?.anchor?.setAttribute('aria-expanded', 'false')
  put('menu-place')
}
addEventListener('pointerdown', (e) => { const box = byId('menu-place').firstChild; if (box && !box.contains(e.target) && !box.anchor?.contains(e.target)) closeMenu() }, true)

/** What another window or the assistant changed meanwhile. `keep()` saves mine over it, `take()` puts theirs in. `show(field, value)` gives the text. */
const conflictBox = (conflict, show, { keep, take }) => h('div', { class: 'box is-check', role: 'alert' },
  h('header', {}, h('div', {}, conflict.map((c) => h('p', {}, t('detail.conflict', { field: t('field.' + c.field), was: show(c.field, c.was), now: show(c.field, c.now) }))))),
  h('footer', {}, btn(t('detail.take_theirs'), take), btn(t('detail.keep_mine'), keep)))

// ---------- people ----------
/** People of the staff records and the names used before. Asked for once, when a field needs them. */
let OUTSIDE = null
const outside = () => (OUTSIDE ??= call('outside').catch(() => ({ people: { list: [], from: null }, projects: [] })))
/** A box for a name. `on({name, ref})`. Who had left by `day` is not offered. */
function personInput(value, on, { day = null, id } = {}) {
  const list = h('datalist', { id: `${id}-names` })
  const input = h('input', { id, value: value ?? '', list: list.id, maxlength: 60, autocomplete: 'off', 'data-tting-private': true })
  let people = []
  outside().then(({ people: { list: all, from, live } }) => {
    people = all.filter((p) => !p.left || !day || p.left >= day)
    const note = live ? t('detail.from_hr') : t('detail.from_hr_day', { day: dayText(from) })
    list.replaceChildren(...people.map((p) => h('option', { value: p.name, label: [p.dept, note].filter(Boolean).join(' · ') })), ...S.filters.users.filter((u) => !people.some((p) => p.name === u)).map((u) => h('option', { value: u })))
  })
  input.addEventListener('input', () => { const same = people.filter((p) => p.name === input.value.trim()); on({ name: input.value, ref: same.length === 1 ? same[0].id : '' }) })
  return h('span', {}, input, list)
}

// ---------- files ----------
const late = (ms, value) => new Promise((r) => setTimeout(r, ms, value))
/** Moves files the plugin made into the downloads folder. Outside the app nobody answers. */
async function keepFiles(make) {
  say(t('act.saving_file'), { ms: 60000 })
  try {
    const { files } = await make()
    let name = null
    for (const file of files) {
      const kept = await Promise.race([request('save_file', { file }), late(8000, null)])
      if (!kept) return say(t('act.save_lost'), { ms: 9000 })
      name = kept.name ?? file.split('/').pop()
    }
    say(files.length > 1 ? t('act.saved_files', { n: files.length }) : t('act.saved_file', { name }))
    return true
  } catch (e) { sayError(e) }
}
const base64 = (file) => new Promise((resolve, reject) => {
  const r = new FileReader()
  r.onload = () => resolve(String(r.result).split(',')[1] ?? '')
  r.onerror = () => reject(new Error('error.file_wait'))
  r.readAsDataURL(file)
})
/** Hands picked or dropped files to the app: `[{path, name}]`. `null` when nobody answers, then the plugin takes the bytes itself. */
async function handOver(files) {
  const size = files.reduce((n, f) => n + f.size, 0)
  const got = await Promise.race([request('import_files', { files, x: 0, y: 0 }), late(2500 + size / 5000, null)])
  return got?.items?.map((i, n) => ({ path: i.path, name: i.name ?? files[n]?.name })) ?? null
}
/** Proof for a card, or for the inbox without one. Answers the files that were added and the undo. */
async function takeFiles(list, { card, kind } = {}) {
  const files = [...list]
  if (files.some((f) => !/\.(png|jpe?g|webp|pdf)$/i.test(f.name))) throw new Error('bad.file_kind')
  if (files.some((f) => f.size > 50 * 1024 * 1024)) throw new Error('bad.file_big')
  const items = await handOver(files)
  if (items) return call('files.take', { items, card, kind })
  const all = { files: [], undo: null }
  for (const f of files) { const one = await call('files.put', { name: f.name, data: await base64(f), card, kind }); all.files.push(...one.files); all.undo = one.undo }
  return all
}
/** Opens the picker of the system. */
function pickFiles(accept, on, multiple = true) {
  const input = h('input', { type: 'file', accept, multiple, class: 'sr', tabindex: '-1', 'aria-hidden': 'true', onchange: () => { const files = [...input.files]; input.remove(); if (files.length) on(files) } })
  document.body.append(input)
  input.click()
}
const PROOF_FILES = '.png,.jpg,.jpeg,.webp,.pdf'
/** Makes `el` a place to drop files on. What is dropped inside the app comes as `files` instead: `DROP.on` gets it. */
const DROP = { on: null }
function dropOn(el, on) {
  const over = (yes) => (e) => { if (!e.dataTransfer?.types.includes('Files')) return; e.preventDefault(); e.stopPropagation(); el.classList.toggle('over', yes) }
  el.addEventListener('dragenter', over(true))
  el.addEventListener('dragover', over(true))
  el.addEventListener('dragleave', over(false))
  el.addEventListener('drop', (e) => { over(false)(e); on([...e.dataTransfer.files]) })
  return el
}
for (const kind of ['dragover', 'drop']) addEventListener(kind, (e) => e.preventDefault())

const PICTURES = new Map()
/** The picture of a page. It comes a little later than the element. */
function picture(file, { page = 0, size = 'small', cls = '' } = {}) {
  const img = h('img', { alt: file.name || t('proof.' + file.kind), class: cls, style: file.turn ? `rotate:${file.turn}deg` : null, draggable: 'false' })
  if (!file.picture) return h('span', { class: 'no-pic ' + cls, title: file.name || file.doc_number }, icon(file.kind, 22), h('span', { class: 'cut' }, file.doc_number || file.name))
  const key = `${file.id}/${page}/${size}`
  if (PICTURES.size > 300) PICTURES.clear()
  if (!PICTURES.has(key)) PICTURES.set(key, call('file.image', { id: file.id, page, size }).then((r) => r.data))
  PICTURES.get(key).then((data) => { img.src = data }, (e) => { PICTURES.delete(key); console.error(e) })
  return img
}
/** One proof over the whole window: turn, keep, the next one. `files` of a card, `unlink(file)` when it can be taken off it. */
function viewer(files, at = 0, { unlink = null } = {}) {
  let n = at, page = 0
  const file = () => files[n]
  const step = (by) => { const f = file(); if (page + by >= 0 && page + by < Math.max(1, f.pages)) page += by; else if (files[n + by]) { n += by; page = by < 0 ? Math.max(0, files[n].pages - 1) : 0 } win.draw() }
  const win = dialog('viewer', {
    title: () => file().name || file().doc_number || t('viewer.title'), width: 1400,
    body: () => h('div', { class: 'big-pic' }, file().picture ? picture(file(), { page, size: 'large' }) : h('p', { class: 'dim' }, t(file().path === null || !file().name ? 'viewer.number_only' : 'viewer.no_picture'))),
    foot: () => [
      iconBtn('left', t('viewer.prev'), () => step(-1), { id: 'viewer-prev', disabled: !n && !page }), h('span', { class: 'num dim' }, t('viewer.page', { n: page + 1, all: Math.max(1, file().pages) })),
      iconBtn('right', t('viewer.next'), () => step(1), { id: 'viewer-next', disabled: n === files.length - 1 && page >= file().pages - 1 }), h('span', { class: 'grow' }),
      file().picture && !file().locked && btn([icon('turn'), t('viewer.turn')], turnIt, '', { id: 'viewer-turn' }), file().name && btn([icon('save'), t('viewer.save')], () => keepFiles(() => call('files.keep', { ids: [file().id] })), '', { id: 'viewer-save' }),
      files.length > 1 && btn(t('viewer.save_all'), () => keepFiles(() => call('files.keep', { ids: files.map((f) => f.id) }))),
      !file().locked && btn(t('inbox.values'), async () => { const f = file(); await win.close(); openValues(f) }, '', { id: 'viewer-values' }),
      unlink && !file().locked && btn(t('viewer.unlink'), async () => { const f = file(); await win.close(); unlink(f) }),
      !file().locked && iconBtn('trash', t('viewer.delete'), remove, { id: 'viewer-delete' }),
    ],
  })
  win.box.classList.add('tall')
  win.box.addEventListener('keydown', (e) => { if (e.key === 'ArrowLeft') step(-1); if (e.key === 'ArrowRight') step(1) })
  async function turnIt() {
    const f = file(), turn = (f.turn + 90) % 360
    try { await call('file.save', { id: f.id, base: { turn: f.turn }, set: { turn } }); f.turn = turn; win.draw() } catch (e) { sayError(e) }
  }
  async function remove() {
    const f = file()
    if (!await confirmAsk(t('viewer.delete_title'), t('viewer.delete_body', { name: f.name || f.doc_number }), t('act.delete'), true)) return
    await win.close()
    run(() => call('files.delete', { ids: [f.id] }))
  }
  return win
}
function copyText(text) {
  const done = () => say(t('act.copied'))
  const byHand = () => {
    const box = h('textarea', { class: 'sr', value: text })
    document.body.append(box)
    box.select()
    try { document.execCommand('copy'); done() } catch (e) { sayError(e) }
    box.remove()
  }
  if (navigator.clipboard?.writeText) navigator.clipboard.writeText(text).then(done, byHand)
  else byHand()
}
/** Said once, before the first thing goes to the model. False when the person closes it. */
const tellOnce = () => S.told ? Promise.resolve(true) : new Promise((resolve) => {
  let yes = false
  const win = dialog('told', { title: t('told.title'), width: 460, body: () => h('p', {}, t('told.body')), onclose: () => resolve(yes),
    foot: () => [h('span', { class: 'grow' }), btn(t('told.yes'), async () => { yes = true; S.told = true; call('prefs.save', { told: true }).catch(console.error); win.close() }, 'main', { id: 'told-yes' })] })
})

/** The screens by name: `read(at)` answers what `draw(data, at)` draws, `key(e)` hears the keyboard. Each file adds its own. */
const SCREENS = {}
