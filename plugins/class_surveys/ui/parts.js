// The pieces every screen is made of: the five states, the ring, fields with dates, panels from the right and tooltips.
const STATES = ['overdue', 'soon', 'due', 'later', 'none']
// Drawn for this plugin: each state has its own outline, so it can be told without its color.
const STATE_PICS = {
  overdue: '<rect x="1.5" y="1.5" width="15" height="15" rx="2.5" fill="currentColor"/><path d="M9 5v4.6M9 12.6v.1" stroke="var(--card)" stroke-width="2"/>',
  soon: '<path d="M9 1.9 17 16H1Z" fill="currentColor" stroke="currentColor" stroke-width="1.4"/><path d="M9 7v4M9 13.6v.1" stroke="var(--card)" stroke-width="1.8"/>',
  due: '<circle cx="9" cy="9" r="7.2" stroke="currentColor" stroke-width="1.6"/><path d="M9 5v4.3l2.8 1.6" stroke="currentColor" stroke-width="1.6"/>',
  later: '<circle cx="9" cy="9" r="7.2" stroke="currentColor" stroke-width="1.6"/><path d="m5.8 9.2 2.2 2.2 4.2-4.6" stroke="currentColor" stroke-width="1.6"/>',
  none: '<circle cx="9" cy="9" r="7.2" stroke="currentColor" stroke-width="1.6"/><path d="M6 9h6" stroke="currentColor" stroke-width="1.6"/>',
}
/** A picture alone needs its name for screen readers; beside its word it does not. */
function statePic(state, { size = 18, named = false } = {}) {
  const el = h('span', { class: `state s-${state}`, ...(named ? { role: 'img', 'aria-label': t(`state.${state}`), title: t(`state.${state}`) } : { 'aria-hidden': 'true' }) })
  el.innerHTML = `<svg width="${size}" height="${size}" viewBox="0 0 18 18" fill="none" stroke-linecap="round" stroke-linejoin="round">${STATE_PICS[state]}</svg>`
  return el
}
const stateWord = (state) => h('span', { class: 'with-pic' }, statePic(state), t(`state.${state}`))
const leftText = (left) => left == null ? '' : left < 0 ? t('left.past', { n: -left }) : t('left.days', { n: left })
/** Colors the days left by themselves: a certificate can be overdue for a survey long before it ends. */
const leftClass = (left) => (left == null ? '' : left < 0 ? 't-overdue' : left <= (S?.soon ?? 30) ? 't-soon' : 't-later')
const itemTitle = (i) => i.cert_name ? t('item.full', { cert: i.cert_name, item: i.name }) : i.name
const whose = (x) => x.vessel == null ? x.vessel_name || t('common.company') : x.vessel_name

// ---------- the ring ----------
let ringDrawn = false
function ring(counts, total, onpick) {
  const R = 49, LEN = 2 * Math.PI * R
  const some = STATES.filter((s) => counts[s] > 0)
  const gap = some.length > 1 ? 1.5 : 0
  let from = 0
  const arcs = some.map((s) => {
    const part = counts[s] / total * LEN
    const len = Math.max(part - gap, 1)
    const a = `<circle class="arc r-${s}" data-state="${s}" tabindex="0" role="button" cx="58" cy="58" r="${R}" stroke-dasharray="${len} ${LEN - len}" stroke-dashoffset="${-from}" style="--len:${len};--rest:${LEN - len}"/>`
    from += part
    return a
  })
  const el = h('div', { class: 'ring' + (ringDrawn ? '' : ' drawing'), role: 'group', 'aria-label': t('home.ring', { n: total }) })
  el.innerHTML = `<svg width="116" height="116" viewBox="0 0 116 116" fill="none"><circle class="track" cx="58" cy="58" r="${R}"/><g transform="rotate(-90 58 58)">${arcs.join('')}</g></svg>`
  el.append(h('div', { class: 'ring-mid', 'aria-hidden': 'true' }, h('b', {}, comma(total)), h('span', {}, t('home.vessels', { n: total }))))
  for (const a of el.querySelectorAll('.arc')) {
    const s = a.dataset.state, words = t('state.slice', { state: t(`state.${s}`), n: counts[s] })
    a.setAttribute('aria-label', words)
    const show = (e) => { el.classList.add('picking'); a.classList.add('on'); tip(words, e.type === 'focus' ? el : e) }
    const hide = () => { el.classList.remove('picking'); a.classList.remove('on'); tip() }
    a.addEventListener('mousemove', show); a.addEventListener('focus', show)
    a.addEventListener('mouseleave', hide); a.addEventListener('blur', hide)
    a.addEventListener('click', () => { hide(); onpick(s) })
    a.addEventListener('keydown', (e) => { if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); hide(); onpick(s) } })
  }
  ringDrawn = true
  return el
}

