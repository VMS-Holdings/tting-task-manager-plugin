// Pieces every screen shares: names, small pictures, windows, the side box and the menu.
let S = null
const U = { tab: 'today', active: true, side: null, wins: [], open: new Set() }
const VIEWS = {}

// ---------- names ----------
const CJK = () => ['ko', 'ja', 'zh-Hans'].includes(lang)
const rankOf = (id) => S.ranks.find((r) => r.id === id) ?? { id, short: id }
const rankFull = (id) => t('rank.' + id)
/** Full names fit a narrow column only where they are short; elsewhere the trade's own short form is shown. */
const rankName = (x) => (CJK() ? rankFull(x.rank) : rankOf(x.rank).short) + (x.seats > 1 ? ` ${x.seat}` : '')
const rankShort = (x) => rankOf(x.rank).short + (x.seats > 1 ? ` ${x.seat}` : '')
const nation = (v) => (!v ? '' : typeof raw('country.' + v) === 'string' ? t('country.' + v) : v)
const STATUS = { aboard: 'sea', planned: 'green', idle: '' }
const statusTag = (s) => h('span', { class: 'tag ' + STATUS[s] }, t('status.' + s))
const LEVEL = { ok: 'green', warn: 'amber', bad: 'red' }
/** One word for what the check of a person's papers found; the worst one counts. */
function checkTag(check, extra = {}) {
  if (!check) return null
  const worst = { ok: 'ok', warn: 'during', bad: check.items.some((i) => i.state === 'before') ? 'before' : 'none' }[check.level]
  return h(extra.onclick ? 'button' : 'span', { class: 'tag ' + LEVEL[check.level], ...extra }, t('check.' + worst))
}
const typeName = (id) => S.types.find((x) => x.id === id)?.name ?? ''

// ---------- pictures ----------
function picture(w, ht, body, cls = '') {
  const span = h('span', { class: 'ico ' + cls, 'aria-hidden': 'true' })
  span.innerHTML = `<svg width="${w}" height="${ht}" viewBox="0 0 ${w} ${ht}" fill="none">${body}</svg>`
  return span
}
const markPicture = () => picture(24, 24, '<rect x="3" y="4" width="8" height="4" fill="var(--b0)"/><rect x="11" y="4" width="7" height="4" fill="var(--b6)"/><rect x="6" y="9.5" width="12" height="4" fill="var(--b5)"/><path d="M1.5 15h21l-3 6h-15z" fill="var(--sea)"/>')
/** A ship with one window for each seat: filled, late or empty. */
function shipPicture(cells) {
  const n = Math.max(cells.length, 1), step = Math.min(9.5, 172 / n), w = 214
  const color = { aboard: 'var(--sea)', late: 'var(--red)', vacant: 'none' }
  const windows = cells.map((c, i) => `<rect x="${(24 + i * step).toFixed(1)}" y="19" width="${(step - 2.6).toFixed(1)}" height="8" rx="1" fill="${color[c.state]}"${c.state === 'vacant' ? ' stroke="var(--amber)" stroke-width="1.4" stroke-dasharray="2 1.4"' : ''}/>`).join('')
  return picture(w, 40, `<path d="M20 14V4h20v10M27 4V1h6v3" fill="var(--hull)"/><path d="M4 14h206l-15 20H14z" fill="var(--hull)"/><rect x="196" y="6" width="2" height="8" fill="var(--hull)"/>${windows}<path d="M0 37q6-4 12 0t12 0 12 0 12 0 12 0 12 0 12 0 12 0 12 0 12 0 12 0 12 0 12 0 12 0 12 0 12 0 12 0 12 0" stroke="var(--water)" stroke-width="2"/>`)
}
const seaPicture = () => picture(260, 130, `
  <circle cx="206" cy="30" r="14" fill="var(--b4)" opacity=".55"/>
  <g class="gull" stroke="var(--ink2)" stroke-width="2" stroke-linecap="round"><path d="M44 36q7-8 12 0 5-8 12 0"/><path d="M80 22q5-6 9 0 4-6 9 0"/></g>
  <g class="boat"><path d="M48 84h168l-20 28H64z" fill="var(--sea)"/><path d="M64 84V60h40v24" fill="var(--hull)"/><path d="M74 60V48h18v12" fill="var(--b6)"/>
  <rect x="112" y="68" width="24" height="16" fill="var(--b0)"/><rect x="138" y="68" width="24" height="16" fill="var(--b3)"/><rect x="164" y="68" width="24" height="16" fill="var(--b1)"/><rect x="125" y="51" width="24" height="16" fill="var(--b5)"/><rect x="151" y="51" width="24" height="16" fill="var(--b2)"/>
  <g fill="var(--on-sea)"><circle cx="76" cy="95" r="3"/><circle cx="90" cy="95" r="3"/><circle cx="104" cy="95" r="3"/></g></g>
  <path d="M10 114q10-7 20 0t20 0 20 0 20 0 20 0 20 0 20 0 20 0 20 0 20 0 20 0 20 0" stroke="var(--water)" stroke-width="4" stroke-linecap="round"/>`)

