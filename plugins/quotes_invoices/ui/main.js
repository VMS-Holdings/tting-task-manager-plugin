// The frame around every screen: the menu, the bar at the top, where the person is, shortcuts, and reading again when something changed.
/** What `boot` gave. */
let S = null
const U = { route: { at: 'home' }, root: null, active: true, wide: true, asking: false }
const trail = []

// ---------- helpers of every screen ----------
const grayLines = (n) => h('div', { class: 'grays', role: 'status', 'aria-label': t('home.loading') }, Array.from({ length: n }, (_, i) => h('div', { class: 'grayline', style: `width:${[92, 74, 84, 60, 88, 70][i % 6]}%` })))
const failed = (e, retry) => h('div', { class: 'fail' }, h('p', {}, errorText(e)), btn([svg('refresh', 14), t('act.retry')], retry))
/** Runs `work`; what went wrong is said and gives undefined. */
async function attempt(work) {
  try { return await work() } catch (e) { sayError(e) }
}
/** Reads what every screen shares again. */
async function reboot() {
  const got = await attempt(() => call('boot'))
  if (got) S = got
  return S
}
/** After the person changed something: `S` and the screen are read again. */
async function changed() {
  await reboot()
  await U.root?.refresh?.()
}

// ---------- where the person is ----------
async function mayLeave() {
  if (!leaveGuard) return true
  if (U.asking) return false
  U.asking = true
  try { return await leaveGuard() } finally { U.asking = false }
}
/** Screens to work in, not to come back to: a form that was left would open again empty. */
const PASSING = ['form', 'mail']
/** Goes to a screen. False when the person chose to stay with unsaved work. `way`: the screens before it, in place of `trail`. */
async function go(route, { replace = false, way = null } = {}) {
  if (!(await mayLeave())) return false
  leaveGuard = null
  closeMenu()
  if (way) retrace(way)
  else if (!replace && !PASSING.includes(U.route.at)) { trail.push(U.route); if (trail.length > 30) trail.shift() }
  const moved = U.root?.move?.(route)
  U.route = route
  if (!moved) mount()
  drawNav()
  drawFind()
  return true
}
/** Back to the screen before this one. */
async function goBack(otherwise = { at: 'home' }) {
  if (!(await mayLeave())) return false
  leaveGuard = null
  const last = trail.pop()
  return go(last && last.at !== U.route.at ? last : otherwise, { replace: true })
}
function mount() {
  const root = h('div', { class: 'view' })
  U.root = root
  put('view', root)
  const draw = screens[U.route.at] ?? screens.home
  attempt(() => draw(U.route, root))
}

