// The frame around every screen: the menu, the bar on top, and which screen a place shows.
//
// A screen is `SCREENS.<first part of the place> = { draw(parts, box), reload?(parts), holds?(), top?() }`.
//   draw(parts, box)  puts itself into `box` (the empty page). `parts` is the place split at '/'. It may be async: call `mine()` after
//                     waiting, and stop when it is false, since the person has gone on.
//   reload(parts)     reads its data again and returns the function that draws it, or nothing. Runs when a tool or this screen changed something.
//   holds()           true while something typed is not saved: leaving asks first.
//   exports()         what `openExport` gets for what is on the screen now.
// A page can be drawn again where it is, in another language. `U.dropped`, until the first wait of `draw`: what was typed there is given up.
const MENU = [
  [['home', 'home']],
  [['quotes', 'quote'], ['deliveries', 'delivery'], ['invoices', 'invoice'], ['recurring', 'repeat'], ['payments', 'payment']],
  [['customers', 'customer'], ['items', 'item']],
  [['reports', 'report']],
]
const KINDS = { quotes: 'quote', deliveries: 'delivery', invoices: 'invoice', recurring: 'recurring' }
const PLACES = { quote: 'quotes', delivery: 'deliveries', invoice: 'invoices', recurring: 'recurring', payment: 'payments', customer: 'customers', item: 'items' }
const U = { at: 'home', turn: 0, active: true, slim: null, dropped: false }

const screenOf = (at) => SCREENS[at.split('/')[0]] ?? SCREENS.home
/** Goes to a place. Asks first when something typed would be lost, unless `force`. */
async function go(at, { force = false, instead = false } = {}) {
  // Pressing the item that is open again leaves what is typed there. Only what asks for a new one asks about it.
  if (at === U.at && !at.endsWith('/new') && !force && screenOf(at).holds?.()) return
  if (!force && screenOf(U.at).holds?.() && !(await confirmAsk(t('leave.title'), t('leave.body'), t('leave.go'), true))) return markPlace(U.at)
  while (OVER.length) OVER.at(-1).close()
  U.at = at || 'home'
  U.instead = instead
  U.dropped = true
  drawPage()
  U.dropped = false
}
/** Draws the page of the place anew. */
function drawPage() {
  const turn = ++U.turn
  const parts = U.at.split('/')
  const box = byId('page')
  box.replaceChildren()
  markPlace(U.at === 'home' ? '' : U.at, U.instead)
  U.instead = false
  drawSide()
  drawTop()
  U.mine = () => turn === U.turn
  Promise.resolve(screenOf(U.at).draw(parts, box)).catch((e) => { if (turn === U.turn) failed(box, e) })
}
/** For a screen that waits: `const mine = here()` before, `if (!mine()) return` after. */
const here = () => U.mine
const failed = (box, e) => box.replaceChildren(h('div', { class: 'empty', role: 'alert' }, h('p', {}, errorText(e)), btn(t('error.retry'), () => load().then(drawPage))))
/** Shown after a third of a second, so that what is quick does not flicker. */
function waitingIn(box) {
  const timer = setTimeout(() => { if (!box.childElementCount) box.append(h('div', { class: 'empty' }, spin(), h('p', {}, t('loading')))) }, 300)
  return () => clearTimeout(timer)
}