// ---------- windows ----------
/**
 * One window on top of the others. `make(win)` gives `{ body, foot, bar }` and is called again by `win.draw()`.
 * `dirty()` true asks before the window closes. `title()` and `make` are asked again when the language changes, then `again()` for what `make` only puts in.
 */
function openWin({ title, w = 560, cls = '', flat = false, make, dirty = () => false, onclose, again }) {
  const back = document.activeElement
  const box = h('div', { class: 'win ' + cls, role: 'dialog', 'aria-modal': 'true', 'aria-label': title(), tabindex: -1 })
  box.style.maxWidth = w + 'px'
  const shade = h('div', { class: 'shade', onmousedown: (e) => { if (e.target === shade) win.close() } }, box)
  const win = {
    box, closed: false,
    draw() {
      const scroll = box.querySelector('.body')?.scrollTop ?? 0
      const { body, foot, bar } = make(win)
      keepFocus(box, () => box.replaceChildren(h('header', {}, cls === 'alert' && svg('bell', 18), h('h2', {}, title()), icoBtn('x', t('common.close'), () => win.close())),
        ...[bar && h('div', { class: 'bar' }, bar), h('div', { class: 'body' + (flat ? ' flat' : '') }, body), foot && h('footer', {}, foot)].filter(Boolean)))
      box.querySelector('.body').scrollTop = scroll
    },
    again() { box.setAttribute('aria-label', title()); win.draw(); again?.() },
    async close(force = false) {
      if (win.closed || (!force && dirty() && !await leave())) return false
      win.closed = true
      shade.remove()
      U.wins = U.wins.filter((x) => x !== win)
      U.open.delete(win)
      onclose?.()
      if (back?.isConnected) back.focus()
      return true
    },
  }
  U.wins.push(win)
  U.open.add(win)
  win.draw()
  byId('wins').append(shade)
  box.focus()
  return win
}
const leave = () => confirmAsk(t('leave.title'), t('leave.body'), t('leave.confirm'), true)

