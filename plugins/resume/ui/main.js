// The frame: what is open, moving between tabs, the list, the tab bar, and the windows, menus and saves every part shares.
let S = null // the last `state`
let O = null // the open resume, the last `Open`
const V = { active: true, tab: '', thumbs: new Map(), photos: new Map(), now: {}, files: null, drag: false, experiences: null, at: null }
const TABS = ['contact', 'experience', 'projects', 'education', 'certifications', 'coursework', 'involvement', 'awards', 'publications', 'skills', 'references', 'military', 'agents', 'summary']
const pause = (ms) => new Promise((r) => setTimeout(r, ms))
const section = (kind, doc = O?.doc) => doc?.sections.find((s) => s.kind === kind)
const tabName = (kind) => (kind === 'contact' ? '' : section(kind)?.title) || t('section.' + kind)

// ---------- windows, menus ----------
const layers = []
let layerNo = 0
const FOCUSABLE = 'button:not(:disabled), input:not(:disabled), select:not(:disabled), textarea:not(:disabled), [contenteditable="true"], a[href], [tabindex="0"]'
const focusables = (el) => [...el.querySelectorAll(FOCUSABLE)].filter((e) => e.offsetParent !== null || e === document.activeElement)
function addLayer(layer) {
  layers.push(layer)
  byId('layer').append(layer.root)
}
function dropLayer(layer) {
  const at = layers.indexOf(layer)
  if (at < 0) return false
  for (const above of layers.slice(at + 1)) above.close()
  layers.splice(layers.indexOf(layer), 1)
  layer.root.remove()
  return true
}

