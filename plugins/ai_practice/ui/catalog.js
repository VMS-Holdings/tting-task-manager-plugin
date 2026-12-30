// The courses, my learning, and the drawer that tells about a course.
const CATS = ['basics', 'mail', 'doc', 'meeting', 'talk', 'sheet', 'sales', 'account', 'tech', 'safety', 'made']

// ---------- small boxes that open under a button; `U.menu` is the open one ----------
function closeMenu(focus = false) {
  const id = U.menu
  if (!id) return
  U.menu = null
  // Only the box goes: a whole drawing on pointerdown would take away the button that is being pressed.
  document.querySelector('.menu-box')?.remove()
  byId(id)?.setAttribute('aria-expanded', 'false')
  if (focus) byId(id)?.focus()
}
function toggleMenu(id) {
  if (U.menu === id) return closeMenu(true)
  U.menu = id
  draw()
  const box = document.querySelector('.menu-box')
  box?.scrollIntoView({ block: 'nearest' })
  ;(box?.querySelector('[aria-selected="true"]') ?? box?.querySelector('input, button'))?.focus({ preventScroll: true })
}
document.addEventListener('pointerdown', (e) => { if (U.menu && !e.target.closest('.menu')) closeMenu() }, true)
document.addEventListener('keydown', (e) => {
  if (e.key !== 'Escape' || !U.menu || e.isComposing) return
  e.preventDefault()
  e.stopPropagation()
  closeMenu(true)
}, true)
const menu = (id, label, ...children) => h('div', { class: 'menu' },
  btn(label, () => toggleMenu(id), 'line', { id, after: 'down', 'aria-expanded': String(U.menu === id) }),
  U.menu === id && h('div', { class: 'menu-box', role: 'group', 'aria-label': label }, children))

/** A list to pick one from, whose words may be long. `options` are [value, text]; `last` is a button under them. */
function picker(id, value, options, onpick, { label, empty, last } = {}) {
  const now = options.find(([v]) => v === value)
  const pick = (v) => { U.menu = null; byId(id)?.focus(); onpick(v); draw() }
  const move = (e) => {
    const step = { ArrowDown: 1, ArrowUp: -1 }[e.key]
    if (!step) return
    e.preventDefault()
    const all = [...e.currentTarget.querySelectorAll('button')]
    all[(all.indexOf(document.activeElement) + step + all.length) % all.length].focus()
  }
  return h('div', { class: 'menu picker' },
    h('button', { type: 'button', id, class: now ? '' : 'none-yet', 'aria-haspopup': 'listbox', 'aria-expanded': String(U.menu === id), 'aria-label': `${label}: ${now?.[1] ?? empty}`, onclick: () => toggleMenu(id), onkeydown: (e) => { if (e.key === 'ArrowDown' && U.menu !== id) { e.preventDefault(); toggleMenu(id) } } }, h('span', {}, now?.[1] ?? empty), svg('down', 16)),
    U.menu === id && h('div', { class: 'menu-box', onkeydown: move },
      h('div', { role: 'listbox', 'aria-label': label }, options.map(([v, text]) => h('button', { type: 'button', role: 'option', 'aria-selected': String(v === value), onclick: () => pick(v) }, text))), last))
}

// ---------- what both lists share ----------
const startLabel = (c) => t({ none: 'act.start', done: 'act.again' }[c.status] ?? 'act.resume')
function startUnit(c) {
  const goOn = c.status === 'none' || c.status === 'done' ? null : c.units.find((u) => u.key === c.last && u.open) ?? c.units.find((u) => u.open && u.status !== 'done')
  return (goOn ?? c.units[0]).key
}
const openUnit = (c, unit) => go({ page: 'learn', course: c.key, unit })
const openCourse = (c) => openUnit(c, startUnit(c))
const art = (c) => drawn(picture(c.art, c.shape))
const scoreChip = (n) => chip(t('mine.score', { n }), tone(n))
const byTitle = (a, b) => a.title.localeCompare(b.title, lang)
/** `desc` turns the whole order around, so the courses of the same date turn with it. */
const sorted = (list, compare, desc) => (desc ? [...list].sort(compare).reverse() : [...list].sort(compare))
const sortTools = (view, keys, change) => [
  h('span', { class: 'dim' }, t('list.sort')),
  seg(view.sort, keys, (sort) => change({ sort, desc: sort !== 'name' }), t('list.sort'), 'sort'),
  icoBtn(view.desc ? 'desc' : 'asc', t(view.desc ? 'list.asc' : 'list.desc'), () => change({ desc: !view.desc }), { id: 'sort-dir' }),
]
const making = (c) => c.busy && chip(t('made.making'), 'main')
const nothing = (title, sub, acts, picked = 'made') => h('div', { class: 'none' }, drawn(picture(picked, 0)), h('h2', {}, title), sub && h('p', { class: 'dim' }, sub), h('div', { class: 'bar wrap' }, acts))