// ---------- tooltips ----------
/** `at` is a mouse event or an element. Without text it goes away. */
function tip(text, at) {
  const box = byId('tip')
  box.hidden = !text
  if (!text) return
  box.replaceChildren(...(Array.isArray(text) ? text : [text]).map((x) => h('div', {}, x)))
  const r = at instanceof Element ? at.getBoundingClientRect() : null
  const x = r ? r.left + r.width / 2 : at.clientX, y = r ? r.bottom - 8 : at.clientY + 16
  const w = box.offsetWidth, tall = box.offsetHeight
  box.style.left = `${Math.max(8, Math.min(innerWidth - w - 8, x - w / 2))}px`
  box.style.top = `${y + tall > innerHeight - 8 ? Math.max(8, y - tall - 28) : y}px`
}

// ---------- days ----------
const DAY = 86400000
const dayMs = (d) => Date.parse(`${d}T00:00:00Z`)
const isoDay = (ms) => new Date(ms).toISOString().slice(0, 10)
const between = (a, b) => Math.round((dayMs(b) - dayMs(a)) / DAY)
/** Moves by months; a day that is not there becomes the last of its month. */
function addMonths(d, n) {
  const [y, m, day] = d.split('-').map(Number)
  const first = new Date(Date.UTC(y, m - 1 + n, 1))
  const last = new Date(Date.UTC(first.getUTCFullYear(), first.getUTCMonth() + 1, 0)).getUTCDate()
  return isoDay(Date.UTC(first.getUTCFullYear(), first.getUTCMonth(), Math.min(day, last)))
}
/** `20270615`, `2027.6.15` and `2027/06/15` are days too. Null when it is not one. */
function readDay(text) {
  const m = /^\s*(\d{4})\D?(\d{1,2})\D?(\d{1,2})\D?\s*$/.exec(text)
  if (!m) return null
  const d = `${m[1]}-${m[2].padStart(2, '0')}-${m[3].padStart(2, '0')}`
  const ms = dayMs(d)
  return Number.isFinite(ms) && isoDay(ms) === d ? d : null
}
const monthWord = (ms, long = true) => new Intl.DateTimeFormat(lang, { timeZone: 'UTC', year: 'numeric', month: long ? 'long' : 'short' }).format(ms)

/**
 * A day as `2026-12-04` in every language, typed or picked. `onchange` gets the day, `''`, or null when it is not a day.
 * The arrow down opens the calendar for the keys.
 */