/** A window over the screen. `width` is px or a CSS length, `foot` the buttons. `onclose` runs once, however it was closed. */
function dialog({ title, body, foot, width = 440, onclose, cls = '' }) {
  const from = document.activeElement
  const id = `dlg-${++layerNo}`
  const el = h('div', { class: `dlg ${cls}`, role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': id, tabindex: '-1', style: `width:min(${typeof width === 'number' ? width + 'px' : width}, calc(100vw - 32px))` },
    h('header', {}, h('span', { id }, title), icoBtn('x', t('ui.close'), () => close(), { 'data-close': true })),
    h('div', { class: 'dlg-body' }, body),
    foot && h('footer', {}, foot))
  const layer = { root: h('div', { class: 'veil' }, el), el, modal: true, close: () => close() }
  function close() {
    if (!dropLayer(layer)) return
    if (from?.isConnected) from.focus({ preventScroll: true })
    onclose?.()
  }
  addLayer(layer)
  const first = el.querySelector('[autofocus]') ?? focusables(el).find((e) => e.matches('input, textarea, [contenteditable]')) ?? el
  first.focus({ preventScroll: true })
  return { el, close }
}

let closedBy = null
/** A small box next to `anchor`. Closes on `Esc` or a press elsewhere. `focus: false` leaves the focus where it is. */
function popover(anchor, content, { cls = '', focus = true, side = false, onclose } = {}) {
  if (closedBy === anchor) return () => {}
  const root = h('div', { class: `pop ${cls}` }, content)
  const layer = { root, el: root, anchor, close: () => close() }
  function close() {
    if (!dropLayer(layer)) return
    if (focus && root.contains(document.activeElement) === false && document.activeElement !== document.body) return onclose?.()
    if (focus && anchor.isConnected) anchor.focus({ preventScroll: true })
    onclose?.()
  }
  addLayer(layer)
  layer.place = () => {
    const a = anchor.getBoundingClientRect()
    const { offsetWidth: w, offsetHeight: tall } = root
    let x = side ? a.right + 4 : a.left
    let y = side ? a.top - 5 : a.bottom + 6
    if (x + w > innerWidth - 8) x = side ? a.left - w - 4 : a.right - w
    if (y + tall > innerHeight - 8) y = side ? innerHeight - 8 - tall : a.top - tall - 6 > 8 ? a.top - tall - 6 : innerHeight - 8 - tall
    root.style.left = `${Math.max(8, x)}px`
    root.style.top = `${Math.max(8, y)}px`
  }
  layer.place()
  if (focus) (focusables(root)[0] ?? root).focus({ preventScroll: true })
  return close
}
addEventListener('pointerdown', (e) => {
  closedBy = null
  for (const l of [...layers].reverse()) {
    if (l.modal || l.root.contains(e.target)) break
    if (l.anchor.contains(e.target)) closedBy = l.anchor
    l.close()
  }
}, true)
addEventListener('click', () => setTimeout(() => { closedBy = null }))
addEventListener('resize', () => { for (const l of layers) l.place?.() })

// items: { label, icon, on: () => …, checked?: bool or () => bool, danger, disabled, note, keep: stays open after `on`, sub: items } or null for a line.
function menu(anchor, items) {
  let close = () => {}
  const isOn = (it) => (typeof it.checked === 'function' ? it.checked() : it.checked)
  const list = (its) => h('div', { class: 'menu', role: 'menu', onkeydown: keys }, its.filter((it) => it !== undefined).map((it) => (it ? row(it) : h('hr'))))
  function row(it) {
    const check = 'checked' in it && h('span', { class: 'check', 'aria-hidden': 'true' }, svg('ok', 12))
    const el = h('button', {
      class: 'mi' + (it.danger ? ' danger' : ''), type: 'button', disabled: it.disabled, role: check ? 'menuitemcheckbox' : 'menuitem',
      'aria-haspopup': it.sub ? 'menu' : null, 'aria-expanded': it.sub ? 'false' : null,
      onclick: async () => {
        if (it.sub) return open()
        if (!it.keep) close()
        await it.on?.()
        for (const [e, i] of shown) if (e.isConnected && 'checked' in i) e.setAttribute('aria-checked', String(!!isOn(i)))
      },
    }, check, it.icon && svg(it.icon, 16), h('span', { class: 'mi-t' }, it.label, it.note && h('small', {}, it.note)), it.sub && svg('right', 14))
    if (check) el.setAttribute('aria-checked', String(!!isOn(it)))
    const open = () => {
      const was = el.getAttribute('aria-expanded') === 'true'
      el.setAttribute('aria-expanded', String(!was))
      if (innerWidth < 900) return was ? el.nextSibling.remove() : (el.after(h('div', { class: 'mi-sub' }, it.sub.map(row))), layers.at(-1).place?.())
      if (!was) popover(el, list(it.sub), { side: true, onclose: () => el.setAttribute('aria-expanded', 'false') })
    }
    shown.push([el, it])
    return el
  }
  function keys(e) {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (!step) return
    e.preventDefault()
    const all = focusables(e.currentTarget)
    all[(all.indexOf(document.activeElement) + step + all.length) % all.length]?.focus()
  }
  const shown = []
  close = popover(anchor, list(items))
  return close
}

addEventListener('keydown', (e) => {
  const top = layers.at(-1)
  const key = e.key.toLowerCase()
  const cmd = e.metaKey || e.ctrlKey
  if (e.key === 'Escape' && top && !e.isComposing) { e.preventDefault(); e.stopPropagation(); return top.close() }
  const modal = layers.findLast((l) => l.modal)
  if (e.key === 'Tab' && modal) {
    const all = focusables(top.el)
    const at = all.indexOf(document.activeElement)
    if (!all.length || at < 0 || (e.shiftKey ? at === 0 : at === all.length - 1)) { e.preventDefault(); (e.shiftKey ? all.at(-1) : all[0])?.focus() }
    return
  }
  if (!cmd || !O || modal) return
  if (key === 's') {
    e.preventDefault()
    if (V.tab !== 'finish' && !e.repeat) saveForm()
  }
  if (key === 'z' && !e.target.closest?.('input, textarea, [contenteditable="true"]')) { e.preventDefault(); if (!e.repeat) step(e.shiftKey ? 'redo' : 'undo') }
}, true)

// ---------- what is saved ----------
const isGone = (e) => /error\.resume_gone/.test(String(e?.message ?? e))
/** Runs `work`; an error is said, and a resume that is gone leads back to the list. */
async function run(work) {
  try { return await work() } catch (e) {
    sayError(e)
    if (isGone(e) && O) { closeEditor(); await load() }
  }
}

let turn = 0
function takeOpen(open) {
  turn++
  O = open
  drawBar()
  V.tab === 'finish' ? Finish.update() : updateForm()
}

// Takes the answer of a saving method, draws it, shows the window its problem needs. → was it saved? ctx: { mine: what was sent, again({ force?, rev?, asNew? }): the call once more,
// theirs(now): mine is dropped, drop(): the entry is gone and so is mine, problem(p): true when the caller shows it itself }
async function apply(result, ctx = {}) {
  if (result?.open) takeOpen(result.open)
  if (result?.ok !== false) return true
  const p = result.problem ?? {}
  if (ctx.problem?.(p)) return false
  if (p.kind === 'conflict') {
    const choice = await askConflict(p, ctx.mine)
    if (choice === 'mine' && ctx.again) return apply(await ctx.again({ force: true, rev: p.rev }), ctx)
    if (choice === 'theirs') { ctx.theirs?.(p.now); await load() }
    return false
  }
  if (p.kind === 'gone') {
    const choice = await askGone(!!ctx.again)
    if (choice === 'new') return apply(await ctx.again({ asNew: true }), ctx)
    if (choice === 'drop') { ctx.drop?.(); await load() }
    return false
  }
  say(problemText(p), { error: true, ms: 6000 })
  return false
}
const problemText = (p) => p.kind === 'required' ? t('ui.bad.required') : p.kind === 'long' ? t('ui.bad.long', { n: p.over }) : p.kind === 'many' ? t('ui.bad.many', { n: p.max }) : t('error.failed')

async function step(method) {
  if (!O || !O[method]) return
  await run(async () => {
    const r = await call(method, { id: O.id })
    if (!(await apply(r))) return
    if (V.tab !== 'finish') await showPart(r.part)
    say(t(method === 'undo' ? 'ui.undone' : 'ui.redone'), { act: method === 'undo' && O.redo ? [t('ui.redo'), () => step('redo')] : null })
  })
}
/** Opens the tab and the entry a `part` names. */
async function showPart(part = '') {
  const [kind, entry] = part.split('/')
  if (['look', 'order'].includes(kind)) return go('finish')
  if (TABS.includes(kind) && (kind === 'contact' || section(kind)?.shown)) return go(kind, { entry: Number(entry) || undefined })
  return true
}

function setView(key, value) {
  S.view = { ...S.view, [key]: value }
  call('view.set', { key, value }).catch(console.error)
}
const photoOf = async (id, has) => {
  if (!has) return null
  const key = `${id}/${S.list.find((r) => r.id === id)?.edited}`
  if (!V.photos.has(key)) V.photos.set(key, call('photo.get', { id }).then((r) => (r.jpg ? `data:image/jpeg;base64,${r.jpg}` : null), () => null))
  return V.photos.get(key)
}

/** The preview answers `save_file` with nothing, so it is not waited for. */
async function saveFile(file) {
  await Promise.race([request('save_file', { file }), pause(1500)])
}
async function exportFile(kind) {
  await run(async () => {
    if (!(await checkBeforeExport(kind))) return
    const { file } = await call('export', { id: O.id, kind })
    await saveFile(file)
  })
}

// ---------- moving ----------
/** Asks about words not saved yet. → may we go? */
const leave = async () => (!O ? true : V.tab === 'finish' ? Finish.leave() : leaveForm())
async function go(tab, { entry } = {}) {
  if (!O) return false
  if (tab === V.tab) return entry === undefined ? true : pickEntry(entry)
  if (!(await leave())) return false
  V.tab = tab
  setView(`tab.${O.id}`, tab)
  drawBar()
  drawTab(entry)
  return true
}
function drawTab(entry) {
  const view = byId('view')
  view.replaceChildren()
  view.className = V.tab === 'finish' ? 'at-finish' : 'edit'
  V.tab === 'finish' ? (closeForm(), Finish.draw(view)) : drawForm(view, entry)
  markPlace(placeOf())
}
const shownTab = (tab) => (tab === 'finish' || section(tab)?.shown ? tab : 'contact')
/** `entry`: as a place names it. */
async function openResume(id, tab, entry) {
  await run(async () => {
    const open = await call('open', { id })
    turn++
    O = open
    const word = await nowWord(O.doc.about.lang)
    V.now[O.doc.about.lang] = word
    V.tab = shownTab(tab ?? S.view[`tab.${id}`])
    drawBar()
    drawTab(entryAt(V.tab, entry))
  })
}
function closeEditor() {
  closeForm()
  O = null
  V.tab = ''
  for (const l of [...layers]) l.close()
}
async function goList() {
  if (!(await leave())) return
  closeEditor()
  draw()
  await load()
}
/** `list`, `list/3/finish`, `list/3/experience/7`: the resume that is open, its tab, and the entry in it. */
const placeOf = () => (O ? ['list', O.id, V.tab, FORM[V.tab] && (F?.id ?? 'new')].filter(Boolean).join('/') : 'list')
/** The entry a place names, null for a new one. Nothing when it is not there any more: the tab opens the one it always does. */
const entryAt = (kind, name) => (name === 'new' ? null : section(kind)?.entries?.find((e) => e.id === Number(name))?.id)
async function openPlace(at) {
  const [, id, tab, entry] = at.split('/')
  const find = () => S.list.find((r) => r.id === Number(id))
  // The app may lead to what has just been made, before this screen has heard of it.
  await run(async () => {
    if (id && !find()) S = await call('state')
    if (find() && O?.id === Number(id) && Number(entry) && entryAt(tab, entry) === undefined) { O = await call('open', { id: O.id }); drawBar() }
  })
  const there = find()
  if (!there) return O && goList()
  if (O?.id === there.id) return go(shownTab(tab), { entry: entryAt(tab, entry) })
  if (await leave()) await openResume(there.id, tab, entry)
}
onPlace(async (at) => {
  if (!S) { V.at = at; return }
  for (const l of [...layers]) l.close()
  await openPlace(at)
  markPlace(placeOf())
})
const nowWord = async (l) => V.now[l] ?? (await call('date.read', { text: 'now', lang: l }).then((r) => r.shown, () => ''))

// ---------- the bar ----------
function drawBar() {
  if (!O) return drawListBar()
  const bar = byId('bar')
  const was = document.activeElement?.id
  const scroll = bar.querySelector('.strip-in')?.scrollLeft ?? 0
  const kinds = TABS.filter((k) => k === 'contact' || section(k)?.shown)
  const tab = (k, label) => h('button', { class: 'tab', id: `tab-${k}`, type: 'button', 'aria-current': V.tab === k ? 'page' : null, onclick: () => go(k) }, label)
  bar.className = 'tabs'
  const strip = h('div', { class: 'strip-in', onscroll: () => fade(strip) }, kinds.map((k) => tab(k, tabName(k))))
  bar.replaceChildren(
    h('div', { class: 'box' },
      icoBtn('left', t('ui.back'), goList, { id: 'back' }),
      h('button', { class: 'tab nameof', id: 'menu', type: 'button', 'aria-haspopup': 'menu', title: O.doc.about.name, onclick: (e) => resumeMenu(e.currentTarget) }, h('span', {}, O.doc.about.name), svg('down', 14))),
    h('nav', { class: 'box strip', 'aria-label': t('ui.sections') }, strip, icoBtn('dots', t('ui.more_sections'), (e) => sectionMenu(e.currentTarget), { id: 'tab-more', 'aria-haspopup': 'menu' })),
    h('div', { class: 'box' }, tab('finish', t('ui.finish'))))
  strip.scrollLeft = scroll
  const on = strip.querySelector('[aria-current]')
  if (on) {
    const [l, r] = [on.offsetLeft - strip.offsetLeft - 24, on.offsetLeft - strip.offsetLeft + on.offsetWidth + 24]
    if (l < strip.scrollLeft) strip.scrollLeft = l
    if (r > strip.scrollLeft + strip.clientWidth) strip.scrollLeft = r - strip.clientWidth
  }
  fade(strip)
  if (was && bar.querySelector(`#${CSS.escape(was)}`)) byId(was).focus({ preventScroll: true })
}
function fade(strip) {
  strip.classList.toggle('more-l', strip.scrollLeft > 2)
  strip.classList.toggle('more-r', strip.scrollLeft + strip.clientWidth < strip.scrollWidth - 2)
}
addEventListener('resize', () => { const s = document.querySelector('.strip-in'); if (s) fade(s) })

function resumeMenu(anchor) {
  menu(anchor, [
    { label: t('ui.settings'), icon: 'set', on: () => settingsWindow(O.id) },
    { label: t('ui.duplicate'), icon: 'copy', on: () => duplicate(O.id) },
    { label: t('ui.pdf'), icon: 'dl', disabled: !O.has_words, on: () => exportFile('pdf') },
    { label: t('ui.docx'), icon: 'word', disabled: !O.has_words, on: () => exportFile('docx') },
    null,
    { label: t('ui.undo'), icon: 'undo', disabled: !O.undo, on: () => step('undo') },
    { label: t('ui.redo'), icon: 'redo', disabled: !O.redo, on: () => step('redo') },
    { label: t('ui.versions'), icon: 'history', on: () => openVersions() },
    null,
    { label: t('ui.delete'), icon: 'bin', danger: true, on: () => remove(O.id) },
  ])
}
function sectionMenu(anchor) {
  const item = (k) => ({ label: tabName(k), checked: () => !!section(k)?.shown, keep: true, on: () => showSection(k, !section(k).shown) })
  menu(anchor, [
    ...['projects', 'certifications', 'coursework', 'involvement'].map(item),
    { label: t('ui.academic'), sub: ['awards', 'publications'].map(item) },
    { label: t('ui.others'), sub: ['references', 'military', 'agents'].map(item) },
    null,
    ...['experience', 'education', 'skills', 'summary'].map(item),
  ])
}
async function showSection(kind, shown) {
  if (!shown && V.tab === kind) {
    const kinds = TABS.filter((k) => k === 'contact' || section(k).shown)
    if (!(await go(kinds[kinds.indexOf(kind) - 1]))) return
  }
  await run(async () => {
    if (!(await apply(await call('section.save', { id: O.id, section: kind, shown })))) return
    if (shown) { for (const l of [...layers]) l.close(); await go(kind) }
  })
}

// ---------- one resume, from the list or the editor ----------
const nameOf = (id) => S.list.find((r) => r.id === id)?.name ?? O?.doc.about.name ?? ''
async function duplicate(id) {
  if (!(await leave())) return
  await run(async () => {
    const r = await call('duplicate', { id })
    if (O) closeEditor()
    draw()
    await load()
    say(t('ui.duplicated', { name: nameOf(r.id) }))
  })
}
async function remove(id) {
  if (!(await confirmAsk(t('ui.delete_ask', { name: nameOf(id) }), t('ui.delete_body'), t('ui.delete'), true))) return
  await run(async () => {
    await call('delete', { id })
    if (O) closeEditor()
    draw()
    await load()
  })
}

// ---------- the list ----------
function agoOf(at) {
  const min = Math.floor((Date.now() - at) / 60_000)
  if (min < 1) return t('ui.now')
  const rel = (n, unit) => new Intl.RelativeTimeFormat(lang, { numeric: 'always' }).format(-n, unit)
  if (min < 60) return rel(min, 'minute')
  if (min < 1440) return rel(Math.floor(min / 60), 'hour')
  if (min < 1440 * 31) return rel(Math.floor(min / 1440), 'day')
  return dateOf(at)
}
const dateOf = (at) => new Intl.DateTimeFormat(lang, { month: 'short', day: 'numeric', ...(new Date(at).getFullYear() !== new Date().getFullYear() && { year: 'numeric' }) }).format(at)
const sorts = { name: (a, b) => a.name.localeCompare(b.name, lang), made: (a, b) => b.made - a.made, edited: (a, b) => b.edited - a.edited }

function drawListBar() {
  const bar = byId('bar')
  const was = document.activeElement?.id
  bar.className = 'top'
  const layout = S.view.layout === 'rows' ? 'rows' : 'grid'
  const as = (k, icon) => icoBtn(icon, t('ui.as_' + k), () => { setView('layout', k); draw() }, { id: `as-${k}`, 'aria-pressed': String(layout === k) })
  bar.replaceChildren(h('h1', {}, t('name')), ...(S.list.length ? [
    h('label', { class: 'btn picker' }, h('span', { class: 'sr' }, t('ui.sort')), select(sorts[S.view.sort] ? S.view.sort : 'edited', ['edited', 'made', 'name'].map((k) => [k, t('ui.sort_' + k)]), (v) => { setView('sort', v); draw() }, { id: 'sort' }), svg('down', 14)),
    h('div', { class: 'box seg' }, as('grid', 'grid'), as('rows', 'rows')),
    btn('', () => makeWindow(), 'main', { id: 'new' }),
  ] : []))
  byId('new')?.append(svg('plus', 15), t('ui.new'))
  if (was && ['sort', 'as-grid', 'as-rows', 'new'].includes(was)) byId(was)?.focus({ preventScroll: true })
}

const cardMenu = (r) => (e) => menu(e.currentTarget, [
  { label: t('ui.settings'), icon: 'set', on: () => settingsWindow(r.id) },
  { label: t('ui.duplicate'), icon: 'copy', on: () => duplicate(r.id) },
  { label: t('ui.pdf'), icon: 'dl', on: async () => { await openResume(r.id, 'finish'); await exportFile('pdf') } },
  null,
  { label: t('ui.delete'), icon: 'bin', danger: true, on: () => remove(r.id) },
])
const badge = (r) => r.sample && h('span', { class: 'badge' }, t('ui.sample'))
const target = (r) => [r.title, r.company].filter(Boolean).join(', ')

function card(r) {
  const round = (icon, label, on) => h('button', { class: 'round', type: 'button', 'aria-label': `${label}: ${r.name}`, title: label, onclick: on }, svg(icon, 17))
  return h('article', { class: 'card', 'data-id': r.id },
    h('button', { class: 'open', type: 'button', 'aria-label': t('ui.open', { name: r.name }), onclick: () => openResume(r.id) }),
    h('div', { class: 'thumb' }, badge(r)),
    h('div', { class: 'over' }, round('set', t('ui.settings'), () => settingsWindow(r.id)), round('copy', t('ui.duplicate'), () => duplicate(r.id)), round('bin', t('ui.delete'), () => remove(r.id))),
    h('div', { class: 'cap' }, h('div', {}, h('b', { title: r.name }, r.name), h('small', {}, t('ui.edited', { when: agoOf(r.edited) }))),
      icoBtn('vdots', t('ui.more', { name: r.name }), cardMenu(r), { 'aria-haspopup': 'menu' })))
}
const line = (r) => h('article', { class: 'card line', 'data-id': r.id },
  h('button', { class: 'open', type: 'button', 'aria-label': t('ui.open', { name: r.name }), onclick: () => openResume(r.id) }),
  h('b', { title: r.name }, h('span', {}, r.name), badge(r)), h('span', { class: 'tg', title: target(r) }, target(r)), h('span', { class: 'made' }, dateOf(r.made)), h('span', {}, agoOf(r.edited)),
  icoBtn('vdots', t('ui.more', { name: r.name }), cardMenu(r), { 'aria-haspopup': 'menu' }))

const EMPTY = `<svg width="132" height="150" viewBox="0 0 132 150" fill="none" aria-hidden="true"><rect x="30" y="14" width="88" height="118" rx="6" fill="var(--key-soft)" transform="rotate(5 74 73)"/><rect x="18" y="12" width="90" height="120" rx="6" fill="var(--panel)" stroke="var(--key-line)" stroke-width="1.5"/><path d="M42 30h42" stroke="var(--key)" stroke-width="5" stroke-linecap="round"/><path d="M36 41h54" stroke="var(--key-line)" stroke-width="2.5" stroke-linecap="round"/><path d="M28 57h26M28 86h20" stroke="var(--key)" stroke-width="3" stroke-linecap="round"/><path d="M28 66h70M28 73h58M28 95h70M28 102h64M28 109h40" stroke="var(--line)" stroke-width="3" stroke-linecap="round"/><g transform="translate(88 96) rotate(40)"><rect x="-5" y="-30" width="10" height="34" rx="2" fill="var(--key)"/><path d="m-5 4 5 10 5-10z" fill="var(--fix-soft)" stroke="var(--key)" stroke-width="1.2"/></g></svg>`

function drawList() {
  const view = byId('view')
  const was = document.activeElement?.closest?.('.card')?.dataset.id
  const scroll = view.querySelector('.grid, .table')?.scrollTop ?? 0
  view.className = 'list'
  if (!S.list.length) {
    const art = h('span')
    art.innerHTML = EMPTY
    return view.replaceChildren(h('div', { class: 'hollow' }, art, h('p', {}, t('ui.empty')), h('div', { class: 'bs' },
      btn(t('ui.new'), () => makeWindow(), 'main', { id: 'new' }), btn(t('ui.import'), () => importWindow(), '', { id: 'import' }), btn(t('ui.try_sample'), loadSample, '', { id: 'sample' }))))
  }
  const rows = [...S.list].sort(sorts[S.view.sort] ?? sorts.edited)
  const asRows = S.view.layout === 'rows'
  const make = h('button', { class: 'card make', type: 'button', onclick: () => makeWindow() }, svg('sheet', 30), h('b', {}, t('ui.make_card')), h('span', { class: 's' }, t('ui.drop_hint')))
  view.replaceChildren(...[
    S.list.some((r) => r.sample) && h('div', { class: 'banner' }, h('span', {}, t('ui.sample_on')), btn(t('ui.clear_sample'), clearSample, 'small', { id: 'clear-sample' })),
    asRows
      ? h('div', { class: 'table' }, h('div', { class: 'line thead', 'aria-hidden': 'true' }, ['col_name', 'col_target', 'col_made', 'col_edited'].map((k) => h('span', { class: k === 'col_made' ? 'made' : null }, t('ui.' + k))), h('span')), rows.map(line))
      : h('div', { class: 'grid' }, make, rows.map(card)),
  ].filter(Boolean))
  view.lastElementChild.scrollTop = scroll
  if (was) view.querySelector(`.card[data-id="${was}"] .open`)?.focus({ preventScroll: true })
  if (!asRows) drawThumbs(rows)
}
let thumbing = 0
async function drawThumbs(rows) {
  const mine = ++thumbing
  const show = async (r) => {
    const box = byId('view').querySelector(`.card[data-id="${r.id}"] .thumb`)
    const paper = V.thumbs.get(r.id)?.paper
    if (!box || !paper) return
    const photo = await photoOf(r.id, paper.pages[0]?.items.some((i) => i[0] === 'p'))
    box.querySelector('svg.sheet, .sheet')?.remove()
    const el = paperSvg(paper, 0, { photo })
    el.classList.add('sheet')
    box.prepend(el)
  }
  const old = rows.filter((r) => V.thumbs.get(r.id)?.edited !== r.edited)
  await Promise.all(rows.filter((r) => !old.includes(r)).map(show))
  for (let i = 0; i < old.length && mine === thumbing && !O; i += 12) {
    const some = old.slice(i, i + 12)
    const papers = await call('thumbs', { ids: some.map((r) => r.id) }).catch((e) => (console.error(e), {}))
    for (const r of some) if (papers[r.id]) V.thumbs.set(r.id, { edited: r.edited, paper: papers[r.id] })
    if (mine === thumbing) await Promise.all(some.map(show))
  }
}
const loadSample = () => run(async () => {
  const { id } = await call('sample.load')
  S = await call('state')
  await openResume(id, 'finish')
})
async function clearSample() {
  if (!(await confirmAsk(t('ui.clear_ask'), t('ui.clear_body'), t('ui.clear_sample'), true))) return
  await run(async () => { await call('sample.clear'); await load() })
}

// ---------- the state ----------
function draw() {
  drawBar()
  if (!O) drawList()
  byId('app').hidden = false
  markPlace(placeOf())
}
/** Reads everything again and returns the function that shows it. The form keeps what is being written. */
async function read() {
  const mine = ++turn
  while (V.drag) await pause(50)
  const s = await call('state')
  const { id } = O ?? {}
  const there = s.list.some((r) => r.id === id)
  const open = there ? await call('open', { id }) : null
  // The common code puts back what stands in the field. What is saved already gives way to what is read now.
  if (F && !F.dirty) TYPED.field = null
  return () => {
    if (mine !== turn) return
    S = s
    if (O?.id !== id || V.at) return
    if (O && !there) { closeEditor(); say(t('error.resume_gone'), { error: true }) }
    O ? takeOpen(open) : draw()
  }
}
/** After something the person did. What happens by itself goes through `refresh`, which leaves them where they are. */
async function load() {
  try {
    (await read())()
    if (S && V.at != null) { const { at } = V; V.at = null; await openPlace(at); draw() }
  } catch (e) {
    if (S) return sayError(e)
    byId('app').hidden = false
    byId('view').className = 'list'
    byId('view').replaceChildren(h('div', { class: 'hollow' }, h('p', {}, errorText(e)), btn(t('error.retry'), load, '', { id: 'retry' })))
  }
}
let peeking = false
async function peek() {
  if (!V.active || document.hidden || peeking || V.drag) return
  peeking = true
  try { if (!S) await load(); else if ((await call('rev')).rev !== S.rev) await refresh() } catch (e) { console.error(e) } finally { peeking = false }
}
setInterval(peek, 2000)
async function readExperiences() {
  try { V.experiences = await call('experiences.read') } catch (e) { console.error(e) }
  if (O && F?.kind === 'experience') drawSide()
}
const back = () => { peek(); readExperiences() }
const away = () => { if (O && V.tab !== 'finish') flushDraft() }
document.addEventListener('visibilitychange', () => (document.hidden ? away() : back()))
addEventListener('pagehide', away)

// ---------- files ----------
/** `items`: what the app gives as `{ path }`, or files dropped on the page. `V.files` takes them while a window wants them. */
function takeFiles(items) {
  if (!items.length || !S) return
  if (V.files) return V.files(items)
  if (!O && !layers.length) readFile(items[0])
}
let over = 0
const hasFiles = (e) => [...(e.dataTransfer?.types ?? [])].includes('Files')
addEventListener('dragenter', (e) => { if (hasFiles(e)) { over++; document.body.classList.add('dropping') } })
addEventListener('dragleave', (e) => { if (hasFiles(e) && --over <= 0) { over = 0; document.body.classList.remove('dropping') } })
addEventListener('dragover', (e) => { if (hasFiles(e)) e.preventDefault() })
addEventListener('drop', (e) => {
  if (!hasFiles(e)) return
  e.preventDefault()
  over = 0
  document.body.classList.remove('dropping')
  takeFiles([...e.dataTransfer.files])
})

// ---------- the app ----------
start({
  init(m) {
    V.active = m.active !== false
    placeFrom(m)
    if (O) { away(); drawBar(); drawTab(F?.id) } else { if (S && V.at == null) draw(); load() }
    readExperiences()
  },
  reload: read,
  route: placeFrom,
  files: (m) => takeFiles(m.items ?? []),
  active(m) { V.active = m.active !== false; V.active ? back() : away() },
})