/** The box at the right. `make()` gives `{ title, body, foot }`. `reload()` runs when the data changed and nothing here is unsaved. */
function openSide(key, make, { dirty = () => false, reload } = {}) {
  U.side = { key, make, dirty, reload }
  drawSide()
}
/** What the person did here may take away what is open, and needs no word about it. */
function ownDoing() {
  M.quiet = true
  if (U.side) U.side.quiet = true
}
/** What the box shows could not be read again. Removed, it closes, and says so when it was not the person's own doing (`quiet`). */
function sideLost(side, e) {
  if (U.side !== side) return
  const gone = String(e.message).includes('error.gone')
  if (!gone || !side.quiet) sayError(e)
  if (!gone) return
  U.side = null
  drawSide()
  tellPlace()
}
function drawSide() {
  const side = byId('side')
  side.hidden = !U.side
  if (!U.side) return side.replaceChildren()
  tellPlace()
  const { title, body, foot } = U.side.make()
  const scroll = side.dataset.key === U.side.key ? side.querySelector('.body')?.scrollTop : 0
  side.dataset.key = U.side.key
  keepFocus(side, () => side.replaceChildren(h('header', {}, h('h2', { class: 'cut' }, title), icoBtn('x', t('common.close'), closeSide)), h('div', { class: 'body' }, body), ...(foot ? [h('footer', {}, foot)] : [])))
  side.querySelector('.body').scrollTop = scroll
}
async function closeSide() {
  const gone = await leaveSide()
  tellPlace()
  return gone
}
/** The same on the way to something else, which tells its own place. */
async function leaveSide() {
  if (!U.side) return true
  if (U.side.dirty() && !await leave()) return false
  U.side = null
  drawSide()
  for (const row of document.querySelectorAll('tr.on')) row.classList.remove('on')
  return true
}

// ---------- the small menu ----------
let popFrom = null
function closePop() { put('pop'); popFrom?.setAttribute('aria-expanded', 'false'); popFrom = null }
/** items: [label, onclick, { danger, icon }] */
function popMenu(anchor, items) {
  if (popFrom === anchor) return closePop()
  closePop()
  popFrom = anchor
  anchor.setAttribute('aria-expanded', 'true')
  const box = h('div', { role: 'menu' }, items.filter(Boolean).map(([label, onclick, o = {}]) => h('button', { type: 'button', role: 'menuitem', class: 'pick' + (o.danger ? ' danger' : ''), id: o.id, onclick: () => { closePop(); onclick() } }, o.icon && svg(o.icon, 15), label)))
  put('pop', box)
  const a = anchor.getBoundingClientRect()
  box.style.top = Math.min(a.bottom + 4, innerHeight - box.offsetHeight - 8) + 'px'
  box.style.left = Math.max(8, Math.min(a.left, innerWidth - box.offsetWidth - 8)) + 'px'
  box.querySelector('button')?.focus()
}
addEventListener('mousedown', (e) => { if (popFrom && !byId('pop').contains(e.target) && !popFrom.contains(e.target)) closePop() })
addEventListener('keydown', (e) => {
  if (e.key === 'Escape') { popFrom ? (popFrom.focus(), closePop()) : U.wins.length ? U.wins.at(-1).close() : closeSide() }
  const line = e.target.closest?.('button.opens')?.closest('tr') ?? e.target
  if ((e.key === 'ArrowDown' || e.key === 'ArrowUp') && line.matches?.('tr[tabindex], button.pick')) {
    e.preventDefault()
    const all = [...line.parentElement.querySelectorAll('tr[tabindex], button.pick')]
    all[all.indexOf(line) + (e.key === 'ArrowDown' ? 1 : -1)]?.focus()
  }
  if (e.key === 'Enter' && e.target.matches?.('tr[tabindex]')) e.target.click()
  if (e.key === 'Tab' && U.wins.length) {
    const all = [...U.wins.at(-1).box.querySelectorAll('button, input, select, textarea, [tabindex="0"]')].filter((x) => !x.disabled && x.offsetParent)
    const edge = e.shiftKey ? all[0] : all.at(-1)
    if (e.target === edge || !U.wins.at(-1).box.contains(e.target)) { e.preventDefault(); (e.shiftKey ? all.at(-1) : all[0])?.focus() }
  }
})

// ---------- a line that follows the pointer ----------
let tipBox = null
function tip(node, lines) {
  const show = (x, y) => {
    tipBox?.remove()
    tipBox = h('div', { class: 'tipbox' }, lines().map((l) => h('div', {}, l)))
    document.body.append(tipBox)
    tipBox.style.left = Math.min(x + 12, innerWidth - tipBox.offsetWidth - 8) + 'px'
    tipBox.style.top = (y + 18 + tipBox.offsetHeight > innerHeight ? y - tipBox.offsetHeight - 8 : y + 18) + 'px'
  }
  const hide = () => { tipBox?.remove(); tipBox = null }
  node.addEventListener('mousemove', (e) => show(e.clientX, e.clientY))
  node.addEventListener('mouseleave', hide)
  node.addEventListener('click', hide)
  node.addEventListener('focus', () => { if (node.matches(':focus-visible')) { const r = node.getBoundingClientRect(); show(Math.max(r.left, 0), r.bottom - 14) } })
  node.addEventListener('blur', hide)
  return node
}