function dateBox(value, onchange, extra = {}) {
  const open = (keys) => calendar(box, readDay(input.value) || today(), (d) => { input.value = d; done() }, keys)
  const input = h('input', { class: 'day', inputmode: 'numeric', autocomplete: 'off', placeholder: 'YYYY-MM-DD', maxlength: 12, ...extra, value: value ?? '', onkeydown: (e) => { if (e.key === 'ArrowDown') { e.preventDefault(); open(true) } } })
  const done = () => {
    const d = input.value.trim() ? readDay(input.value) : ''
    if (d) input.value = d
    input.toggleAttribute('aria-invalid', d === null)
    onchange(d, input.value)
  }
  input.addEventListener('change', done)
  const box = h('span', { class: 'daybox' }, input, icoBtn('calendar', t('common.calendar'), () => open(false), { tabindex: '-1', disabled: extra.disabled, onmousedown: (e) => e.preventDefault() }))
  return box
}
let closeCalendar = null
/** When it goes away `at` hears `calendar`. With `keys` the arrows walk over the days. */
function calendar(at, start, pick, keys = false) {
  closeCalendar?.()
  let day = start
  const box = h('div', { id: 'calendar', role: 'dialog', 'aria-label': t('common.calendar') })
  const close = () => {
    closeCalendar = null
    removeEventListener('pointerdown', outside, true); removeEventListener('keydown', key, true)
    if (box.contains(document.activeElement) || keys) at.querySelector('input')?.focus()
    box.remove()
    at.dispatchEvent(new CustomEvent('calendar', { bubbles: true }))
  }
  closeCalendar = close
  const outside = (e) => { if (!box.contains(e.target)) { keys = false; close() } }
  const key = (e) => {
    const step = { ArrowLeft: -1, ArrowRight: 1, ArrowUp: -7, ArrowDown: 7 }[e.key], page = { PageUp: -1, PageDown: 1 }[e.key]
    if (e.key === 'Escape' || e.key === 'Tab') { e.stopPropagation(); e.preventDefault(); keys = true; close() }
    if (!keys || !(step || page)) return
    e.stopPropagation(); e.preventDefault()
    day = step ? isoDay(dayMs(day) + step * DAY) : addMonths(day, page)
    draw()
  }
  const draw = () => {
    const first = dayMs(`${day.slice(0, 7)}-01`), date = new Date(first)
    const lead = (date.getUTCDay() + 6) % 7
    const days = new Date(Date.UTC(date.getUTCFullYear(), date.getUTCMonth() + 1, 0)).getUTCDate()
    const move = (n) => { day = addMonths(day, n); draw() }
    const week = Array.from({ length: 7 }, (_, i) => new Intl.DateTimeFormat(lang, { weekday: 'narrow', timeZone: 'UTC' }).format(Date.UTC(2024, 0, 1 + i)))
    box.replaceChildren(
      h('div', { class: 'cal-head' }, icoBtn('left', t('schedule.prev'), () => move(-1)), h('b', { 'aria-live': 'polite' }, monthWord(first)), icoBtn('right', t('schedule.next'), () => move(1))),
      h('div', { class: 'cal-days' }, week.map((w) => h('span', { 'aria-hidden': 'true' }, w)), Array.from({ length: lead }, () => h('i')),
        Array.from({ length: days }, (_, i) => { const d = isoDay(first + i * DAY); return h('button', { type: 'button', class: (d === start ? 'on ' : '') + (d === today() ? 'now' : ''), 'aria-pressed': d === start, 'aria-current': d === today() ? 'date' : null, 'aria-label': d, tabindex: d === day ? '0' : '-1', onclick: () => { close(); pick(d) } }, String(i + 1)) })))
    if (keys) box.querySelector('[tabindex="0"]').focus({ preventScroll: true })
  }
  document.body.append(box)
  draw()
  const r = at.getBoundingClientRect()
  box.style.left = `${Math.max(8, Math.min(innerWidth - box.offsetWidth - 8, r.left))}px`
  box.style.top = `${r.bottom + box.offsetHeight + 8 > innerHeight ? Math.max(8, r.top - box.offsetHeight - 4) : r.bottom + 4}px`
  addEventListener('pointerdown', outside, true)
  addEventListener('keydown', key, true)
}