// ---------- the same for the app, which keeps it as a path ----------
// `invoice/12/pay`, `contacts/5/deals`, `aging.invoices/mail.remind.12`: what closes to the screen before it has that one in front.
const OVER = [...PASSING, 'bank']
/** Routes as they were last seen, with what stays out of the path: a filter, the words of a search. */
const seen = new Map()
const tabOf = (r) => ({ contacts: r.id && CONTACTS.tab, aging: AGING.tab, setup: setupTab })[r.at] || undefined
const SOURCES = ['id', 'copy_of', 'from_quote', 'contact_id']
function pathOf(r, before = trail) {
  const from = SOURCES.find((k) => r[k]), s = r.statement
  const own = {
    list: () => [r.kind, r.id, r.id && r.pay && 'pay'], contacts: () => ['contacts', r.id, tabOf(r) !== 'overview' && tabOf(r)], aging: () => [`aging.${AGING.tab}`], setup: () => [`setup.${setupTab}`],
    form: () => [['form', r.kind, from, r[from]].filter(Boolean).join('.')], mail: () => [(s ? ['mail', r.use, s.contact_id, s.from, s.to, s.currency] : ['mail', r.use, r.doc_id]).filter((x) => x != null).join('.')],
  }[r.at]?.() ?? [r.at]
  // A letter about what was just saved closes to that document.
  const under = !OVER.includes(r.at) ? null : r.saved ? pathOf({ at: 'list', kind: r.use, id: r.doc_id }) : before.length ? pathOf(before.at(-1), before.slice(0, -1)) : null
  return [under, ...own].filter(Boolean).join('/')
}
/** The screens of a path, the one to open last. What it does not know opens the first screen. */
function routesOf(path) {
  const out = [], words = path.split('/')
  for (const [i, word] of words.entries()) {
    const r = out.at(-1)?.route, [name, a, b, c, d, e] = word.split('.')
    if (r?.at === 'contacts' && TABS.includes(word)) r.tab = word
    else if (r && !r.id && /^\d+$/.test(word)) Object.assign(r, { id: Number(word) }, r.at === 'contacts' && { tab: 'overview' })
    else if (r?.at === 'list' && word === 'pay') r.pay = true
    else if (name === 'quote' || name === 'invoice') out.push({ route: { at: 'list', kind: name } })
    else if (name === 'form' && a) out.push({ route: { at: name, kind: a, ...(SOURCES.includes(b) && { [b]: Number(c) }) } })
    else if (name === 'mail' && b) out.push({ route: { at: name, use: a, ...(a === 'statement' ? { statement: { contact_id: Number(b), from: c, to: d, ...(e && { currency: e }) } } : { doc_id: Number(b) }) } })
    else if (screens[name] && !['list', 'form', 'mail'].includes(name)) out.push({ route: { at: name, ...(a && { tab: a }) } })
    else return [{ at: 'home' }]
    out.at(-1).path = words.slice(0, i + 1).join('/')
  }
  return out.map((x) => seen.get(x.path) ?? x.route)
}
/** Puts the screens before the open one in place, with the tabs that were open there. */
function retrace(way) {
  trail.splice(0, trail.length, ...way)
  for (const r of way) if (r.tab) ({ contacts: () => { CONTACTS.tab = r.tab }, aging: () => { AGING.tab = r.tab }, setup: () => { setupTab = r.tab } })[r.at]?.()
}
let marked = null
function mark() {
  const path = pathOf(U.route), { add, ask, read, focus, ...route } = U.route // the first four are for once
  seen.set(path, { ...route, tab: tabOf(route) })
  markPlace(path, PASSING.includes(marked?.at)) // a form that was left is not for the back button of the app either
  marked = U.route
}
onPlace(async (path) => {
  const way = routesOf(path), to = way.pop()
  if (!S) { U.route = to; return retrace(way) }
  closeMenu()
  for (let top; (top = dialogs.at(-1));) { await top.ask(); if (dialogs.includes(top)) return mark() }
  if (!(await go(to, { way }))) mark()
})

// ---------- the frame ----------
const NAV = [['home', 'home'], ['contacts', 'user', 'contact'], ['items', 'box', 'item'], null, ['quote', 'quote', 'quote'], ['invoice', 'invoice', 'invoice'], ['payments', 'pay', 'payment'], null, ['aging', 'aging'], '', ['setup', 'gear']]
const placeOf = (r) => ({ list: r.kind, form: r.kind, bank: 'payments', mail: r.use === 'quote' ? 'quote' : r.use === 'statement' ? 'contacts' : 'invoice' })[r.at] ?? r.at
const toPlace = (id) => go(id === 'quote' || id === 'invoice' ? { at: 'list', kind: id } : { at: id })
const NEW = {
  quote: () => go({ at: 'form', kind: 'quote' }), invoice: () => go({ at: 'form', kind: 'invoice' }),
  contact: () => go({ at: 'contacts', add: true }), item: () => go({ at: 'items', add: true }), payment: () => pickInvoice(),
  read: async () => { if (U.route.at === 'home') U.root.ask(); else await go({ at: 'home', ask: true }) },
}
const MARK = '<svg width="22" height="22" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5" stroke-linecap="round" stroke-linejoin="round"><path d="M5 2.5h9L19 7v14.5L16.7 20l-2.3 1.5L12 20l-2.3 1.5L7.3 20 5 21.5z" fill="currentColor" fill-opacity=".14"/><path d="M8.5 9h4M8.5 12.5h7"/><path d="m8.8 16 1.7 1.5 3-3" stroke="var(--amber-fill)" stroke-width="1.8"/></svg>'