// ---------- all courses ----------
const shelf = { q: '', find: '', cats: new Set(), sort: 'date', desc: true }
const plain = (s) => s.normalize('NFC').toLocaleLowerCase(lang).trim()
let findTimer
function find(value) {
  shelf.q = value
  clearTimeout(findTimer)
  findTimer = setTimeout(() => { shelf.find = plain(value); if (R.page === 'courses' && D) draw() }, 200)
}
function clearShelf() {
  clearTimeout(findTimer)
  Object.assign(shelf, { q: '', find: '', cats: new Set() })
  draw()
}
function found() {
  const order = new Map(S.courses.map((c, i) => [c.key, i]))
  const close = (text) => text.replace(/[ \t]+/g, '')
  const hit = (c) => {
    const all = close(plain([c.title, c.about, c.find, t(`cat.${c.cat}`), ...c.units.map((u) => u.title)].join('\n')))
    return shelf.find.split(/\s+/).every((w) => all.includes(w)) || all.includes(close(shelf.find))
  }
  const list = S.courses.filter((c) => (!shelf.cats.size || shelf.cats.has(c.cat)) && (!shelf.find || hit(c)))
  return sorted(list, shelf.sort === 'name' ? byTitle : (a, b) => a.at - b.at || order.get(b.key) - order.get(a.key), shelf.desc)
}
const catBoxes = (where) => CATS.map((key) => [key, S.courses.filter((c) => c.cat === key).length]).filter(([, n]) => n).map(([key, n]) => h('label', { class: 'cat' },
  h('input', { type: 'checkbox', class: 'tickbox', id: `${where}-${key}`, checked: shelf.cats.has(key), onchange: (e) => { shelf.cats[e.target.checked ? 'add' : 'delete'](key); draw() } }),
  t('cat.count', { name: t(`cat.${key}`), n })))

async function enroll(c) { if (await act('enroll', { course: c.key })) say(t('list.added_say')) }
const courseCard = (c) => h('article', { class: 'course' },
  h('div', { class: 'art' }, art(c), c.enrolled
    ? h('button', { type: 'button', class: 'round in', id: `add-${c.key}`, 'aria-label': t('list.added', { title: c.title }), title: t('list.added', { title: c.title }), onclick: () => openDrawer(c.key) }, svg('book', 17))
    : h('button', { type: 'button', class: 'round', id: `add-${c.key}`, 'aria-label': t('list.add', { title: c.title }), title: t('list.add', { title: c.title }), onclick: () => enroll(c) }, svg('plus', 17))),
  h('div', { class: 'txt' },
    h('h3', {}, h('button', { type: 'button', class: 'cover', id: `course-${c.key}`, onclick: () => openDrawer(c.key) }, h('span', {}, c.title))),
    h('p', { class: 'meta' }, t('list.meta', { cat: t(`cat.${c.cat}`), n: c.units.length, m: c.minutes })), making(c), c.enrolled && meter(c.progress)))

PAGES.courses = {
  bar: true,
  draw() {
    const list = found()
    const q = shelf.q.trim()
    return h('div', { class: 'page', 'data-scroll': 'page' }, h('div', { class: 'catalog' },
      h('aside', { class: 'cats', 'aria-label': t('cat.title') }, h('h2', {}, t('cat.title')), catBoxes('cat')),
      h('section', { class: 'shelf' },
        S.first && strip(t('list.first'), t('list.first_sub'), [btn(t('list.first_go'), () => go({ page: 'learn', course: 'c02', unit: 'task' }), 'main s', { id: 'first-go' })], '', 'spark'),
        h('div', { class: 'tools' },
          h('div', { class: 'search' }, h('input', { class: 'field', id: 'search', type: 'text', value: shelf.q, placeholder: t('list.search'), 'aria-label': t('list.search'), autocomplete: 'off', oninput: (e) => find(e.target.value) }), svg('search', 16)),
          h('div', { class: 'cats-menu' }, menu('cats', t('cat.title') + (shelf.cats.size ? ` (${shelf.cats.size})` : ''), catBoxes('pick'))),
          h('span', { class: 'gap' }), sortTools(shelf, [['date', t('list.by_date')], ['name', t('list.by_name')]], (to) => { Object.assign(shelf, to); draw() })),
        list.length ? h('div', { class: 'cards' }, list.map(courseCard))
          : nothing(t('list.none'), t('list.none_sub'), [btn(t('list.clear'), clearShelf, 'main', { id: 'clear' }), q && btn(t('list.make'), () => go({ page: 'ask', kind: 'learn', topic: q }), 'plain', { id: 'make' })]))))
  },
  after: () => drawDrawer(),
}