// ---------- fields ----------
/** `bad` is a locale key such as `bad.date`. `wide` takes the whole row of `.fields`. */
let fieldNo = 0
function field(label, control, { hint, bad, wide = false, need = false } = {}) {
  const at = control.matches?.('input, select, textarea') ? control : control.querySelector?.('input, select, textarea')
  const id = (bad || hint) && `about-${++fieldNo}`
  if (at) { at.toggleAttribute('aria-invalid', !!bad); at.setAttribute('aria-label', label); if (id) at.setAttribute('aria-describedby', id); if (need) at.setAttribute('aria-required', 'true') }
  return h('label', { class: 'field' + (wide ? ' wide' : '') }, h('span', { class: 'label' }, label, need && h('i', { class: 'need', 'aria-hidden': 'true' }, '*')), control, bad ? h('span', { class: 'bad', id }, t(bad)) : hint && h('span', { class: 'hint', id }, hint))
}
const input = (value, oninput, extra = {}) => h('input', { autocomplete: 'off', ...extra, value: value ?? '', oninput: (e) => oninput(e.target.value) })
const area = (value, oninput, extra = {}) => h('textarea', { rows: 3, ...extra, value: value ?? '', oninput: (e) => oninput(e.target.value) })
/** One of a few, as joined buttons. */
const pickOne = (value, options, onpick, label) => h('div', { class: 'seg', role: 'group', 'aria-label': label }, options.map(([v, text]) => h('button', { type: 'button', 'aria-pressed': String(v === value), onclick: () => onpick(v) }, text)))
const chip = (text, onclick, on, extra = {}) => h('button', { type: 'button', class: 'chip', 'aria-pressed': String(!!on), onclick, ...extra }, text)

// ---------- panels ----------
const panels = []
/**
 * A sheet from the right. `draw(p)` gives `{ title, body, foot }` and is called again by `p.redraw()`. Set `p.dirty` when
 * something is not saved: closing asks first. `p.close(true)` does not ask.
 */
function openPanel({ width = 520, draw, onclose, name }) {
  // A click does not move the focus onto a button in this engine, so the button pressed last stands in.
  const held = document.activeElement, back = !held?.matches(CONTROLS) && lastPressed?.isConnected ? lastPressed : held
  const from = back?.closest('.panel') ?? byId('app')
  const where = from.contains(back) && placeOf(from, back)
  const el = h('aside', { class: 'panel', tabindex: '-1', role: 'dialog', 'aria-modal': 'true', style: `--w:${width}px`, 'data-panel': name ?? '' })
  const scrim = h('div', { class: 'scrim', onclick: () => p.close() })
  const p = {
    el, dirty: false,
    redraw() {
      const { title, sub, body, foot } = draw(p)
      el.setAttribute('aria-label', title)
      redraw(el,
        h('header', {}, h('div', {}, h('h2', {}, title), sub && h('p', { class: 'hint' }, sub)), icoBtn('x', t('common.close'), () => p.close(), { class: 'close' })),
        h('div', { class: 'panel-body' }, body), foot && h('footer', {}, foot))
    },
    async close(sure = false) {
      if (!sure && p.dirty && !(await confirmAsk(t('common.leave_title'), t('common.leave_body'), t('common.leave'), true))) return false
      const i = panels.indexOf(p)
      if (i < 0) return true
      panels.splice(i, 1)
      placeSay()
      el.classList.add('leaving'); scrim.classList.add('leaving')
      setTimeout(() => { el.remove(); scrim.remove() }, matchMedia('(prefers-reduced-motion: reduce)').matches ? 0 : 200)
      const to = back?.isConnected ? back : where && atPlace(from, where)
      ;(to ?? byId('view')).focus({ preventScroll: true })
      onclose?.()
      return true
    },
  }
  panels.push(p)
  byId('panels').append(scrim, el)
  placeSay()
  // One tick later, so that `draw` may use what its caller defines below.
  queueMicrotask(() => { p.redraw(); (el.querySelector('[data-first]') ?? el.querySelector('.close')).focus({ preventScroll: true }); placeSay() })
  return p
}
/** What an open panel shows cannot be read any more: the panel goes, and says why unless the person's own change did it. That one has its undo on the screen. */
const leavePanel = async (p, e, own) => { await p.close(true); if (!own && !changing) sayError(e) }
addEventListener('keydown', (e) => {
  const p = panels.at(-1)
  if (e.key === 'Escape' && p && !composing(e)) { e.preventDefault(); p.close() }
  if (e.key !== 'Tab' || e.defaultPrevented) return
  // The engine's own tab key skips buttons, and so would walk out of a panel.
  const all = [...(p?.el ?? document).querySelectorAll('button, input, select, textarea, summary, [tabindex="0"]')].filter((x) => !x.disabled && x.tabIndex >= 0 && x.offsetParent)
  const at = document.activeElement, i = all.indexOf(at), n = all.length
  let next = i + (e.shiftKey ? -1 : 1)
  if (i < 0) {
    const after = all.findIndex((x) => at !== document.body && at.compareDocumentPosition(x) & Node.DOCUMENT_POSITION_FOLLOWING)
    next = after < 0 ? (e.shiftKey ? n - 1 : 0) : e.shiftKey ? after - 1 : after
  }
  if (!p && !all[next]) return
  e.preventDefault()
  const to = all[(next + n) % n], root = p?.el ?? byId('app'), where = to && root.contains(to) && placeOf(root, to)
  to?.focus()
  // Leaving a box may draw the page again, and then the control to go to is another one.
  if (to && !to.isConnected && where) atPlace(root, where)?.focus()
})

