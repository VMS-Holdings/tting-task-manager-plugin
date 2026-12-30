// The parts every screen is made of. `S` is what is saved (the answer of `state`), `F` what never changes (the answer of `static`).
let S = null
let F = null

const spin = () => h('span', { class: 'spin', 'aria-hidden': 'true' })
/** `extra.icon` puts a picture before the words, `extra.n` a count after them. */
const btn = (text, onclick, cls = '', { icon, n, after, ...extra } = {}) =>
  h('button', { class: `btn ${cls}`, type: 'button', onclick, ...extra }, icon && svg(icon, 16), text, n != null && h('span', { class: 'n' }, comma(n)), after && svg(after, 13))
const link = (text, onclick, extra = {}) => h('button', { class: 'link', type: 'button', onclick, ...extra }, text)
const icoBtn = (icon, label, onclick, { class: cls = '', size = 16, ...extra } = {}) =>
  h('button', { class: `icon ${cls}`, type: 'button', 'aria-label': label, title: label, onclick, ...extra }, svg(icon, size))
const select = (value, options, onchange, extra = {}) => {
  const el = h('select', { class: 'field', onchange: (e) => onchange(e.target.value), ...extra }, options.map(([v, label]) => h('option', { value: v }, label)))
  el.value = value ?? ''
  return el
}
const toggle = (on, label, onchange, extra = {}) => h('button', { class: 'switch', type: 'button', role: 'switch', 'aria-checked': String(!!on), 'aria-label': label, onclick: () => onchange(!on), ...extra })
/** options: [value, label, icon?] */
const seg = (value, options, onpick, extra = {}) =>
  h('span', { class: 'seg', role: 'group', ...extra }, options.map(([v, label, icon]) => h('button', { type: 'button', 'aria-pressed': String(v === value), 'data-v': v, onclick: () => onpick(v) }, icon && svg(icon, 14), label)))
const labelled = (text, control, why) => h('label', { class: 'labelled' }, h('span', {}, text), control, why && h('span', { class: 'why' }, why))
const empty = (icon, title, text, ...acts) => h('div', { class: 'empty' }, h('span', { class: 'round' }, svg(icon, 24)), h('h3', {}, title), text && h('p', {}, text), acts.length > 0 && h('div', { class: 'bar-acts' }, acts))
const fill = (node, ...children) => (node.replaceChildren(...children.flat(Infinity).filter((c) => c != null && c !== false)), node)
const put = (id, ...children) => fill(byId(id), ...children)

// ---------- channels, tags, status ----------
const service = (name) => F.services.find((s) => s.id === name)
const channelOf = (id) => S.channels.find((c) => c.id === id)
const tagOf = (id) => S.tags.find((x) => x.id === id)
const serviceName = (id) => t(`service.${id}`)
function serviceIcon(id, size = 24, { off = false, label } = {}) {
  const name = label ?? serviceName(id)
  const el = h('span', { class: `ch${off ? ' off' : ''}`, title: name, role: 'img', 'aria-label': name, style: `--c:var(--c-${id});--s:${size}px` })
  el.innerHTML = `<svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">${CHANNEL_ICONS[id]}</svg>`
  return el
}
const channelIcon = (id, size) => { const c = channelOf(id); return c ? serviceIcon(c.service, size, { label: `${serviceName(c.service)} · ${c.name}` }) : null }
const channelIcons = (ids, size = 18, most = 3) => h('span', { class: 'chs' }, ids.slice(0, most).map((id) => channelIcon(id, size)), ids.length > most && h('span', { class: 'more' }, `+${ids.length - most}`))
const tagPill = (id) => { const x = tagOf(id); return x && h('span', { class: 'tag', style: `--tc:var(--t-${x.color})` }, h('span', { class: 'cut' }, x.name)) }
const tagBars = (ids) => ids.length > 0 && h('span', { class: 'bars' }, ids.map((id) => { const x = tagOf(id); return x && h('i', { class: 'bar-tag', title: x.name, role: 'img', 'aria-label': x.name, style: `--tc:var(--t-${x.color})` }) }))
/** What a person sees as the state of a post: draft, late, scheduled, due, posted. */
const lookOf = (p) => p.status === 'posted' ? 'posted' : p.status === 'draft' ? (p.overdue ? 'late' : 'draft') : p.due ? 'due' : 'scheduled'
const LOOK_ICONS = { draft: 'draft', late: 'warn', scheduled: 'clock', due: 'alarm', posted: 'check' }
const badge = (look) => h('span', { class: `badge ${look}` }, svg(LOOK_ICONS[look], 12), t(`look.${look}`))
const mark = (look) => look !== 'scheduled' && h('span', { class: `mark ${look}`, title: t(`look.${look}`), role: 'img', 'aria-label': t(`look.${look}`) }, svg(LOOK_ICONS[look], 12))