function drawSide() {
  const slim = innerWidth < 900 || document.querySelector('.with-source') ? true : !!S.settings.ui.slim
  byId('app').className = slim ? 'slim' : ''
  const first = U.at.split('/')[0]
  const on = { todos: 'home', read: '', prices: 'items' }[first] ?? first
  const item = (at, icon) => h('div', { class: 'side-row' },
    h('button', { class: 'side-item', type: 'button', 'data-go': at, 'aria-current': on === at ? 'page' : null, title: slim ? t(`nav.${at}`) : null, 'aria-label': t(`nav.${at}`), onclick: () => go(at) }, svg(icon), h('span', {}, t(`nav.${at}`))),
    on === at && ['quotes', 'deliveries', 'invoices', 'recurring', 'payments', 'customers', 'items'].includes(at) && h('button', { class: 'side-add', type: 'button', 'aria-label': t(`new.${at}`), title: t(`new.${at}`), onclick: () => go(`${at}/new`) }, svg('plus', 14)))
  put('side', MENU.map((g) => h('div', { class: 'side-group' }, g.map(([at, icon]) => item(at, icon)))),
    h('div', { class: 'side-group side-end' }, item('settings', 'settings'),
      innerWidth >= 900 && h('button', { class: 'side-item', type: 'button', 'aria-expanded': !slim, 'aria-label': t('nav.slim'), title: slim ? t('nav.slim') : null, onclick: async () => { S.settings.ui.slim = !S.settings.ui.slim; drawSide(); saveUi({ slim: S.settings.ui.slim }) } }, svg(slim ? 'right' : 'slim'), h('span', {}, t('nav.slim')))))
}
/** Keeps something about how the screen looks. */
const saveUi = (ui) => call('settings.save', { patch: { ui } }).catch((e) => console.error(e))

const newItems = () => ['quotes', 'deliveries', 'invoices', 'payments', 'customers', 'items'].map((at) => ({ text: t(`new.${at}`), icon: MENU.flat().find(([a]) => a === at)[1], do: () => go(`${at}/new`) }))
function drawTop() {
  const first = U.at.split('/')[0]
  const at = SCREENS[first]?.find ? first : null
  const small = innerWidth <= 640
  const find = combo({
    label: t('find.label'), placeholder: at ? t(`find.${at}`) : t('find.all'), extra: { id: 'find', askAll: false },
    load: async (q) => {
      if (!q.trim()) return []
      const { docs, customers, items } = await call('lookup', { q })
      return [
        ...(at ? [{ name: t('find.in_list', { q }), icon: 'search', onpick: () => SCREENS[first].find(q) }] : []),
        ...docs.map((d) => ({ name: d.number, sub: d.customer_name, right: money(d.total), icon: d.kind, group: t('find.docs'), onpick: () => go(`${PLACES[d.kind]}/${d.id}`) })),
        ...customers.map((c) => ({ name: c.display, icon: 'customer', group: t('nav.customers'), onpick: () => go(`customers/${c.id}`) })),
        ...items.map((i) => ({ name: i.name, sub: i.sku, icon: 'item', group: t('nav.items'), onpick: () => go(`items/${i.id}`) })),
      ]
    },
  })
  find.box.addEventListener('keydown', (e) => { if (e.key === 'Enter' && at && !e.isComposing && !e.defaultPrevented) { e.preventDefault(); SCREENS[first].find(find.box.value) } })
  put('top',
    small && icoBtn('menu', t('nav.menu'), (e) => openMenu(e.currentTarget, [...MENU.flat(), ['settings', 'settings']].map(([a, icon]) => ({ text: t(`nav.${a}`), icon, do: () => go(a) }))), { id: 'menu' }),
    h('div', { class: 'find' }, svg('search'), find, !small && h('kbd', { 'aria-hidden': 'true' }, '/')),
    icoBtn('clock', t('recent.title'), (e) => openMenu(e.currentTarget, S.recent.length
      ? [{ title: t('recent.title') }, ...S.recent.map((r) => ({ text: [r.number, r.name].filter(Boolean).join(' · '), icon: r.owner === 'doc' ? r.kind : r.owner, do: () => go(`${PLACES[r.owner === 'doc' ? r.kind : r.owner]}/${r.id}`) }))]
      : [h('p', { class: 'menu-title' }, t('recent.none'))])),
    h('span', { class: 'gap' }),
    small ? icoBtn('text', t('read'), () => go('read'), { id: 'read' }) : btn([svg('text'), t('read')], () => go('read'), 'small', { id: 'read' }),
    small ? icoBtn('plus', t('new.any'), (e) => openMenu(e.currentTarget, newItems()), { id: 'new' }) : btn([svg('plus'), t('new.any'), svg('down', 14)], (e) => openMenu(e.currentTarget, newItems()), 'small', { id: 'new', 'aria-haspopup': 'menu' }))
}
function drawBanner() {
  put('banner', S.sample && h('div', { class: 'banner' }, h('span', { class: 'gap' }, t('sample.on')), btn(t('sample.clear'), clearSample, 'small', { id: 'clear-sample' })))
}
async function clearSample() {
  if (!(await confirmAsk(t('sample.clear'), t('sample.clear_body'), t('sample.clear'), true))) return
  await work(async () => {
    const { kept } = await call('sample.clear')
    await load()
    drawBanner()
    go('home', { force: true })
    say(kept ? t('sample.cleared_kept', { n: kept }) : t('sample.cleared'))
  })
}
const loadSample = () => work(async () => { await call('sample.load'); await load(); drawBanner(); go('home', { force: true }) })