// ---------- a menu under a button ----------
/** `items`: `[label, onpick, { danger }]`. */
function menu(at, items) {
  byId('menu')?.remove()
  const close = () => { box.remove(); removeEventListener('pointerdown', outside, true); removeEventListener('keydown', key, true) }
  const outside = (e) => { if (!box.contains(e.target)) close() }
  const key = (e) => {
    const all = [...box.children], i = all.indexOf(document.activeElement)
    if (e.key === 'Escape') { e.stopPropagation(); e.preventDefault(); close(); at.focus() }
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); all.at((i + (e.key === 'ArrowDown' ? 1 : -1)) % all.length)?.focus() }
  }
  const box = h('div', { id: 'menu', role: 'menu' }, items.filter(Boolean).map(([label, pick, { danger } = {}]) => h('button', { type: 'button', role: 'menuitem', class: danger ? 'danger' : '', onclick: () => { close(); pick() } }, label)))
  document.body.append(box)
  const r = at.getBoundingClientRect()
  box.style.left = `${Math.max(8, Math.min(innerWidth - box.offsetWidth - 8, r.right - box.offsetWidth))}px`
  box.style.top = `${r.bottom + box.offsetHeight + 8 > innerHeight ? r.top - box.offsetHeight - 4 : r.bottom + 4}px`
  box.firstChild?.focus()
  addEventListener('pointerdown', outside, true)
  addEventListener('keydown', key, true)
}
/** Nothing here yet: a line and one thing to do. */
const nothing = (text, ...acts) => h('div', { class: 'nothing' }, h('p', {}, text), acts.length > 0 && h('div', { class: 'acts' }, acts))

// ---------- saving a panel ----------
/**
 * What a panel edits. `now` is on the screen, `base` is what was read. `send` saves it and copes with the three answers that are not
 * a yes: a field that is wrong, a question to ask first, and a record that changed meanwhile. `show` says a value in words.
 */