// ---------- dates. The server sends every moment as `date` (YYYY-MM-DD) and `time` (HH:mm) in the time zone of the screen. ----------
const noon = (date) => new Date(`${date}T12:00:00Z`)
const say_ = (date, opt) => new Intl.DateTimeFormat(lang, { timeZone: 'UTC', ...opt }).format(noon(date))
const addDays = (date, n) => { const d = noon(date); d.setUTCDate(d.getUTCDate() + n); return d.toISOString().slice(0, 10) }
/** 0 is Sunday. */
const weekday = (date) => noon(date).getUTCDay()
const weekStart = (date) => addDays(date, -((weekday(date) - S.week_start + 7) % 7))
const addMonths = (date, n) => { const d = noon(`${date.slice(0, 7)}-01`); d.setUTCMonth(d.getUTCMonth() + n); return d.toISOString().slice(0, 10) }
const dayText = (date) => say_(date, { month: 'long', day: 'numeric', ...(date.slice(0, 4) !== S.today.slice(0, 4) && Math.abs(noon(date) - noon(S.today)) > 180 * 864e5 && { year: 'numeric' }) })
const dayLong = (date) => say_(date, { month: 'long', day: 'numeric', weekday: 'long' })
const monthText = (date) => say_(date, { year: 'numeric', month: 'long' })
const dayName = (date, style = 'short') => say_(date, { weekday: style })
const timeText = (time) => new Intl.DateTimeFormat(lang, { timeZone: 'UTC', hour: 'numeric', minute: '2-digit' }).format(new Date(`2026-01-01T${time}:00Z`))
/** For the small cards of the calendar. */
const timeShort = (time) => lang === 'en' ? timeText(time).replace(/\s?AM$/i, 'a').replace(/\s?PM$/i, 'p') : `${+time.slice(0, 2)}${time.slice(2)}`
const whenText = (date, time) => t('when.at', { date: dayText(date), time: timeText(time) })
const whenLong = (date, time) => t('when.at', { date: dayLong(date), time: timeText(time) })
const relDay = (date) => date === S.today ? t('when.today') : date === addDays(S.today, 1) ? t('when.tomorrow') : date === addDays(S.today, -1) ? t('when.yesterday') : null
/** HH:mm now, in the time zone of the screen. */
const clock = () => new Intl.DateTimeFormat('en-GB', { timeZone: S.tz, hour: '2-digit', minute: '2-digit' }).format(new Date())
const isPast = (date, time) => date < S.today || (date === S.today && time <= clock())