// ---------- work ----------
let running = false
/** One change at a time. A second press while it runs does nothing; `button` shows that it is working. Gives what `job` gives. */
async function work(job, button) {
  if (running) return
  running = true
  const shown = button && [...button.childNodes]
  const slow = button && setTimeout(() => { button.prepend(spin()); button.setAttribute('aria-busy', 'true') }, 250)
  try { return await job() } catch (e) { sayError(e) } finally {
    running = false
    clearTimeout(slow)
    if (button?.isConnected) { button.replaceChildren(...shown); button.removeAttribute('aria-busy') }
  }
}
/** Changes something, reads the screen again and says `text`, with a button that takes it back when the server can. */
const change = (method, args, text, button) => work(async () => {
  const out = await call(method, args)
  await refresh()
  if (text) sayDone(typeof text === 'function' ? text(out) : text, out?.undo)
  return out
}, button)
/** A value of its own for one press of a save button. */
const once = () => `${Date.now().toString(36)}-${Math.random().toString(36).slice(2)}`

/** Files the server made go to the downloads folder. The app says when they are there, so nothing waits for it. */
function saveFiles(files) {
  Promise.all(files.map((file) => request('save_file', { file }))).catch(sayError)
}
const savePdf = async (args, button) => { const made = await work(() => call('pdf', args), button); if (made) saveFiles(made.files) }
/** Hands a file of the person to the server in pieces. Gives { upload, size, name }. */
async function upload(file) {
  const PIECE = 384 * 1024
  let id = null
  for (let from = 0; from === 0 || from < file.size; from += PIECE) {
    const bytes = new Uint8Array(await file.slice(from, from + PIECE).arrayBuffer())
    let text = ''
    for (let n = 0; n < bytes.length; n += 8192) text += String.fromCharCode(...bytes.subarray(n, n + 8192))
    id = (await call('file.put', { upload: id, name: file.name, data: btoa(text), last: from + PIECE >= file.size })).upload
  }
  return { upload: id, size: file.size, name: file.name }
}
/** Asks the person for files. `onfiles([{ upload, size, name }])`. The input stays in the page, so that a test can give it one. */
function filePicker(accept, onfiles, { many = false, max = Infinity, label } = {}) {
  const input = h('input', { type: 'file', accept, multiple: many, 'aria-label': label, hidden: true, onchange: async () => {
    const files = [...input.files]
    input.value = ''
    for (const f of files.filter((f) => f.size > max)) say(t('error.file_big', { name: f.name, size: size(max) }), { error: true })
    const good = files.filter((f) => f.size <= max)
    if (good.length) await work(async () => onfiles(await Promise.all(good.map(upload))))
  } })
  return input
}
/** Files dropped on the window: the screen that takes them sets `U.ondrop` while it is open. */
async function dropped(items) {
  if (!U.ondrop) return say(t('error.no_drop'), { error: true })
  await work(async () => U.ondrop(await Promise.all(items.map((f) => call('file.take', { path: f.path, name: f.name })))))
}

