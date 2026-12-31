// What every screen here shares: pictures, buttons, windows, numbers and times.
// Drawn for this plugin, 24 x 24.
const ICONS = {
  dep: '<path d="M4 20V5M4 6h9l-2 3 2 3H4"/><path d="M14 18h7m-3-3 3 3-3 3"/>',
  noon: '<circle cx="12" cy="13" r="4"/><path d="M12 3v3M4.500 6.500l2 2M19.500 6.500l-2 2M2.500 21h19M3 13h2M19 13h2"/>',
  arr: '<circle cx="12" cy="5" r="2"/><path d="M12 7v14M8 11h8M4 13c0 5 4 8 8 8s8-3 8-8"/>',
  back: '<path d="m15 5-7 7 7 7"/>', down: '<path d="m6 9 6 6 6-6"/>',
  cog: '<path d="M4 7h9M17 7h3M4 17h3M11 17h9"/><circle cx="15" cy="7" r="2"/><circle cx="9" cy="17" r="2"/>',
  more: '<path d="M5 12h.01M12 12h.01M19 12h.01" stroke-width="3"/>', plus: '<path d="M12 5v14M5 12h14"/>', ok: '<path d="m5 12 5 5 9-10"/>',
  pen: '<path d="M4 20l1-4L16 5l3 3L8 19z"/>', redo: '<path d="M20 11a8 8 0 1 0-2 6"/><path d="M20 5v6h-6"/>',
  stop: '<circle cx="12" cy="12" r="9"/><path d="M12 7v6M12 16.500v.01"/>', look: '<path d="M12 4 2.500 20h19z"/><path d="M12 10v4M12 17v.01"/>',
  text: '<path d="M5 4h14v16H5zM8 8h8M8 12h8M8 16h5"/>', out: '<path d="M12 15V4m-4 4 4-4 4 4M5 14v6h14v-6"/>',
  send: '<path d="M21 3 10 14M21 3l-7 18-4-7-7-4z"/>', x: '<path d="M6 6l12 12M18 6 6 18"/>', copy: '<path d="M9 9h11v11H9zM5 15H4V4h11v1"/>',
  trash: '<path d="M4 7h16M9 7V4h6v3M6 7l1 13h10l1-13"/>', inbox: '<path d="M4 13l3-8h10l3 8v6H4zM4 13h5l1 3h4l1-3h5"/>',
  clip: '<path d="M8 12.500 14.500 6a3 3 0 0 1 4.300 4.200l-8 8a5 5 0 0 1-7-7L11 4"/>', find: '<circle cx="11" cy="11" r="6"/><path d="m20 20-4.500-4.500"/>',
  file: '<path d="M6 3h8l4 4v14H6zM14 3v4h4"/>', next: '<path d="M4 12h15m-5-5 5 5-5 5"/>',
}
function svg(name, size = 16) {
  const span = h('span', { class: 'ico', 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${ICONS[name]}</svg>`
  return span
}
const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** `btn(t('c.save'), save, { icon: 'ok', cls: 'main', id: 'x' })` */
const btn = (text, onclick, { icon, cls = '', ...props } = {}) => h('button', { class: `btn ${cls}`.trim(), type: 'button', onclick, ...props }, icon && svg(icon), text)
/** A button that is only a picture always has its name in `label`. */
const icoBtn = (icon, label, onclick, props = {}) => h('button', { class: 'icon', type: 'button', 'aria-label': label, title: label, onclick, ...props }, svg(icon))
const wait = (text, stop) => h('div', { class: 'wait', role: 'status' }, spin(), text, stop && btn(t('c.cancel'), stop, { cls: 'bare' }))

let sayTimer
/** A line at the bottom of the screen, with one thing to do about it. */
function say(text, { error = false, act = null, ms = 5000 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: 'said' + (error ? ' error' : '') }, h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, { cls: 'bare' })))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 8000 })

// ---------- screens ----------
/**
 * One for each first word of a place. `load(args)` reads and gives what `draw(data, args)` returns the nodes of. `args`: { ship, id }.
 * `keys(e)` hears the keyboard while no window is open.
 */
const SCREENS = {}
/** What the last `state` said, and where the person is. */
const NOW = { state: null, name: 'home', args: {}, path: '' }

// ---------- windows ----------
let DLG = null
/**
 * Opens a window over the screen. `draw()` gives { title, body, foot }; `again()` of the answer draws it once more, `close()` ends it.
 * Focus goes in, stays in and comes back. Escape and the veil close it: `onclose` can stop what is still running.
 */
function openDialog(draw, { cls = '', onclose } = {}) {
  DLG?.close()
  const from = document.activeElement
  const self = {
    again: () => { if (DLG === self) drawAround(paint) },
    close: () => { if (DLG !== self) return; DLG = null; put('dialog'); byId('app').inert = false; onclose?.(); if (from?.isConnected) from.focus() },
  }
  const paint = () => {
    const { title, body, foot } = draw(self)
    put('dialog', h('div', { class: 'veil', onmousedown: (e) => { if (e.target === e.currentTarget) self.close() } },
      h('div', { class: `dlg ${cls}`.trim(), role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'dlg-title' },
        h('header', {}, h('h2', { id: 'dlg-title' }, title), icoBtn('x', t('c.close'), self.close)), h('main', { id: 'dlg-main' }, body), foot && h('footer', {}, foot))))
  }
  DLG = self
  byId('app').inert = true
  paint()
  const first = byId('dialog').querySelector('[autofocus], main input:not([type=checkbox]), main textarea, main select, main button, footer button')
  first?.focus()
  return self
}
addEventListener('keydown', (e) => {
  if (!DLG || e.isComposing) return
  if (e.key === 'Escape' && !document.querySelector('.pop')) { e.preventDefault(); DLG.close() }
  if (e.key !== 'Tab') return
  const all = [...byId('dialog').querySelectorAll('button, input, select, textarea, a[href], [tabindex="0"]')].filter((x) => !x.disabled && x.offsetParent)
  const [first, last] = [all[0], all.at(-1)]
  if (e.shiftKey ? document.activeElement === first : document.activeElement === last) { e.preventDefault(); (e.shiftKey ? last : first)?.focus() }
})
/** Opens `nodes` below `anchor`, over everything. Escape and a press outside close it. The answer closes it; true gives the focus back. */
function openPop(anchor, nodes, { cls = '', ...props } = {}) {
  POP?.()
  const at = anchor.getBoundingClientRect()
  const close = (back) => {
    if (POP !== close) return
    POP = null
    pop.remove()
    removeEventListener('mousedown', out, true)
    // The screen may have been drawn anew meanwhile.
    if (back) (anchor.isConnected ? anchor : anchor.id && byId(anchor.id))?.focus?.()
  }
  const out = (e) => { if (!pop.contains(e.target) && !anchor.contains(e.target)) close() }
  const pop = h('div', { class: `pop ${cls}`.trim(), ...props }, nodes)
  pop.addEventListener('keydown', (e) => { if (e.key === 'Escape') { e.preventDefault(); e.stopPropagation(); close(true) } })
  POP = close
  document.body.append(pop)
  const { width, height } = pop.getBoundingClientRect()
  const left = at.left + at.right < innerWidth ? at.left : at.right - width
  pop.style.left = `${Math.max(8, Math.min(left, innerWidth - width - 8))}px`
  pop.style.top = `${at.bottom + height + 8 > innerHeight ? Math.max(8, at.top - height - 4) : at.bottom + 4}px`
  addEventListener('mousedown', out, true)
  return close
}
let POP = null
/** A menu below `anchor`: [[text, act, icon, danger]]. */
function openMenu(anchor, rows) {
  const items = rows.filter(Boolean).map(([text, act, icon, danger]) => h('button', { type: 'button', role: 'menuitem', class: danger ? 'danger' : null, onclick: () => { close(true); act() } }, icon && svg(icon), text))
  const close = openPop(anchor, items, { cls: 'menu', role: 'menu', onkeydown: (e) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (step) { e.preventDefault(); items[(items.indexOf(document.activeElement) + step + items.length) % items.length].focus() }
  } })
  items[0].focus()
}

// ---------- numbers and times ----------
/** The text of a number from the server (`1057.8`) for people: `1,057.8`. `min`: decimals that always stand. */
function num(text, min = 0) {
  if (text == null || text === '') return t('c.none')
  const part = String(text).split('.')[1]?.length ?? 0
  return new Intl.NumberFormat(lang, { minimumFractionDigits: Math.max(part, min), maximumFractionDigits: Math.max(part, min) }).format(Number(text))
}
/** What a person typed, as the server reads it: their decimal sign becomes a point. `26,4` where the point is the sign goes on as it is, to be refused. */
function plainNum(text) {
  const sign = new Intl.NumberFormat(lang).formatToParts(1.5).find((p) => p.type === 'decimal').value
  const s = text.trim().replace(/[\s\u00a0\u202f]/g, '')
  const group = sign === ',' ? '.' : ','
  if (new RegExp(`^[-−]?\\d{1,3}(\\${group}\\d{3})+(\\${sign}\\d*)?$`).test(s)) return s.split(group).join('').replace(sign, '.')
  return s.includes(group) ? s : s.replace(sign, '.')
}
const pad = (n) => String(n).padStart(2, '0')
/** Minutes as `24:00`. */
const span = (min) => min == null ? t('c.none') : `${min < 0 ? '-' : ''}${Math.floor(Math.abs(min) / 60)}:${pad(Math.abs(min) % 60)}`
const zone = (offset) => `${offset < 0 ? '−' : '+'}${Math.floor(Math.abs(offset) / 60)}${offset % 60 ? `:${pad(Math.abs(offset) % 60)}` : ''}`
/** `{ local, offset, day }` as `12-30 12:00 +8`. */
const whenShort = (w) => w ? `${w.local.slice(5, 10)} ${w.local.slice(11, 16)} ${zone(w.offset)}` : t('c.none')
/** The same in words: `1월 1일 01:00`. */
const whenLong = (w) => w ? new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', hourCycle: 'h23', timeZone: 'UTC' }).format(new Date(`${w.local}:00Z`)) : t('c.none')
/** Milliseconds by the clock of this computer. */
const clockOf = (ms) => new Intl.DateTimeFormat(lang, { hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(ms)
const dayOf = (ms) => new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', hour: '2-digit', minute: '2-digit', hourCycle: 'h23' }).format(ms)
const language = (code) => { try { return new Intl.DisplayNames([lang], { type: 'language' }).of(code) } catch { return code } }
const country = (code) => { try { return new Intl.DisplayNames([lang], { type: 'region' }).of(code) } catch { return code } }
/** `HAEDAM-SOLBIT-202612-0009` as `202612-0009`: the last two parts, whatever stands between them. */
const shortNo = (number) => number.match(/[^-_/.]+[-_/.][^-_/.]+$/)?.[0] ?? number

/** A text of the locale file with one of its values in bold. */
const bold = (key, vars, name) => t(key, { ...vars, [name]: '\u0001' }).split('\u0001').flatMap((part, i) => i ? [h('b', {}, vars[name]), part] : [part])
let fieldTable = null
/** What `fields` says, read once: { list, slots }. */
const readFields = () => fieldTable ??= call('fields').then((f) => ({ list: f.fields, slots: f.slots }), (e) => { fieldTable = null; throw e })
/** The value of a field as people read it. `list`: the fields of `readFields`. */
function showValue(key, v, list) {
  if (v == null || v === '') return t('c.none')
  if (Array.isArray(v)) return v.map((a) => [a.place, a.down, a.up].filter(Boolean).join(' ')).join(', ')
  if (typeof v === 'object') return v.label ?? v.name
  const type = key.startsWith('fuel.') ? 'num' : list.find((f) => f.key === key)?.type
  if (type === 'num' && !Number.isNaN(Number(v))) return num(v)
  return (type === 'pick' || type === 'yes') && typeof raw(`opt.${v}`) === 'string' ? t(`opt.${v}`) : v
}

// ---------- files and the clipboard ----------
async function copyText(text) {
  try { await navigator.clipboard.writeText(text) } catch {
    const box = h('textarea', { class: 'away', value: text })
    ;(byId('dialog').firstChild ?? document.body).append(box)
    box.select()
    const ok = document.execCommand('copy')
    box.remove()
    if (!ok) throw new Error('error.failed')
  }
}
/** Puts a file of the plugin's data folder into the person's downloads. Outside the app nobody answers: it stops waiting. */
const keepFile = (file) => Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(r, 6000))]).catch(() => { throw new Error('error.keep') })
const PIECE = 600 * 1024
/** Sends a File to the server in pieces and gives its token. */
async function upload(file, most, tooBig) {
  if (file.size > most) throw new Error(tooBig)
  const token = crypto.randomUUID()
  let at = 0
  do {
    const bytes = new Uint8Array(await file.slice(at, at + PIECE).arrayBuffer())
    let bin = ''
    for (let i = 0; i < bytes.length; i += 8192) bin += String.fromCharCode(...bytes.subarray(i, i + 8192))
    at += PIECE
    await call('upload', { token, name: file.name, data: btoa(bin), last: at >= file.size })
  } while (at < file.size)
  return token
}
/** The token of a file the app has put into the plugin's folder: `items` of its `files` message are { path, name, size }. */
async function takeDropped({ path, name, size }, most, tooBig) {
  if (size > most) throw new Error(tooBig)
  const token = crypto.randomUUID()
  await call('upload', { token, name, path, last: true })
  return token
}
const newJob = () => crypto.randomUUID()