// A narrow and a wide window each keep what the person chose.
const foldKey = () => `quotes_invoices.fold.${innerWidth > 1100 ? 'wide' : 'narrow'}`
const chosen = {}
function folded() {
  const key = foldKey()
  try { chosen[key] ??= localStorage.getItem(key) } catch { /* no storage here: the choice lasts until the window closes */ }
  return chosen[key] ? chosen[key] === '1' : innerWidth <= 1100
}
function setFold(on) {
  const key = foldKey()
  chosen[key] = on ? '1' : '0'
  try { localStorage.setItem(key, chosen[key]) } catch { /* see folded */ }
  drawNav()
}
function drawFrame() {
  const mark = h('span', { class: 'ico' })
  mark.innerHTML = MARK
  put('app', h('div', { class: 'app', id: 'frame' },
    h('aside', { class: 'side' }, h('div', { class: 'brand' }, mark, h('span', { class: 't cut' }, t('name'))),
      h('nav', { class: 'nav', 'aria-label': t('name') }, NAV.map((n) => (n === null ? h('hr') : n === '' ? h('span', { class: 'gap' }) : h('div', { 'data-tip': t(`nav.${n[0]}`), class: n[2] ? 'has' : '' },
        h('button', { class: 'go', type: 'button', id: `nav-${n[0]}`, 'aria-label': t(`nav.${n[0]}`), onclick: () => toPlace(n[0]) }, svg(n[1], 17), h('span', { class: 't cut' }, t(`nav.${n[0]}`))),
        n[2] && h('button', { class: 'plus', type: 'button', 'aria-label': t(`new.${n[2]}`), title: t(`new.${n[2]}`), onclick: NEW[n[2]] }, svg('plus', 12)))))),
      h('button', { class: 'fold', type: 'button', id: 'fold', onclick: () => setFold(!folded()) })),
    h('main', { class: 'main' },
      h('div', { class: 'top' }, h('div', { class: 'find' }), h('span', { class: 'gap' }),
        icoBtn('plus', t('nav.add'), (e) => menu(e.currentTarget, ['quote', 'invoice', 'contact', 'payment', 'read'].map((k) => ({ label: t(`new.${k}`), icon: { quote: 'quote', invoice: 'invoice', contact: 'user', payment: 'pay', read: 'spark' }[k], act: `new-${k}`, run: NEW[k] })), { right: true }), { id: 'add', class: 'icon fill', 'aria-haspopup': 'menu' }),
        icoBtn('help', t('nav.help'), showKeys, { id: 'help' })),
      h('div', { class: 'view', id: 'view' }))))
}
function drawNav() {
  const on = placeOf(U.route), shut = folded()
  byId('frame').classList.toggle('folded', shut)
  for (const n of NAV) if (n) { const b = byId(`nav-${n[0]}`); b.parentNode.classList.toggle('on', n[0] === on); b.toggleAttribute('aria-current', n[0] === on); if (n[0] === on) b.setAttribute('aria-current', 'page') }
  const fold = byId('fold')
  fold.replaceChildren(svg(shut ? 'right' : 'left', 16))
  fold.title = t(shut ? 'nav.unfold' : 'nav.fold')
  fold.setAttribute('aria-label', fold.title)
  mark()
}
/** Looks in the list on the screen, or in the invoices. */
function drawFind() {
  const place = placeOf(U.route)
  const where = ['contacts', 'items', 'payments', 'quote'].includes(place) ? place : 'invoice'
  const search = (q) => {
    const at = where === 'quote' || where === 'invoice' ? { at: 'list', kind: where } : { at: where }
    const same = U.route.at === at.at && U.route.kind === at.kind
    go({ ...(same ? { ...U.route, id: undefined, pay: undefined } : at), q: q || undefined }, { replace: same })
  }
  const input = h('input', { id: 'find', type: 'text', maxlength: 100, value: U.route.q ?? '', placeholder: t('nav.find', { where: t(`nav.${where}`) }), 'aria-label': t('nav.find', { where: t(`nav.${where}`) }), autocomplete: 'off', spellcheck: 'false',
    oninput: () => { clear.hidden = !input.value },
    onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) search(input.value.trim()) } })
  const clear = icoBtn('x', t('home.find_clear'), () => { input.value = ''; clear.hidden = true; if (U.route.q) search(''); else input.focus() }, { hidden: !input.value })
  document.querySelector('.find').replaceChildren(svg('find', 15), input, clear)
}
let folding = null
addEventListener('resize', () => { if (S && folding !== folded()) { folding = folded(); drawNav() } })

// ---------- shortcuts ----------
const shift = (k) => ['Shift', k]
const alt = (k) => [/Mac/.test(navigator.platform) ? '⌥' : 'Alt', k]
const KEYS = () => [
  ['keys.go', [['nav.home', shift('1')], ['nav.contacts', shift('4')], ['nav.quote', shift('E')], ['nav.invoice', shift('I')], ['nav.payments', shift('R')]]],
  ['keys.make', [['keys.new_here', ['N']], ['new.quote', ['C', 'E']], ['new.invoice', ['C', 'I']], ['new.contact', ['C', '4']]]],
  ['keys.doc', [['do.edit', ['E']], ['do.mail', ['M']], ['do.print', ['P']], ['do.pdf_save', ['D']], ['act.save_send', alt('S')]]],
  ['keys.rest', [['keys.find', ['/']], ['keys.move', ['↑', '↓']], ['keys.all', alt('A')], ['act.close', ['Esc']], ['nav.help', shift('?')]]],
]
const showKeys = () => dialog({ title: t('nav.help'), width: 640, body: h('div', { class: 'keys' }, KEYS().map(([title, rows]) => h('section', {}, h('h3', {}, t(title)), rows.map(([text, keys]) => h('div', {}, h('span', {}, t(text)), keys.map((k) => h('kbd', {}, k))))))) })

