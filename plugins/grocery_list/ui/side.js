// Beside the list: what has probably run out, and what was bought.
const DUE_SHOWN = 5, BOUGHT_SHOWN = 10
const dateOf = (day) => { const [y, m, d] = day.split('-').map(Number); return new Date(y, m - 1, d) }
function dayText(day) {
  const now = dateOf(S.today), at = dateOf(day), n = Math.round((now - at) / 864e5)
  if (n === 0) return t('bought.today')
  if (n === 1) return t('bought.yesterday')
  return new Intl.DateTimeFormat(lang, { month: 'long', day: 'numeric', ...(at.getFullYear() !== now.getFullYear() && { year: 'numeric' }) }).format(at)
}

/** A second press of a double click would put the same thing on the list twice. */
async function single(el, work) {
  if (el.dataset.busy) return
  el.dataset.busy = 'true'
  try { await work() } finally { delete el.dataset.busy }
}

// ---------- to buy again ----------
function drawDue() {
  const rows = U.dueAll ? S.due : S.due.slice(0, DUE_SHOWN)
  put('due',
    h('header', {}, h('h2', {}, t('due.title')), S.due.length > 1 && btn(t('due.take_all'), (e) => single(e.currentTarget, () => takeDue(S.due)), 'small', { id: 'due-all' })),
    ['out', 'soon'].map((state) => [state, rows.filter((d) => d.state === state)]).filter(([, some]) => some.length).map(([state, some]) => h('section', { class: 'state ' + state }, h('h3', {}, t('due.' + state)), h('ul', {}, some.map(dueRow)))),
    rows.length < S.due.length && btn(t('due.see_more'), () => { U.dueAll = true; U.focus = `#due [data-key="${CSS.escape(S.due[DUE_SHOWN].key)}"] .take`; draw() }, 'small quiet', { id: 'due-more' }),
    !S.due.length && h('p', { class: 'empty' }, t(S.any_gap ? 'due.empty' : 'due.empty_new')),
    S.never.length > 0 && [folder('never', t('due.never_list', { n: S.never.length }), !!U.neverOpen, () => { U.neverOpen = !U.neverOpen; redraw(drawDue) }),
      U.neverOpen && h('ul', { class: 'nevers' }, S.never.map((x) => h('li', { 'data-key': x.key }, h('span', { class: 'what' }, x.name),
        h('button', { class: 'again link', type: 'button', 'aria-label': t('due.again_of', { name: x.name }), onclick: () => tend('due.again', x.key, 'said.suggest_again') }, t('due.again')))))])
}
function dueRow(d) {
  const when = d.left < 0 ? t('due.past', { n: -d.left }) : d.left ? t('due.left', { n: d.left }) : t('due.today')
  const every = t('due.every', { n: d.gap })
  return h('li', { 'data-key': d.key },
    h('button', { class: 'take', type: 'button', 'aria-label': [t('due.take', { name: d.name }), d.qty, t('due.' + d.state), every, when].filter(Boolean).join(', '), onclick: (e) => single(e.currentTarget.parentNode, () => { U.focus = neighbor(rowAt(d.key), '.take'); return takeDue([d]) }) },
      svg('plus', 15), h('span', { class: 'words' }, h('span', { class: 'who' }, d.name), d.qty && h('span', { class: 'much' }, d.qty), h('span', { class: 'why' }, h('span', {}, `${every} ·`), ' ', h('span', {}, when)))),
    h('span', { class: 'acts' },
      h('button', { class: 'later btn small quiet', type: 'button', 'aria-label': t('due.later_of', { name: d.name }), onclick: (e) => single(e.currentTarget.closest('li'), () => { U.focus = neighbor(rowAt(d.key), '.later'); return tend('due.later', d.key, 'said.resting') }) }, t('due.later')),
      moreBtn(t('due.more_of', { name: d.name }), 'never', t('due.never'), () => tend('due.never', d.key, 'said.never'))))
}
const rowAt = (key) => byId('due').querySelector(`[data-key="${CSS.escape(key)}"]`)
const takeDue = (some) => run(async () => { await showPut(await call('add.items', { items: some.map(({ name, qty, key }) => ({ name, qty, key })) }), false) })
const tend = (method, key, text) => run(async () => {
  const r = await call(method, { key })
  sayDone([t(text, { name: r.name })], r.undo)
})