// ---------- pictures ----------
const thumbs = new Map()
let wanted = new Set()
let asking = null
const FILM = 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" fill="#8a817a"/><path d="M26 21v22l18-11z" fill="#fff"/></svg>')
const BROKEN = 'data:image/svg+xml,' + encodeURIComponent('<svg xmlns="http://www.w3.org/2000/svg" viewBox="0 0 64 64"><rect width="64" height="64" fill="#b9b1a9"/><path d="M18 18l28 28M46 18L18 46" stroke="#fff" stroke-width="4"/></svg>')
/** The small picture of a file. It is asked for together with the others on the screen. */
function thumb(id, alt = '') {
  const el = h('img', { class: 'pic', alt, draggable: 'false', 'data-file': id })
  if (thumbs.has(id)) el.src = thumbs.get(id)
  else {
    wanted.add(id)
    asking ??= setTimeout(async () => {
      const ids = [...wanted]; wanted = new Set(); asking = null
      try {
        const { thumbs: got } = await call('file.thumbs', { ids })
        for (const i of ids) {
          thumbs.set(i, got[i]?.data ?? (got[i]?.missing ? BROKEN : FILM))
          for (const img of document.querySelectorAll(`img[data-file="${i}"]`)) img.src = thumbs.get(i)
        }
      } catch (e) { console.warn(e) }
    }, 20)
  }
  return el
}
async function small(source, w, ht) {
  const k = Math.min(1, 640 / Math.max(w, ht))
  const c = Object.assign(document.createElement('canvas'), { width: Math.max(1, Math.round(w * k)), height: Math.max(1, Math.round(ht * k)) })
  c.getContext('2d').drawImage(source, 0, 0, c.width, c.height)
  return { thumb: c.toDataURL('image/jpeg', .82), w, h: ht }
}
function pictureOf(blob) {
  const url = URL.createObjectURL(blob)
  const video = blob.type.startsWith('video/')
  const el = document.createElement(video ? 'video' : 'img')
  const made = new Promise((done) => {
    const give = async () => { try { done(await small(el, el.videoWidth || el.naturalWidth, el.videoHeight || el.naturalHeight)) } catch { done({}) } }
    el.onerror = () => done({})
    if (video) { el.muted = true; el.playsInline = true; el.preload = 'auto'; el.onloadeddata = () => { el.currentTime = Math.min(.1, el.duration / 2 || 0) }; el.onseeked = give; setTimeout(() => done({}), 8000) } else el.onload = give
    el.src = url
  })
  return made.finally(() => URL.revokeObjectURL(url))
}
const FILE_TYPES = { png: 'image/png', jpg: 'image/jpeg', jpeg: 'image/jpeg', gif: 'image/gif', webp: 'image/webp', mp4: 'video/mp4', mov: 'video/quicktime', webm: 'video/webm' }
const PIECE = 1.5 * 1024 * 1024
const toBase64 = (blob) => new Promise((done, bad) => { const r = new FileReader(); r.onload = () => done(r.result.slice(r.result.indexOf(',') + 1)); r.onerror = bad; r.readAsDataURL(blob) })
/** Sends one chosen file in pieces. Gives `{ id, name, kind, size }`. Throws with a message for the person. */
async function upload(file, onstep = () => {}) {
  const mime = FILE_TYPES[file.name.split('.').pop().toLowerCase()] ?? file.type
  const { upload: id } = await call('file.begin', { name: file.name, mime, size: file.size })
  for (let at = 0; at < file.size; at += PIECE) {
    await call('file.piece', { upload: id, data: await toBase64(file.slice(at, at + PIECE)) })
    onstep(Math.min(1, (at + PIECE) / file.size))
  }
  const made = await pictureOf(new Blob([file], { type: mime }))
  const { file: saved } = await call('file.end', { upload: id, ...made })
  if (made.thumb) thumbs.set(saved.id, made.thumb)
  return saved
}
/** Files the app put in the plugin's folder when they were dropped from the desktop: [{ path, name, size }]. */
async function takeDropped(item) {
  const { file } = await call('file.take', { path: item.path, name: item.name })
  if (file.size <= 200 * 1024 * 1024) {
    const parts = []
    for (let at = 0, more = true; more;) {
      const r = await call('file.read', { id: file.id, at, size: PIECE })
      parts.push(Uint8Array.from(atob(r.data), (c) => c.charCodeAt(0)))
      at = r.next; more = !r.done
    }
    const made = await pictureOf(new Blob(parts, { type: file.mime }))
    if (made.thumb) { await call('file.thumb', { id: file.id, ...made }); thumbs.set(file.id, made.thumb) }
  }
  return file
}