// ---------- my learning ----------
let mineView = null
function changeMine(to) {
  Object.assign(mineView, to)
  remember('mine', mineView)
  draw()
}
const mineCard = (c) => h('article', { class: 'course' },
  h('div', { class: 'art' }, art(c), h('button', { type: 'button', class: 'round heart' + (c.fav ? ' on' : ''), id: `fav-${c.key}`, 'aria-pressed': String(c.fav), 'aria-label': t('mine.fav_on', { title: c.title }), title: t('mine.fav_on', { title: c.title }), onclick: () => act('fav', { course: c.key, on: !c.fav }) }, svg('heart', 16))),
  h('div', { class: 'txt' },
    h('h3', {}, h('button', { type: 'button', class: 'cover', id: `course-${c.key}`, onclick: () => openDrawer(c.key) }, h('span', {}, c.title))),
    h('div', { class: 'pct small num' }, meter(c.progress), pct(c.progress)),
    (c.busy || c.status === 'failed' || c.status === 'done' || c.score != null) && h('div', { class: 'tags' }, making(c), c.status === 'failed' && chip(t('status.failed'), 'bad', 'x'), c.status === 'done' && chip(t('status.done'), 'good', 'check'), c.score != null && scoreChip(c.score)),
    h('div', { class: 'act' }, btn(startLabel(c), () => openCourse(c), `${c.status === 'done' ? 'plain' : 'line'} s wide`, { id: `go-${c.key}` }))))
const radio = (name, value, now, text, onpick) => h('label', { class: 'cat' }, h('input', { type: 'radio', class: 'dot', name, id: `${name}-${value}`, checked: value === now, onchange: onpick }), text)
const tick = (id, on, text, onpick) => h('label', { class: 'cat' }, h('input', { type: 'checkbox', class: 'tickbox', id, checked: on, onchange: (e) => onpick(e.target.checked) }), text)

function mineGroups(list) {
  if (!mineView.grouped) return h('div', { class: 'cards four' }, list.map(mineCard))
  return CATS.filter((cat) => list.some((c) => c.cat === cat)).map((cat) => {
    const open = !mineView.shut.includes(cat)
    const flip = () => changeMine({ shut: open ? [...mineView.shut, cat] : mineView.shut.filter((x) => x !== cat) })
    return h('section', { class: 'group' }, h('header', {}, h('button', { type: 'button', id: `group-${cat}`, 'aria-expanded': String(open), onclick: flip }, t(`cat.${cat}`), svg(open ? 'up' : 'down'))), open && h('div', { class: 'cards' }, list.filter((c) => c.cat === cat).map(mineCard)))
  })
}

PAGES.mine = {
  bar: true,
  draw() {
    mineView ??= { grouped: true, fav: false, status: 'all', sort: 'added', desc: true, shut: [], ...S.ui.mine }
    const all = S.courses.filter((c) => c.enrolled)
    if (!all.length) return h('div', { class: 'page' }, S.sample && h('div', { class: 'mine' }, sampleStrip()), nothing(t('mine.empty'), t('mine.empty_sub'), [btn(t('mine.go'), () => go({ page: 'courses' })), !S.sample && btn(t('sample.load'), loadSample, 'plain', { id: 'sample-load' })]))
    const list = sorted(all.filter((c) => (!mineView.fav || c.fav) && (mineView.status === 'all' || c.status === mineView.status)), mineView.sort === 'name' ? byTitle : (a, b) => a.enrolled_at - b.enrolled_at, mineView.desc)
    const status = [['all', t('mine.all')], ...['doing', 'done', 'failed'].map((s) => [s, t(`status.${s}`)])]
    return h('div', { class: 'page', 'data-scroll': 'page' }, h('div', { class: 'mine' }, sampleStrip(),
      h('div', { class: 'tools' },
        menu('view', t('mine.view'),
          tick('view-grouped', mineView.grouped, t('mine.grouped'), (grouped) => changeMine({ grouped })), tick('view-fav', mineView.fav, t('mine.fav'), (fav) => changeMine({ fav })),
          h('div', { role: 'radiogroup', 'aria-label': t('mine.status') }, h('b', {}, t('mine.status')), status.map(([v, text]) => radio('status', v, mineView.status, text, () => changeMine({ status: v }))))),
        mineView.fav && chip(t('mine.fav'), 'main', 'heart'), mineView.status !== 'all' && chip(t(`status.${mineView.status}`), 'main'),
        h('span', { class: 'gap' }), sortTools(mineView, [['added', t('mine.by_added')], ['name', t('list.by_name')]], changeMine)),
      list.length ? mineGroups(list) : nothing(t('mine.none'), null, [btn(t('list.clear'), () => changeMine({ fav: false, status: 'all' }), 'main', { id: 'clear' })])))
  },
  after: () => drawDrawer(),
}