// ---------- bought ----------
function drawBought() {
  const rows = U.boughtAll ? S.bought : S.bought.slice(0, BOUGHT_SHOWN)
  put('bought',
    h('header', {}, h('h2', {}, t('bought.title')), rows.length > 0 && btn(t('bought.hide'), hideBought, 'small quiet', { id: 'hide-bought' })),
    rows.length ? h('ul', {}, rows.map(boughtRow)) : h('p', { class: 'empty' }, t('bought.empty')),
    rows.length < S.bought.length && btn(t('due.see_more'), () => { U.boughtAll = true; U.focus = `#bought [data-id="${S.bought[BOUGHT_SHOWN].id}"] .back`; draw() }, 'small quiet', { id: 'bought-more' }))
}
function boughtRow(b) {
  const day = dayText(b.on)
  return h('li', { 'data-id': b.id },
    h('button', { class: 'back', type: 'button', 'aria-label': [t('bought.back', { name: b.name }), b.qty, b.note, day].filter(Boolean).join(', '), onclick: (e) => single(e.currentTarget.parentNode, () => { U.focus = neighbor(byId('bought').querySelector(`[data-id="${b.id}"]`), '.back'); return putBack(b.id) }) },
      h('span', { class: 'ring full', 'aria-hidden': 'true' }, svg('check', 12)),
      h('span', { class: 'words' }, h('span', { class: 'who' }, b.name), b.qty && h('span', { class: 'much' }, b.qty), b.note && h('span', { class: 'memo' }, b.note)), h('span', { class: 'day' }, day)),
    moreBtn(t('bought.more_of', { name: b.name }), 'forget', t('bought.forget'), () => forget(b)))
}
const putBack = (id) => run(async () => {
  const r = await call('unbuy', { id })
  sayDone([t('said.back', { name: r.name })], r.undo)
})
const hideBought = () => run(async () => {
  const r = await call('bought.hide')
  sayDone([t('said.hidden')], r.undo)
})
async function forget(b) {
  if (!await confirmAsk(t('bought.forget_title', { name: b.name }), t('bought.forget_body', { n: b.times }), t('bought.forget'), true)) return
  await run(async () => {
    const r = await call('bought.forget', { key: b.key })
    say(t('said.forgotten', { name: r.name }))
  })
}

// ---------- the small menu ----------
let M = null
const moreBtn = (label, cls, text, act) => h('button', { class: 'more icon', type: 'button', 'aria-label': label, title: label, 'aria-haspopup': 'menu', 'aria-expanded': 'false', onclick: (e) => openMenu(e.currentTarget, cls, text, act) }, svg('more'))
function openMenu(at, cls, text, act) {
  const again = M?.at === at
  shutMenu()
  if (again) return
  const el = h('div', { class: 'menu', role: 'menu' }, h('button', { class: cls, type: 'button', role: 'menuitem', onclick: () => { shutMenu(true); act() } }, text))
  at.after(el)
  at.setAttribute('aria-expanded', 'true')
  const a = at.getBoundingClientRect(), m = el.getBoundingClientRect()
  el.style.left = `${Math.max(8, Math.min(a.right - m.width, innerWidth - m.width - 8))}px`
  el.style.top = `${a.bottom + m.height + 12 > innerHeight ? a.top - m.height - 4 : a.bottom + 4}px`
  M = { at, el }
  el.firstChild.focus()
}
function shutMenu(back = false) {
  if (!M) return
  const { at, el } = M
  M = null
  el.remove()
  at.setAttribute('aria-expanded', 'false')
  if (back && at.isConnected) at.focus({ preventScroll: true })
}
addEventListener('pointerdown', (e) => { if (M && !M.el.contains(e.target) && !M.at.contains(e.target)) shutMenu() }, true)
addEventListener('scroll', () => shutMenu(), true)
addEventListener('resize', () => shutMenu())
