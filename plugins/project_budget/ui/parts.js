// The pieces every screen is made of: amounts, the bar, fields that open a list, the side, the window, and saving.
// Each tab: what it reads and what it draws. `main.js` runs them.
const SCREENS = { report: null, budget: null, changes: null, orders: null, spends: null }
const screen = (name, parts) => { SCREENS[name] = parts }

let S = null
const U = { project: null, year: null, tab: 'report', active: true, guard: null }

// ---------- amounts: whole hundredths of the currency ----------
const digits = () => S?.currency?.digits ?? 0
const money = (v) => new Intl.NumberFormat(lang, { minimumFractionDigits: v % 100 ? 2 : 0, maximumFractionDigits: 2 }).format(v / 100)
const signed = (v) => (v > 0 ? '+' : '') + money(v)
/** An amount in a table: nothing is a pale dash, below zero is red. */
const cash = (v, { sign = false } = {}) => v ? h('span', { class: v < 0 ? 'neg' : null }, sign ? signed(v) : money(v)) : h('span', { class: 'zero' }, '–')
const symbol = () => new Intl.NumberFormat(lang, { style: 'currency', currency: S?.currency?.code || 'KRW', currencyDisplay: 'narrowSymbol', maximumFractionDigits: 0 }).formatToParts(0).find((p) => p.type === 'currency')?.value ?? ''
const rateText = (r) => r == null ? '-' : r > 10000 ? t('money.over_max') : new Intl.NumberFormat(lang, { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(r / 10) + '%'
const UNITS = { 천: 1e3, 千: 1e3, 만: 1e4, 万: 1e4, 萬: 1e4, 억: 1e8, 亿: 1e8, 億: 1e8 }
/** "1,200", "1200만", "1억 2천만", "1.2억" as hundredths. Empty is 0, what is not an amount is NaN. */
function readMoney(text) {
  let s = String(text ?? '').normalize('NFKC').replace(/[\s₩$€¥원円元]|R\$|CN¥|JP¥/g, '').replace(/−/g, '-')
  if (!s) return 0
  const minus = /^-/.test(s)
  s = s.replace(/^[+-]/, '')
  if (/[천千만万萬억亿億]/.test(s)) {
    if (!/^([\d.,]+[천千]?[만万萬억亿億]?)+$/.test(s)) return NaN
    let sum = 0
    for (const [, n, a, b] of s.matchAll(/([\d.,]+)([천千]?)([만万萬억亿億]?)/g)) sum += Number(n.replace(/,/g, '')) * (UNITS[a] ?? 1) * (UNITS[b] ?? 1)
    return Number.isFinite(sum) ? Math.round(sum * 100) * (minus ? -1 : 1) : NaN
  }
  const point = ['es', 'fr', 'pt-BR'].includes(lang) ? ',' : '.'
  const group = point === ',' ? '.' : ','
  const m = new RegExp(`^(\\d{1,3}(?:\\${group}\\d{3})+|\\d+)(?:\\${point}(\\d{0,2}))?$`).exec(s)
  if (!m || (m[2] && Number(m[2]) && !digits())) return NaN
  const v = Number(m[1].replaceAll(group, '')) * 100 + Number((m[2] ?? '').padEnd(2, '0'))
  return Number.isSafeInteger(v) ? (minus ? -v : v) : NaN
}
const plainMoney = (v) => v ? money(v) : ''
/** Commas come by themselves when the field is left. `onvalue` gets hundredths, NaN when it is not an amount. */
function moneyInput(value, onvalue, props = {}) {
  const el = h('input', { class: 'in num', inputmode: 'decimal', autocomplete: 'off', value: plainMoney(value), ...props,
    oninput: () => { const v = readMoney(el.value); el.setAttribute('aria-invalid', Number.isNaN(v)); onvalue(v) },
    onblur: () => { const v = readMoney(el.value); if (!Number.isNaN(v)) el.value = plainMoney(v) } })
  return el
}

// ---------- days ----------
const day = (d) => new Intl.DateTimeFormat(lang, { dateStyle: 'medium', timeZone: 'UTC' }).format(new Date(d + 'T00:00:00Z'))
const shortDay = (d) => d.slice(5).replace('-', '.')
const yearName = (year, start = 1) => start === 1 ? t('top.year_n', { year: String(year) }) : `${year}.${start}~${year + 1}.${start - 1}`

// ---------- names ----------
const projectOf = (id) => S.projects.find((p) => p.id === id)
const fundOf = (id) => S.funds.find((f) => f.id === id)
const accountOf = (id) => S.accounts.find((a) => a.id === id)
function pathOf(id) { const up = []; for (let a = accountOf(id); a; a = accountOf(a.parent)) up.unshift(a.name); return up }
const cellName = (x, { project = true } = {}) => [project && projectOf(x.project)?.name, accountOf(x.account)?.name, fundOf(x.fund)?.name].filter(Boolean).join(' · ')

// ---------- the bar: spent, ordered, left; what goes over is hatched red after a line ----------
function meter(budget, spent, open, mini = false) {
  const s = Math.max(0, spent), whole = Math.max(budget, s + open)
  const pc = (v) => (whole > 0 ? Math.min(100, Math.max(0, v) / whole * 100) : 0).toFixed(2) + '%'
  const over = s + open - budget
  return h('div', { class: 'meter' + (mini ? ' mini' : ''), 'aria-hidden': 'true' }, whole > 0 && [
    h('i', { class: 's', style: `width:${pc(s)}` }), h('i', { class: 'o', style: `width:${pc(open)}` }), h('i', { class: 'l', style: `width:${pc(budget - s - open)}` }),
    over > 0 && [h('i', { class: 'x', style: `width:${pc(over)}` }), h('i', { class: 'cut', style: `left:${pc(budget)}` })]])
}

// ---------- small things ----------
const seg = (label, options, value, onpick) => h('div', { class: 'seg', role: 'group', 'aria-label': label }, options.filter(Boolean).map(([v, text, id]) => h('button', { type: 'button', id, 'aria-pressed': String(v === value), onclick: () => v !== value && onpick(v) }, text)))
const tag = (text, cls = '') => h('span', { class: 'tag ' + cls }, text)
const one = (text, cls = '') => h('span', { class: 'one ' + cls, title: text }, text)

// ---------- lists that open ----------
let popNow = null
function closePop() { popNow?.el.remove(); const from = popNow?.from; popNow = null; return from }
/** `items`: [{ label, sub, value, on, danger, head, indent }]. A head is shown and cannot be picked. */
function openPop(from, items, onpick, { search = null } = {}) {
  if (closePop() === from) return
  const list = h('div', { class: 'items', role: 'listbox' })
  let at = -1, shown = []
  const fill = (q = '') => {
    const low = q.trim().toLowerCase()
    shown = low ? items.filter((i) => !i.head && `${i.label} ${i.sub ?? ''}`.toLowerCase().includes(low)) : items
    at = shown.findIndex((i) => i.on)
    list.replaceChildren(...(shown.length ? shown.map((i) => h('button', { class: 'item' + (i.danger ? ' danger' : ''), type: 'button', role: 'option', disabled: i.head || i.disabled, 'aria-selected': i.on ? 'true' : null, style: !low && i.indent ? `padding-left:${9 + i.indent * 14}px` : null, onclick: () => { closePop(); from.focus?.(); onpick(i.value) } }, one(i.label), i.sub && h('span', { class: 'hint num' }, i.sub))) : [h('p', { class: 'hint', style: 'padding:6px 9px' }, t('field.no_match'))]))
  }
  const move = (by) => {
    const can = [...list.children].filter((b) => !b.disabled && b.tagName === 'BUTTON')
    if (!can.length) return
    at = (Math.max(-1, can.findIndex((b) => b.classList.contains('at'))) + by + can.length) % can.length
    can.forEach((b, n) => b.classList.toggle('at', n === at))
    can[at].scrollIntoView({ block: 'nearest' })
  }
  const box = search && h('input', { class: 'in', placeholder: search, 'aria-label': search, oninput: () => fill(box.value) })
  const el = h('div', { class: 'pop', tabindex: -1, onkeydown: (e) => {
    if (e.isComposing) return
    if (e.key === 'ArrowDown' || e.key === 'ArrowUp') { e.preventDefault(); move(e.key === 'ArrowDown' ? 1 : -1) }
    if (e.key === 'Enter' && e.target.tagName !== 'BUTTON') { e.preventDefault(); (list.querySelector('.at') ?? list.querySelector('button:not(:disabled)'))?.click() }
    if (e.key === 'Escape') { e.stopPropagation(); closePop(); from.focus?.() }
  } }, box, list)
  fill()
  document.body.append(el)
  const r = from.getBoundingClientRect(), w = Math.max(r.width, el.offsetWidth)
  el.style.minWidth = `${Math.min(r.width, 340)}px`
  el.style.left = `${Math.max(8, Math.min(r.left, innerWidth - w - 8))}px`
  const below = innerHeight - r.bottom - 12
  if (below < el.offsetHeight && r.top > below) el.style.bottom = `${innerHeight - r.top + 4}px`
  else el.style.top = `${r.bottom + 4}px`
  el.style.maxHeight = `${Math.min(300, Math.max(below, r.top - 12))}px`
  popNow = { el, from }
  ;(box || el).focus()
  list.querySelector('[aria-selected=true]')?.scrollIntoView({ block: 'nearest' })
}
addEventListener('pointerdown', (e) => { if (popNow && !popNow.el.contains(e.target) && !popNow.from.contains(e.target)) closePop() }, true)
addEventListener('resize', closePop)
/** A field that shows what is picked and opens the list. `items` may be a function, asked when it opens. */
const pickField = ({ id, text, empty, items, onpick, search, label, disabled, bad }) => {
  const el = h('button', { type: 'button', class: 'in pickf' + (text ? '' : ' none'), id, disabled, 'aria-label': `${label}: ${text || empty}`, 'aria-haspopup': 'listbox', 'aria-invalid': bad ? 'true' : null, onclick: () => openPop(el, typeof items === 'function' ? items() : items, onpick, { search }) }, one(text || empty), svg('down', 13))
  return el
}
const projectItems = (on) => S.projects.map((p) => ({ label: p.name, value: p.id, on: p.id === on }))
const fundItems = (on) => S.funds.map((f) => ({ label: f.name, value: f.id, on: f.id === on }))
/** The tree of items; only the lowest can be picked, unless `any`. */
const accountItems = (on, { side = 'out', any = false } = {}) => S.accounts.filter((a) => a.side === side).map((a) => ({ label: a.name, value: a.id, on: a.id === on, head: !a.leaf && !any, indent: a.depth - 1 }))

// ---------- the side ----------
let sideNow = null
/** `load` gives the data, `draw(data)` the parts: { path, title, body, foot }. It is read again after every change. */
async function openSide(side) {
  sideNow = side
  await drawSide()
}
async function drawSide() { (await readSide())?.() }
const isGone = (e) => String(e?.message ?? e).includes('error.gone')
/** Reads the side and gives what draws it. What is not there any more closes; when the reading fails, what was seen stays. */
async function readSide(outside = false) {
  const mine = sideNow
  if (!mine) return null
  try { mine.data = await mine.load?.() } catch (e) {
    return () => {
      if (sideNow !== mine) return
      if (!mine.drawn || isGone(e)) closeSide()
      else { owed = true; paintSide(mine) }
      if (!mine.drawn || !isGone(e)) sayError(e)
      else if (outside) say(t('error.gone'), { error: true })
    }
  }
  return () => { if (sideNow === mine) paintSide(mine) }
}
function paintSide(mine) {
  const p = mine.draw(mine.data), first = !mine.drawn
  mine.drawn = true
  const el = h('aside', { class: 'side', id: 'side', 'aria-label': p.title, style: [mine.width && `width:min(100%, ${mine.width}px)`, !first && 'animation:none'].filter(Boolean).join(';') || null },
    h('header', {}, h('div', { style: 'min-width:0' }, p.path && h('div', { class: 'path' }, p.path), h('h2', {}, p.title)), h('span', { class: 'gap' }), icoBtn('x', t('do.close'), closeSide, { id: 'side-close' })),
    h('div', { class: 'body' }, p.body), p.foot && h('footer', {}, p.foot))
  drawn(() => put('side-root', el))
  byId('app').classList.toggle('sided', !mine.over)
  tellPlace()
}
function closeSide() {
  const was = sideNow
  sideNow = null
  put('side-root')
  byId('app').classList.remove('sided')
  was?.closed?.()
  // Closed on the way to another screen, that screen is told and not this one.
  queueMicrotask(tellPlace)
}

// ---------- the window ----------
const windows = []
/**
 * `title()` gives its name and `draw(redraw, close)` { head, body, foot }. `dirty()` true asks before it closes. `enter()` runs on Enter.
 * `retell()` says in the new language what was made once and is not drawn by `draw`. `still()` tells whether what the window is
 * about is still there: when it is not, the window closes, unless the person has written in it. Saving then asks what to do.
 */
function openDialog({ title, draw, dirty = () => false, enter = null, width = 720, closed = null, retell = null, still = null }) {
  const back = document.activeElement
  const veil = h('div', { class: 'veil', onpointerdown: (e) => { if (e.target === veil) close() } })
  const box = h('div', { class: 'dialog', role: 'dialog', 'aria-modal': 'true', style: `width:${width}px` })
  if (!windows.length) box.id = 'dialog'
  const me = { box, close, dirty, still, enter: () => enter?.(), retell: () => { retell?.(); redraw() } }
  function redraw() {
    const focus = document.activeElement?.id, top = box.querySelector('.body')?.scrollTop ?? 0
    const p = draw(redraw, () => close(true)), name = title()
    box.setAttribute('aria-label', name)
    box.replaceChildren(h('header', {}, h('h2', {}, name), p.head, h('span', { class: 'gap' }), icoBtn('x', t('do.close'), () => close(), { id: box.id ? 'dialog-close' : null })), h('div', { class: 'body' }, p.body), ...(p.foot ? [h('footer', {}, p.foot)] : []))
    box.querySelector('.body').scrollTop = top
    if (focus && box.isConnected) byId(focus)?.focus()
  }
  async function close(sure = false) {
    if (!windows.includes(me)) return
    if (sure !== true && dirty() && !await confirmAsk(t('add.discard_title'), t('add.discard_body'), t('do.discard'), true) || !windows.includes(me)) return
    closePop()
    veil.remove()
    windows.splice(windows.indexOf(me), 1)
    back?.isConnected && back.focus?.()
    closed?.()
  }
  veil.append(box)
  windows.push(me)
  byId('dialog-root').append(veil)
  redraw()
  ;(box.querySelector('[data-focus]') ?? box.querySelector('.body input, .body textarea, .body button'))?.focus()
  return { redraw, close: () => close(true), box }
}
addEventListener('keydown', (e) => {
  const top = windows.at(-1)
  if (e.key === 'Escape' && !e.isComposing && !e.defaultPrevented) { if (top) { e.preventDefault(); top.close() } else if (sideNow) closeSide() }
  if (e.key === 'Enter' && !e.isComposing && top && !e.shiftKey && !['TEXTAREA', 'BUTTON'].includes(e.target.tagName)) { e.preventDefault(); top.enter() }
  if (e.key === 'Tab' && top) {
    const all = [...top.box.querySelectorAll('button, input, select, textarea')].filter((x) => !x.disabled && x.offsetParent)
    const first = all[0], last = all.at(-1)
    if (e.shiftKey && document.activeElement === first) { e.preventDefault(); last.focus() } else if (!e.shiftKey && document.activeElement === last) { e.preventDefault(); first.focus() }
  }
})
const field = (label, input, cls = 'w2') => h('label', { class: cls }, label, input)

// ---------- saving ----------
/** Changes of the person's own that are on their way. What comes from outside waits: half of it may be theirs. */
let own = 0
async function mineFirst(work) {
  own++
  try { return await work() } finally { own-- }
}
const undoLine = (batch) => batch && [t('do.undo'), () => mineFirst(async () => {
  try { const r = await call('undo', { batch }); say(t(r.stop ? 'stop.stale' : 'said.undone')) } catch (e) { sayError(e) }
  await readAgain()
})]
/** Two columns: what is there now and what the person wrote. `rows()`: [[label, now, mine]]. True takes mine. */
const askConflict = (rows) => new Promise((done) => {
  let mine = false
  const w = openDialog({ title: () => t('stop.conflict'), width: 520, closed: () => done(mine), draw: () => ({
    body: [h('p', { class: 'hint', style: 'margin-bottom:8px' }, t('stop.conflict_body')), h('table', { class: 'versus' }, h('thead', {}, h('tr', {}, h('th', {}), h('th', {}, t('stop.now')), h('th', {}, t('stop.mine')))), h('tbody', {}, rows().map(([label, a, b]) => h('tr', { class: a === b ? null : 'differs' }, h('td', { class: 'hint' }, label), h('td', {}, one(String(a))), h('td', {}, one(String(b)))))))],
    foot: [h('span', { class: 'gap' }), btn(t('stop.take_now'), () => w.close(), '', { id: 'take-now' }), btn(t('stop.take_mine'), () => { mine = true; w.close() }, 'act', { id: 'take-mine' })],
  }) })
})
let deleting = null
/**
 * Saves one thing. Gives the answer, or null when nothing was saved. What the server stops at is asked here and sent again.
 * `said`: the line shown with 되돌리기. `versus(now)`: rows for `askConflict`. `onNow(now)`: the person took what is there now.
 */
async function commit(method, args, opt) {
  if (method !== 'delete') return commitOnce(method, args, opt)
  // The second press of a double click would say the row is gone, over the way back.
  const key = JSON.stringify(args)
  if (deleting === key) return null
  deleting = key
  try { return await commitOnce(method, args, opt) } finally { deleting = null }
}
async function commitOnce(method, args, { said = null, versus = null, onNow = null } = {}) {
  const r = await mineFirst(async () => {
    let got
    try { got = await call(method, args) } catch (e) { sayError(e); return null }
    if (got?.stop) return got
    if (said) say(typeof said === 'function' ? said(got) : said, { act: undoLine(got.batch), ms: 10000 })
    await readAgain()
    return got
  })
  const resend = (more) => commitOnce(method, { ...args, ...more }, { said, versus, onNow })
  const names = (list) => list.map((c) => `${c.name} ${money(c.left ?? c.amount)}`).join('\n')
  switch (r?.stop) {
    case 'conflict':
      if (versus && await askConflict(() => versus(r.now))) return resend({ rev: r.now.rev })
      onNow?.(r.now)
      await readAgain()
      return null
    case 'gone':
      if (!method.endsWith('.save')) { say(t('error.gone'), { error: true }); await readAgain(); return null }
      return await confirmAsk(t('stop.gone'), t('stop.gone_body'), t('stop.make_new')) ? resend({ id: null, rev: null }) : null
    case 'short': return await confirmAsk(t('stop.short'), names(r.cells), t('do.save_short'), true) ? resend({ over_ok: true }) : null
    case 'order_closed': return await confirmAsk(r.order.what || t('add.order'), t('orders.is_closed'), t('orders.reopen_save')) ? resend({ reopen: true }) : null
    case 'carry': return await confirmAsk(t('budget.carry_title'), t('budget.carry_body', { name: r.name }), t('budget.carry_yes')) ? resend({ carry: true }) : null
    case 'negative': say(`${t('stop.negative')} ${names(r.cells)}`, { error: true, ms: 9000 }); return null
    case 'used': {
      const WHAT = { budget: 'tab.budget', change: 'tab.changes', order: 'tab.orders', spend: 'tab.spends', children: 'stop.used_children' }
      say(`${t('stop.used')} (${r.by.map((b) => t('stop.used_by', { what: t(WHAT[b.what]), n: b.n })).join(', ')})`, { error: true, ms: 9000 })
      return null
    }
    default: return r
  }
}
/** Puts a file the process made into Downloads. The preview outside the app does not answer, so it does not wait long. */
const saveFile = (file) => Promise.race([request('save_file', { file }), new Promise((r) => setTimeout(() => r({ name: file.split('/').pop() }), 1500))])