// ---------- what floats: menus, dialogs, notices ----------
/** The click that follows the press being handled now does nothing. */
function eatClick() {
  const eat = (c) => { c.stopPropagation(); c.preventDefault() }
  addEventListener('click', eat, { capture: true, once: true })
  setTimeout(() => removeEventListener('click', eat, true), 0)
}

/** The same control after the screen was drawn again. */
function alive(node) {
  if (!node || node.isConnected) return node ?? null
  if (node.id) return byId(node.id)
  for (const k of ['post', 'channel', 'idea', 'tab', 'v']) if (node.dataset?.[k]) return document.querySelector(`[data-${k}="${CSS.escape(node.dataset[k])}"]`)
  const label = node.getAttribute?.('aria-label')
  return label ? document.querySelector(`${node.localName}[aria-label="${CSS.escape(label)}"]`) : null
}
/** Call before drawing `root` again, and what it gives after: the caret stays, and with `text` also what was being typed. */
function holdFocus(root, text = false) {
  const was = document.activeElement
  if (!was || was === document.body || !root.contains(was)) return () => {}
  const typed = was.matches('input:not([type="checkbox"]):not([type="radio"]), textarea') ? { value: was.value, from: was.selectionStart, to: was.selectionEnd } : null
  return () => {
    if (was.isConnected || (document.activeElement !== document.body && document.activeElement)) return
    const now = alive(was)
    if (!now || !root.contains(now)) return
    now.focus({ preventScroll: true })
    if (typed && now.id && 'value' in now) { if (text && now.value !== typed.value) now.value = typed.value; if (typed.from != null) now.setSelectionRange(typed.from, typed.to) }
  }
}

const pops = []
function closePop(all = false) {
  const p = pops.pop()
  if (!p) return false
  p.el.remove()
  p.onclose?.()
  p.anchor?.setAttribute?.('aria-expanded', 'false')
  alive(p.back)?.focus({ preventScroll: true })
  if (all) while (pops.length) closePop()
  return true
}
/**
 * A box next to `anchor` (an element, or `{ x, y }`). Closed by Esc, a press outside, or `closePop()`.
 * `side`: 'below' (default) or 'right'. `inside: true` keeps the box it was opened from.
 */
function pop(anchor, children, { cls = '', side = 'below', label, onclose, inside = false, width } = {}) {
  // Closing the box the button stands in takes the button away, so its place is read first.
  const before = anchor.getBoundingClientRect?.()
  if (!inside) while (pops.length) closePop()
  const el = h('div', { class: `pop ${cls}`, role: 'dialog', 'aria-label': label, style: width && `width:${width}px`, tabindex: '-1' }, children)
  byId('pops').append(el)
  const at = before ?? { left: anchor.x, right: anchor.x, top: anchor.y, bottom: anchor.y, width: 0, height: 0 }
  const place = () => {
    const w = el.offsetWidth, ht = el.offsetHeight, gap = 6, edge = 8
    let x = side === 'right' ? at.right + gap : at.left
    let y = side === 'right' ? at.top : at.bottom + gap
    if (side === 'right' && x + w > innerWidth - edge) x = at.left - w - gap
    if (side === 'below' && y + ht > innerHeight - edge && at.top - ht - gap >= edge) y = at.top - ht - gap
    el.style.left = `${Math.max(edge, Math.min(x, innerWidth - w - edge))}px`
    el.style.top = `${Math.max(edge, Math.min(y, innerHeight - ht - edge))}px`
  }
  place()
  const box = { el, anchor, back: anchor.focus ? anchor : document.activeElement, onclose, place }
  pops.push(box)
  anchor.setAttribute?.('aria-expanded', 'true')
  el.focus({ preventScroll: true })
  return box
}
/** items: `{ label, icon, act, danger, off, on, dot, more: () => items }`, `'-'` for a line, `{ title }` for a heading. */
function menu(anchor, items, opt = {}) {
  const line = (it) => {
    if (!it) return null
    if (it === '-') return h('hr')
    if (it.title) return h('div', { class: 'title' }, it.title)
    return h('button', { type: 'button', role: it.on == null ? 'menuitem' : 'menuitemcheckbox', 'aria-checked': it.on == null ? null : String(it.on), class: it.danger ? 'danger' : '', disabled: it.off, id: it.id, onclick: (e) => {
      if (it.more) return menu(e.currentTarget, it.more(), { inside: true, side: 'right' })
      while (pops.length) closePop()
      it.act()
    } }, it.icon && svg(it.icon, 16), it.dot, h('span', { class: 'gap' }, it.label), it.on && svg('check', 15), it.more && svg('right', 14))
  }
  const box = pop(anchor, items.map(line), { ...opt, cls: 'menu' })
  box.el.setAttribute('role', 'menu')
  box.el.addEventListener('keydown', (e) => {
    const all = [...box.el.querySelectorAll('button:not(:disabled)')]
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (!step || !all.length) return
    e.preventDefault()
    all[(all.indexOf(document.activeElement) + step + all.length) % all.length].focus()
  })
  box.el.querySelector('button:not(:disabled)')?.focus({ preventScroll: true })
  return box
}