// ---------- keys ----------
const typing = (el) => el?.matches?.('input:not([type=checkbox], [type=radio]), textarea, select, [contenteditable]')
let after = 0
addEventListener('keydown', (e) => {
  if (e.isComposing || e.defaultPrevented) return
  const mod = e.metaKey || e.ctrlKey
  if (mod && !e.altKey && !e.shiftKey && e.code === 'KeyS') { const b = document.querySelector('.dialog #dialog-save, .panel #dialog-save') ?? (OVER.length ? null : document.querySelector('[data-key="save"]')); e.preventDefault(); return b?.click() }
  if (typing(document.activeElement) || OVER.length || mod || !S) return
  const press = (sel) => { const b = document.querySelector(sel); if (b) { e.preventDefault(); b.click() } }
  if (e.altKey) {
    if (e.code === 'Slash') return press('[data-key="search"]')
    const key = { KeyM: 'mail', KeyP: 'pdf', KeyI: 'import', KeyE: 'export', KeyA: 'all' }[e.code]
    const first = U.at.split('/')[0], what = KINDS[first] ?? { payments: 'payment', customers: 'customer', items: 'item' }[first]
    if (key === 'import') { if (what && what !== 'recurring') { e.preventDefault(); openImport(what) } return }
    // A report and a statement have a button of their own for it.
    if (key === 'export' && what && !document.querySelector('[data-key="export"]')) { e.preventDefault(); return openExport(SCREENS[first].exports?.() ?? { what }) }
    return key && press(`[data-key="${key}"]`)
  }
  if (e.code === 'Slash') { e.preventDefault(); return e.shiftKey ? openShortcuts() : byId('find').focus() }
  if (e.shiftKey) {
    const at = { Digit1: 'home', KeyE: 'quotes', KeyD: 'deliveries', KeyI: 'invoices', KeyR: 'payments', Digit4: 'customers', Digit2: 'items', Digit6: 'reports' }[e.code]
    if (at) { e.preventDefault(); go(at) }
    return
  }
  if (Date.now() - after < 1500) {
    after = 0
    const at = { KeyE: 'quotes', KeyD: 'deliveries', KeyI: 'invoices', Digit4: 'customers' }[e.code]
    if (at) { e.preventDefault(); return go(`${at}/new`) }
  }
  if (e.code === 'KeyC') after = Date.now()
  if (e.code === 'KeyN') { const at = U.at.split('/')[0]; e.preventDefault(); if (PLACES[KINDS[at]] || ['payments', 'customers', 'items'].includes(at)) go(`${at}/new`); else byId('new').click() }
})

// ---------- the state ----------
async function load() {
  S = await call('state')
  CUR = S.settings.currency
}
let peeking = false
/** An assistant outside the app has nobody to say what it changed, and a day ends by itself, so the screen looks too. */
async function peek() {
  if (!S || !U.active || document.hidden || peeking || running) return
  peeking = true
  try { const { rev, today } = await call('rev'); if (rev !== S.rev || today !== S.today) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 3000)
document.addEventListener('visibilitychange', peek)
let resized
addEventListener('resize', () => { clearTimeout(resized); resized = setTimeout(() => { if (S) { drawSide(); drawTop(); screenOf(U.at).resize?.() } }, 150) })

onPlace((at) => {
  const to = at || 'home'
  if (S) go(to)
  else U.at = to
})
start({
  async init(m) {
    U.active = m.active !== false
    placeFrom(m)
    try { await load() } catch (e) {
      byId('app').hidden = false
      return failed(byId('page'), e)
    }
    byId('app').hidden = false
    drawBanner()
    drawPage()
  },
  async reload() {
    const at = U.at
    await load()
    const draw = await screenOf(at).reload?.(at.split('/'))
    return () => { drawSide(); drawBanner(); if (at === U.at && typeof draw === 'function') draw() }
  },
  route: placeFrom,
  active(m) { U.active = m.active !== false; peek() },
  files(m) { dropped(m.items ?? []) },
})