/** The key by its letter, or by its place on the keyboard while another script is being typed. */
const keyOf = (e) => (/^[a-z0-9/?]$/i.test(e.key) ? e.key.toUpperCase() : e.code === 'Slash' ? (e.shiftKey ? '?' : '/') : e.code.replace(/^(Key|Digit)/, ''))
let afterC = 0
function escape() {
  if (closeMenu()) return true
  if (dialogs.length) { dialogs.at(-1).ask(); return true }
  if (U.root?.esc?.()) return true
  if (document.activeElement?.id === 'find') { document.activeElement.blur(); return true }
  if (U.route.at === 'form') { goBack({ at: 'list', kind: U.route.kind }); return true }
  return false
}
addEventListener('keydown', (e) => {
  if (!S || e.defaultPrevented || e.isComposing || e.keyCode === 229) return
  if (e.key === 'Escape') { if (escape()) e.preventDefault(); return }
  if (e.metaKey || e.ctrlKey || dialogs.length || openMenu) return
  const typing = e.target.closest?.('input:not([type=checkbox],[type=radio]), textarea, select, [contenteditable=true]')
  const key = e.altKey ? e.code.replace(/^Key/, '') : keyOf(e)
  const run = (work) => { e.preventDefault(); work() }
  if (e.altKey) {
    if (key === 'S' && byId('save-send')) return run(() => { document.activeElement?.blur(); byId('save-send').click() })
    if (key === 'A' && U.root?.all) return run(U.root.all)
    return
  }
  if (typing) return
  if (key === '/') return run(() => byId('find').select())
  if (key === '?') return run(showKeys)
  if (Date.now() - afterC < 1500) {
    afterC = 0
    const made = { E: 'quote', I: 'invoice', 4: 'contact' }[key]
    if (made) return run(NEW[made])
  }
  if (e.shiftKey) {
    const place = { 1: 'home', '!': 'home', 4: 'contacts', $: 'contacts', E: 'quote', I: 'invoice', R: 'payments' }[/^Digit/.test(e.code) ? e.code.slice(5) : key]
    if (place) run(() => toPlace(place))
    return
  }
  if (key === 'C') { afterC = Date.now(); return }
  if (key === 'N') return run(NEW[{ contacts: 'contact', items: 'item', payments: 'payment', quote: 'quote' }[placeOf(U.route)] ?? 'invoice'])
  const act = { E: 'edit', M: 'mail', P: 'print', D: 'pdf_save' }[key]
  if (act && U.root?.act) return run(() => U.root.act(act))
  if (U.root?.key?.(e)) e.preventDefault()
})

// ---------- reading again ----------
let peeking = false
/** What the assistant changed shows up by itself, and so does a new day. */
async function peek() {
  if (!S || !U.active || document.hidden || peeking) return
  peeking = true
  try {
    const now = await call('rev')
    if (now.rev !== S.rev || now.today !== S.today) await changed()
  } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

async function openApp() {
  if (!S) {
    byId('app').hidden = false
    put('app', grayLines(8))
    try { S = await call('boot') } catch (e) { return put('app', failed(e, openApp)) }
  }
  drawFrame()
  drawNav()
  drawFind()
  mount()
}

// ---------- the app ----------
function setTheme(m) {
  document.documentElement.dataset.theme = m.theme || 'light'
  if (!m.tokens_css) return
  const style = byId('tokens') || Object.assign(document.createElement('style'), { id: 'tokens' })
  style.textContent = m.tokens_css
  document.head.prepend(style)
}
addEventListener('message', (e) => {
  if (e.source !== parent) return
  const m = e.data || {}
  if (m.kind === 'init') {
    lang = m.lang || 'en'
    messages = m.locale_messages || {}
    document.documentElement.lang = lang
    document.documentElement.dir = m.dir || 'ltr'
    document.title = t('name')
    setTheme(m)
    U.active = m.active !== false
    openApp()
  }
  if (m.kind === 'theme') setTheme(m)
  if (m.kind === 'result' || m.kind === 'confirm_result') settle(m)
  if (m.kind === 'active') { U.active = m.active !== false; peek() }
  placeFrom(m)
})
post({ kind: 'ready' })