const dialogs = []
/**
 * A window over the screen. `draw(box)` gives `{ head, body, foot }`; call `box.redraw()` after a change and `box.close()` to end.
 * `leave()` may refuse to close (return false, or a promise of it).
 */
function dialog(draw, { width = 520, cls = '', label, leave, onclose } = {}) {
  while (pops.length) closePop()
  const back = document.activeElement
  const el = h('div', { class: `dialog ${cls}`, role: 'dialog', 'aria-modal': 'true', 'aria-label': label, tabindex: '-1', style: `--w:${width}px` })
  const cover = h('div', { class: 'cover', onmousedown: (e) => { if (e.target === cover) box.close() } }, el)
  const box = {
    el, cover,
    redraw() {
      const { head, body, foot } = draw(box)
      const at = el.querySelector(':scope > section')?.scrollTop ?? 0
      const focus = holdFocus(el)
      fill(el, head && h('header', {}, head), body instanceof Node && body.dataset.raw != null ? body : h('section', {}, body), foot && h('footer', {}, foot))
      const s = el.querySelector(':scope > section'); if (s) s.scrollTop = at
      focus()
    },
    async close(force = false) {
      if (!force && leave && (await leave()) === false) return false
      const i = dialogs.indexOf(box)
      if (i < 0) return true
      dialogs.splice(i, 1)
      cover.remove()
      onclose?.()
      alive(back)?.focus({ preventScroll: true })
      return true
    },
  }
  byId('covers').append(cover)
  dialogs.push(box)
  box.redraw()
  ;(el.querySelector('[data-focus]') ?? el).focus({ preventScroll: true })
  return box
}
const closeX = (box) => icoBtn('x', t('common.close'), () => box.close(), { size: 18, class: 'close' })
/** Tab stays inside the topmost window. */
addEventListener('keydown', (e) => {
  if (e.key === 'Escape' && !e.isComposing) {
    if (pops.length) { e.stopPropagation(); closePop() } else if (dialogs.length) { e.stopPropagation(); dialogs.at(-1).close() }
    return
  }
  if (e.key !== 'Tab') return
  const root = pops.at(-1)?.el ?? dialogs.at(-1)?.el
  if (!root) return
  const all = [...root.querySelectorAll('button, input, textarea, select, [tabindex="0"]')].filter((x) => !x.disabled && x.offsetParent)
  if (!all.length) return e.preventDefault()
  const out = !root.contains(document.activeElement)
  if (out || (!e.shiftKey && document.activeElement === all.at(-1))) { e.preventDefault(); all[0].focus() } else if (e.shiftKey && (document.activeElement === all[0] || document.activeElement === root)) { e.preventDefault(); all.at(-1).focus() }
})
addEventListener('mousedown', (e) => {
  while (pops.length && !pops.at(-1).el.contains(e.target)) {
    const p = pops.at(-1)
    closePop()
    if (alive(p.anchor?.contains ? p.anchor : null)?.contains(e.target)) { addEventListener('mouseup', eatClick, { capture: true, once: true }); break }
  }
}, true)