// ---------- tables ----------
/** cols: [{ w, label, cls }]. A width is a part of the whole up to 40, pixels above; columns without one share what is left. */
function sheet(cols, rows, { cls = '', wide = false } = {}) {
  return h('div', { class: 'sheet ' + cls, tabindex: -1 }, h('table', { class: wide ? 'wide' : '' },
    h('colgroup', {}, cols.map((c) => { const col = h('col', { class: c.cls }); col.style.width = c.w ? c.w + (c.w > 40 ? 'px' : '%') : ''; return col })),
    h('thead', {}, h('tr', {}, cols.map((c) => h('th', { class: c.cls, scope: 'col', title: c.label }, c.label)))),
    h('tbody', {}, rows)))
}
const td = (cls, ...kids) => h('td', { class: cls }, ...kids)
const cutTd = (cls, text, inside = text) => h('td', { class: cls, title: text || null }, inside)
/** The row takes the click wherever it lands and is itself in the tab order. This one is for who presses buttons only: the assistant, a screen reader. */
const rowBtn = (text) => h('button', { type: 'button', class: 'opens', tabindex: -1 }, text)

// ---------- what a change answered ----------
/** `{ key, vars }` of the server as text: its dates and ranks are written for the reader. */
function told({ key, vars = {} }) {
  const shown = Object.fromEntries(Object.entries(vars).map(([k, v]) => [k, k === 'rank' && v ? rankFull(v) : /^\d{4}-\d\d-\d\d$/.test(v) ? d(v) : v ?? t('bad.open_end')]))
  return t(key, shown)
}
/** The line at the bottom after a saved change, with the way back while there is one. */
function savedLine(text, undoToken) {
  ownDoing()
  say(text, undoToken ? { act: [t('common.undo'), () => undo(undoToken)], ms: 8000 } : {})
}
/** Someone else changed or removed the row while it was open. `shown`: [label, value] of what changed. */
/** Without `mine` there is only the way back to what is stored. */
const conflictBox = ({ gone }, shown, { reopen, mine }) => h('div', { class: 'clash', role: 'alert' },
  h('p', { class: 'strong' }, t(gone ? 'conflict.gone' : 'conflict.title')),
  gone ? h('p', { class: 'hint' }, t('conflict.gone_body')) : [h('dl', { class: 'facts' }, shown.map(([label, value]) => [h('dt', {}, label), h('dd', {}, value || '–')])), h('div', { class: 'set' }, btn(t('conflict.reopen'), reopen, 'small'), mine && btn(t('conflict.mine'), mine, 'small accent'))])
const errorLine = (error) => error && h('p', { class: 'wrong', role: 'alert' }, told(error))

// ---------- files ----------
/** The app copies a file of the data folder to the downloads folder. Outside the app nobody answers, so the wait ends by itself. */
async function saveFile(file) {
  await Promise.race([request('save_file', { file }), new Promise((done) => setTimeout(done, 6000))])
}
const CHUNK = 600 * 1024
/** Sends one file to the plugin in pieces and gives its token. */
async function sendFile(file) {
  const bytes = new Uint8Array(await file.arrayBuffer())
  let token = null
  for (let at = 0; at === 0 || at < bytes.length; at += CHUNK) {
    const part = bytes.subarray(at, at + CHUNK)
    let text = ''
    for (let i = 0; i < part.length; i += 8192) text += String.fromCharCode(...part.subarray(i, i + 8192))
    token = (await call('upload', { token, name: file.name, data: btoa(text), last: at + CHUNK >= bytes.length })).token
  }
  return token
}