function editing(p, record, label, show = (k, v) => shownValue(v)) {
  const f = {
    base: { ...record }, now: { ...record }, typed: {}, bad: {}, conflict: null, busy: false,
    set(k, v, redraw = false) { f.now[k] = v; delete f.bad[k]; delete f.typed[k]; p.dirty = true; if (redraw) p.redraw() },
    async send(method, args, sure = false) {
      if (f.busy) return null
      f.busy = true
      try {
        const out = await call(method, { ...args, id: f.now.id ?? null, rev: f.now.rev ?? null, sure })
        if (out.bad) { f.bad = Object.fromEntries(out.bad.map((b) => [b.field, b.key])); p.redraw(); p.el.querySelector('[aria-invalid]')?.focus(); return null }
        if (out.ask) {
          f.busy = false
          return await confirmAsk(t('ask.title'), out.ask.map((a) => t(a.key, a.vars ?? {})).join('\n'), t('ask.go')) ? f.send(method, args, true) : null
        }
        if (out.conflict) { f.conflict = out.conflict; p.redraw(); p.el.querySelector('.panel-body').scrollTop = 0; return null }
        p.dirty = false
        return out
      } catch (e) { sayError(e); return null } finally { f.busy = false }
    },
    /** What to show on top when somebody else changed the same record. */
    notice() {
      const c = f.conflict
      if (!c) return null
      if (c.gone) return h('div', { class: 'note-line warn', role: 'alert' }, svg('warn'), h('div', {}, t('conflict.gone'), h('div', { class: 'acts' }, !c.closed && btn(t('conflict.again'), () => { f.now.id = null; f.now.rev = null; f.conflict = null; p.redraw() }, 'small'), btn(t('common.close'), () => p.close(true), 'small'))))
      const changed = Object.keys(c.now).filter((k) => label(k) && JSON.stringify(c.now[k]) !== JSON.stringify(f.base[k]))
      return h('div', { class: 'note-line warn', role: 'alert' }, svg('warn'), h('div', {}, h('b', {}, t('conflict.title')), changed.map((k) => h('div', {}, t('conflict.field', { name: label(k), value: show(k, c.now[k]) }))),
        h('div', { class: 'acts' }, btn(t('conflict.take'), () => {
          for (const k of Object.keys(c.now)) if (JSON.stringify(f.now[k]) === JSON.stringify(f.base[k])) f.now[k] = c.now[k]
          f.base = { ...c.now }
          f.now.rev = c.now.rev
          f.conflict = null
          p.redraw()
        }, 'small', { id: 'take' }))))
    },
  }
  return f
}
const shownValue = (v) => (v == null || v === '' ? t('common.none') : Array.isArray(v) ? v.map((x) => x?.name ? itemTitle(x) : String(x?.text ?? x)).join(', ') : String(v))
/** What goes with a deletion, as a sentence of its own: the app's dialog shows line breaks as spaces. */
function goesWith(look, kinds) {
  const list = kinds.filter((k) => look[k] > 0).map((k) => t(`card.n_${k}`, { n: look[k] }))
  return list.length > 0 && t('card.gone', { list: list.join(/^(ja|zh)/.test(lang) ? '、' : ', ') })
}
/** Files are dropped on it or picked. `onfiles` gets what the plugin's folder holds: `[{ path, name, size }]`. */
function dropZone(words, onfiles, { accept = '' } = {}) {
  const pick = h('input', { type: 'file', multiple: true, accept, hidden: true, onchange: () => { take(pick.files); pick.value = '' } })
  const zone = h('div', { class: 'drop' }, svg('upload', 20), h('span', {}, words), btn(t('read.choose'), () => pick.click(), 'small'), pick)
  const take = async (files) => {
    if (!files.length) return
    zone.classList.add('busy')
    try { onfiles(await takeFiles(files)) } catch (e) { sayError(e) } finally { zone.classList.remove('busy') }
  }
  zone.addEventListener('dragover', (e) => { e.preventDefault(); zone.classList.add('over') })
  zone.addEventListener('dragleave', () => zone.classList.remove('over'))
  zone.addEventListener('drop', (e) => { e.preventDefault(); zone.classList.remove('over'); take(e.dataTransfer.files) })
  zone.taken = onfiles
  return zone
}
/** The app takes a file dropped on the frame itself and only tells where it put it. */
function droppedByApp(items) {
  const zone = panels.at(-1)?.el.querySelector('.drop')
  if (zone) zone.taken(items); else openRead({ files: items })
}
const sizeText = (n) => (n < 1048576 ? `${comma(Math.max(1, Math.round(n / 1024)))} KB` : `${comma(Math.round(n / 104857.6) / 10)} MB`)
async function copyText(text) {
  try { await navigator.clipboard.writeText(text) } catch {
    const box = h('textarea', { class: 'sr' }); box.value = text; document.body.append(box); box.select(); document.execCommand('copy'); box.remove()
  }
  say(t('common.copied'))
}