let sayTimer
/** A line at the top of the screen, with one thing to do about it: `act: [label, fn]`. */
function say(text, { error = false, act = null, ms = act ? 6000 : 3500 } = {}) {
  clearTimeout(sayTimer)
  const close = () => put('say')
  put('say', h('div', { class: `said${error ? ' error' : ''}` }, svg(error ? 'warn' : 'done', 18), h('span', {}, text), act && btn(act[0], () => { close(); act[1]() }, 'quiet small', { id: 'undo' }), icoBtn('x', t('common.close'), close, { class: 'small', size: 14 })))
  sayTimer = setTimeout(close, ms)
}
const sayError = (e) => say(errorText(e), { error: true, ms: 6000 })
/** `text` with a button that takes back what `token` did. */
const sayUndo = (text, token) => say(text, token ? { act: [t('common.undo'), () => run(async () => { const r = await call('undo', { token }); say(t(r.changed ? 'undo.changed' : 'undo.done')) })] } : {})

/** One change, then what is saved is read again. Gives what `work` gave, or undefined after telling what went wrong. */
async function run(work) {
  let out
  try { out = await work() } catch (e) { sayError(e) }
  await load()
  return out
}

// ---------- dragging ----------
let flying = null
/**
 * Lets `el` be picked up with the pointer. `over(x, y)` gives the place under the pointer (an element) or null when it cannot be
 * dropped there; that place gets the class `over`. `drop(place, x, y)` runs when it is let go there. A press without moving stays a click.
 */
function draggable(el, { over, drop, start }) {
  el.addEventListener('pointerdown', (e) => {
    if (e.button || e.target.closest('input, .icon, .link')) return
    const x0 = e.clientX, y0 = e.clientY, r = el.getBoundingClientRect()
    let copy = null, place = null
    const move = (m) => {
      if (!copy) {
        if (Math.hypot(m.clientX - x0, m.clientY - y0) < 5) return
        while (pops.length) closePop()
        copy = el.cloneNode(true)
        copy.removeAttribute('id')
        copy.classList.add('drag', 'flying')
        copy.style.width = `${r.width}px`
        copy.style.transformOrigin = `${x0 - r.left}px ${y0 - r.top}px`
        document.body.append(copy)
        document.body.classList.add('dragging')
        el.classList.add('gone')
        flying = { stop: () => end(null) }
        start?.()
      }
      m.preventDefault()
      copy.style.left = `${r.left + m.clientX - x0}px`
      copy.style.top = `${r.top + m.clientY - y0}px`
      const next = over(m.clientX, m.clientY)
      if (next !== place) { place?.classList.remove('over'); next?.classList.add('over'); place = next }
      const box = document.elementFromPoint(m.clientX, m.clientY)?.closest('.cal-scroll, .list, .lines, .board')
      if (box) {
        const b = box.getBoundingClientRect()
        if (m.clientY > b.bottom - 36) box.scrollTop += 12
        if (m.clientY < b.top + 60) box.scrollTop -= 12
        const wide = box.closest('.board')
        if (wide) { const w = wide.getBoundingClientRect(); if (m.clientX > w.right - 40) wide.scrollLeft += 12; if (m.clientX < w.left + 40) wide.scrollLeft -= 12 }
      }
    }
    const end = (u) => {
      removeEventListener('pointermove', move)
      removeEventListener('pointerup', end)
      removeEventListener('pointercancel', stop)
      if (!copy) return
      copy.remove()
      document.body.classList.remove('dragging')
      place?.classList.remove('over')
      el.classList.remove('gone')
      flying = null
      if (!u) return
      eatClick()
      if (place) drop(place, u.clientX, u.clientY)
    }
    const stop = () => end(null)
    addEventListener('pointermove', move)
    addEventListener('pointerup', end)
    addEventListener('pointercancel', stop)
  })
}
const under = (x, y, selector) => document.elementsFromPoint(x, y).map((n) => n.closest(selector)).find(Boolean) ?? null
addEventListener('keydown', (e) => { if (e.key === 'Escape' && flying) { e.stopImmediatePropagation(); flying.stop() } }, true)