// ---------- the drawer ----------
let shown = null
function openDrawer(key) {
  shown = { key, more: false }
  over(h('aside', { class: 'drawer', id: 'drawer', role: 'dialog', 'aria-modal': 'true', 'aria-labelledby': 'drawer-title' }, drawerParts(course(key))))
  byId('drawer-go').focus()
  fitAbout()
}
/** Fills the open drawer again. The focus and the scrolled place stay. */
function drawDrawer() {
  const box = byId('drawer')
  if (!box) return
  const c = course(shown.key)
  if (!c) return over()
  const at = box.contains(document.activeElement) ? document.activeElement.id : null
  const top = box.querySelector('.mid').scrollTop
  box.replaceChildren(...drawerParts(c))
  box.querySelector('.mid').scrollTop = top
  fitAbout()
  if (at != null) (byId(at) ?? byId('drawer-go')).focus({ preventScroll: true })
}
/** `more` is there only when the words are longer than four lines. */
function fitAbout() {
  const p = byId('drawer-about')
  byId('drawer-more').hidden = !shown.more && p.scrollHeight <= p.clientHeight + 1
}
const unitIcon = { read: 'read', chapter: 'read', steps: 'steps', task: 'task', test: 'test', quiz: 'test' }
const unitMark = (u, size, pop) => (['done', 'failed', 'wait'].includes(u.status) ? mark(u.status, pop) : svg(unitIcon[u.kind], size))
function drawerParts(c) {
  const lead = { making: 'made.making', failed: 'made.failed' }
  const row = (u) => h('li', {}, h('button', { type: 'button', id: `drawer-unit-${u.key}`, disabled: !u.open, 'aria-label': `${u.title}, ${t(lead[u.state] ?? `status.${u.status}`)}`, title: !u.open && !lead[u.state] ? t('learn.locked_unit') : null, onclick: () => openUnit(c, u.key) },
    unitMark(u, 18), h('span', { class: 'name' }, u.title || t('made.making')), h('span', { class: 'small dim' }, lead[u.state] ? t(lead[u.state]) : [u.status !== 'none' && t(`status.${u.status}`), u.score != null && ` · ${pct(u.score)}`])))
  const flip = () => { shown.more = !shown.more; drawDrawer() }
  return [
    h('div', { class: 'top' }, h('div', {}, h('div', { class: 'kind' }, t(`cat.${c.cat}`)), h('h2', { id: 'drawer-title' }, c.title)), art(c)),
    h('div', { class: 'mid' },
      h('div', {}, h('p', { id: 'drawer-about', class: shown.more ? '' : 'clamp' }, c.about), link(t(shown.more ? 'act.less' : 'act.more'), flip, { id: 'drawer-more', 'aria-expanded': String(shown.more) })),
      !c.made && h('div', { class: 'bar wrap' }, h('b', {}, t('drawer.order')), seg(c.seq, [[false, t('drawer.any')], [true, t('drawer.seq')]], (on) => act('seq', { course: c.key, on }), t('drawer.order'), 'seq')),
      h('div', { class: 'box toc-box' }, h('header', {}, h('b', {}, t('drawer.units', { n: c.units.length })), h('span', { class: 'small dim' }, t(c.made ? 'drawer.rule_made' : 'drawer.rule'))), h('ul', {}, c.units.map(row)))),
    h('div', { class: 'foot' }, btn(startLabel(c), () => openCourse(c), 'main', { id: 'drawer-go' }),
      c.made ? btn(t('act.delete'), () => deleteCourse(c), 'plain', { id: 'drawer-delete', icon: 'trash' }) : c.enrolled ? btn(t('drawer.leave'), () => leaveCourse(c), 'plain', { id: 'drawer-leave' }) : btn(t('drawer.enroll'), () => enroll(c), 'line', { id: 'drawer-add' }),
      h('span', { class: 'gap' }), btn(t('act.close'), () => closeOver(), 'plain', { id: 'drawer-close' })),
  ]
}
async function leaveCourse(c) {
  if (await confirmAsk(t('drawer.leave_ask', { title: c.title }), t('drawer.leave_body'), t('drawer.leave')) && await act('leave', { course: c.key })) say(t('drawer.left'))
}
async function deleteCourse(c) {
  if (!await confirmAsk(t('drawer.delete_ask', { title: c.title }), t('drawer.delete_body'), t('act.delete'), true)) return
  try { await call('made.delete', { course: c.key }) } catch (e) { return sayError(e) }
  if (R.course === c.key) await go({ page: 'courses' })
  else await load()
  say(t('drawer.deleted'))
}
