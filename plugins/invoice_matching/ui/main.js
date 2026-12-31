// The frame: the tabs, which place is open, reading again when something changed, and files dropped on the window.
const TABS = ['invoices', 'orders', 'costs', 'suppliers']
window.SHARED = null
/** `turn` grows with every place that is opened: an answer for an older one is thrown away. `asked`: the person waits for this reading, so its failure is said. */
const HERE = { at: TABS[0], turn: 0, active: true, day: '', asked: false, scroll: {}, leaving: false, peeking: false }

const tabOf = (at) => (TABS.includes(at.split('/')[0]) ? at.split('/')[0] : TABS[0])
const restOf = (at) => at.split('/').slice(1).join('/')
const screenOf = (at) => (tabOf(at) === 'invoices' && restOf(at) ? SCREENS.invoice : SCREENS[tabOf(at)])
/** The place as it can be shown: costs have nothing that opens from them, and an unknown one is the first screen. */
const placeOf = (at) => (restOf(at) && tabOf(at) !== 'costs' && at.startsWith(tabOf(at)) && screenOf(at) ? at : tabOf(at))

// ---------- helpers of the lists ----------
const WORK = new Set()
/** A button for what takes a moment: it turns, and a second press does nothing until it is over. It needs an `id`. */
function workBtn(text, work, cls, extra) {
  const { id } = extra
  const show = (el) => { const on = WORK.has(id); el.setAttribute('aria-disabled', on); el.querySelector('.spin')?.remove(); if (on) el.prepend(spin()) }
  const el = btn(text, async () => {
    if (WORK.has(id)) return
    WORK.add(id)
    show(el)
    try { await work() } catch (e) { sayError(e) } finally {
      WORK.delete(id)
      if (byId(id)) show(byId(id))
    }
  }, cls, extra)
  if (WORK.has(id)) show(el)
  return el
}
const labeled = (label, field, hint) => h('label', { class: 'lab' }, h('span', {}, label), field, hint && h('small', {}, hint))
let lists = 0
/** A field with what was used before under it. Anything else can be written too. */
function fieldWith(options, props) {
  const id = `known-${++lists}`
  return [h('input', { class: 'field', autocomplete: 'off', ...props, list: id }), h('datalist', { id }, [...new Set(options)].filter(Boolean).map((value) => h('option', { value })))]
}
const inputOf = (label, options, props) => { const [input, list] = fieldWith(options, props); return h('div', {}, labeled(label, input), list) }
/** What is shown where nothing is yet: a picture, what will be here, and how to begin. */
const nothingYet = (picture, title, body, ...acts) => h('div', { class: 'first' }, drawing(picture), h('h1', {}, title), body && h('p', {}, body), h('div', { class: 'bar wrap starts' }, acts))
const sampleTag = () => h('span', { class: 'tag' }, t('list.sample'))
/** The words of a search field reach the list when the person pauses. */
function searchField(hint, value, onsearch) {
  let wait
  const run = (e) => { clearTimeout(wait); const v = e.target.value; wait = setTimeout(() => { onsearch(v); reread() }, e.type === 'input' ? 250 : 0) }
  return h('div', { class: 'search' }, svg('search', 15), h('input', { class: 'field', id: 'search', type: 'text', value, placeholder: hint, 'aria-label': hint, oninput: run, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) run(e) } }))
}

/**
 * What was changed in two places at once: the person picks for each field. Gives { field: 'now' | 'mine' }, or null when they
 * closed the window. `nameOf(field)` and `textOf(field, value)` write it.
 */
function pickConflict(conflict, nameOf, textOf) {
  return new Promise((done) => {
    const picks = {}
    const w = openWindow({ id: 'conflict', width: 620, closed: () => done(null), draw: () => ({
      title: t('inv.conflict_title'),
      body: [h('p', {}, t('inv.conflict_body')), conflict.map((c) => h('fieldset', { class: 'versus', 'data-id': c.field }, h('legend', {}, nameOf(c.field)),
        ['now', 'mine'].map((side) => h('label', {}, h('input', { type: 'radio', name: `keep-${c.field}`, checked: picks[c.field] === side, onchange: () => { picks[c.field] = side; w.redraw() } }),
          h('span', {}, h('small', {}, t(`inv.conflict_${side}`)), h('b', {}, textOf(c.field, c[side]) || '—'))))))],
      foot: [btn(t('act.cancel'), () => w.close()), btn(t('act.save'), () => { done(picks); w.close(true) }, 'main', { id: 'conflict-save', disabled: conflict.some((c) => !picks[c.field]) })],
    }) })
  })
}
/** a − b for the decimal text of the server, without losing a digit. */
function minus(a, b) {
  const places = Math.max(...[a, b].map((x) => (x.split('.')[1] ?? '').length))
  const whole = (x) => { const [w, p = ''] = x.replace('-', '').split('.'); return BigInt(w + p.padEnd(places, '0')) * (x.startsWith('-') ? -1n : 1n) }
  const d = whole(a) - whole(b)
  const text = String(d < 0n ? -d : d).padStart(places + 1, '0')
  return (d < 0n ? '-' : '') + (places ? `${text.slice(0, -places)}.${text.slice(-places)}` : text)
}

// ---------- moving ----------
function drawTop() {
  const at = tabOf(HERE.at)
  const move = (e) => {
    const step = { ArrowRight: 1, ArrowLeft: -1 }[e.key]
    if (!step) return
    const all = [...e.currentTarget.children]
    all[(all.indexOf(document.activeElement) + step + all.length) % all.length].focus()
  }
  put('top',
    h('div', { class: 'tabs', role: 'tablist', onkeydown: move }, TABS.map((k) => h('button', { class: 'tab', type: 'button', role: 'tab', id: `tab-${k}`, 'aria-selected': k === at, onclick: () => goTo(k) }, t(`tab.${k}`)))),
    h('span', { class: 'gap' }),
    h('div', { class: 'bar' },
      btn([svg('limits'), h('span', { class: 'wide-only' }, t('tab.limits'))], openLimits, 'quiet', { id: 'limits', 'aria-label': t('tab.limits'), title: t('tab.limits') }),
      h('div', { class: 'split' },
        btn([svg('up'), t('tab.upload')], () => pickFiles({ what: 'invoice' }), HERE.at === 'invoices' ? 'main' : '', { id: 'upload' }),
        btn(svg('caret'), (e) => openMenu(e.currentTarget, [[t('list.write'), () => goTo('invoices/new'), { id: 'menu-write' }], [t('list.paste'), openPaste, { id: 'menu-paste' }]]), HERE.at === 'invoices' ? 'main' : '', { id: 'add-more', 'aria-label': t('list.add_more'), title: t('list.add_more'), 'aria-haspopup': 'menu', 'aria-expanded': 'false' }))))
}

/** Reads a place and draws it. What could not be read says why, with a way to try again. */
async function openPlace(to) {
  const at = placeOf(to), from = HERE.at, turn = ++HERE.turn
  const left = () => turn !== HERE.turn
  HERE.scroll[from] = byId('screen').scrollTop
  if (from !== at) screenOf(from)?.left?.()
  HERE.at = at
  byId('app').hidden = false
  drawAround(drawTop)
  const slow = setTimeout(() => { if (!left()) put('screen', h('div', { class: 'first' }, h('span', { role: 'status', 'aria-label': t('reading.reading') }, spin()))) }, 300)
  try {
    const shared = await call('state')
    window.SHARED ??= shared
    const show = await screenOf(at).read(restOf(at))
    if (left()) return
    window.SHARED = shared
    HERE.day = new Date().toDateString()
    clearTimeout(slow)
    show()
    markPlace(at)
  } catch (e) {
    if (left()) return
    if (restOf(at) && String(e?.message).includes('error.not_there')) { sayError(e); HERE.turn++; markPlace(tabOf(at), true); return openPlace(tabOf(at)) }
    put('screen', h('div', { class: 'first' }, svg('look', 32), h('h1', {}, errorText(e)), btn(t('act.retry'), () => openPlace(at), 'main', { id: 'retry' })))
    markPlace(at)
  } finally { clearTimeout(slow) }
  const back = from.startsWith(`${at}/`)
  byId('screen').scrollTop = back ? HERE.scroll[at] ?? 0 : 0
  if (document.activeElement !== document.body) return
  const row = back && document.querySelector(`#screen [data-id="${CSS.escape(restOf(from))}"] .link`)
  ;(row || byId('screen')).focus({ preventScroll: true })
}

/** Whether the person may go: open windows close first, and what is not saved is asked about once. */
async function mayLeave() {
  while (OPENED.length) if (!(await OPENED.at(-1).close())) return false
  document.querySelector('.menu')?.remove()
  return !screenOf(HERE.at)?.dirty?.() || confirmAsk(t('inv.leave_title'), t('inv.leave_body'), t('inv.leave'), true)
}
async function goTo(to) {
  if (HERE.leaving) return false
  HERE.leaving = true
  try {
    if (placeOf(to) === HERE.at) { reread(); return true }
    if (!(await mayLeave())) return false
  } finally { HERE.leaving = false }
  await openPlace(to)
  return true
}
/** Reads the open place again because the person did something. */
const reread = () => { HERE.asked = true; return refresh() }

async function peek() {
  if (!SHARED || !HERE.active || document.hidden || HERE.peeking) return
  HERE.peeking = true
  try {
    const { rev } = await call('rev')
    // The days that are left change at midnight, when nothing else does.
    if (rev !== SHARED.rev || new Date().toDateString() !== HERE.day) await refresh()
  } catch (e) { console.error(e) } finally { HERE.peeking = false }
}
setInterval(peek, 2000)
document.addEventListener('visibilitychange', peek)

// ---------- files dropped on the window ----------
/** Set by a window that takes files itself: { text, take }. */
let dropWindow = null
function dropHere() {
  if (OPENED.length) return dropWindow
  const screen = screenOf(HERE.at)
  return { text: screen?.dropText ?? (screen === SCREENS.invoice ? 'upload.drop_attach' : 'upload.drop'), take: (items) => (screen?.files ? screen.files(items) : sendFiles(items)) }
}
let coverTimer
function cover(text) {
  clearTimeout(coverTimer)
  const now = document.querySelector('.drop')
  if (!text) return now?.remove()
  if (!now) document.body.append(h('div', { class: 'drop' }, svg('up', 32), t(text)))
  // The browser says nothing when the file is carried out of the window quickly.
  coverTimer = setTimeout(cover, 700)
}
const carriesFiles = (e) => e.dataTransfer?.types.includes('Files')
addEventListener('dragover', (e) => {
  if (!carriesFiles(e)) return
  e.preventDefault()
  const here = dropHere()
  e.dataTransfer.dropEffect = here ? 'copy' : 'none'
  cover(here?.text)
})
addEventListener('dragleave', (e) => { if (!e.relatedTarget) cover() })
addEventListener('drop', (e) => {
  if (!carriesFiles(e)) return
  e.preventDefault()
  cover()
  if (e.dataTransfer.files.length) dropHere()?.take([...e.dataTransfer.files])
})

byId('screen').tabIndex = -1
onPlace(async (at) => {
  if (!HERE.turn) HERE.at = placeOf(at || TABS[0])
  else if (!(await goTo(at || TABS[0]))) markPlace(HERE.at)
})
start({
  init(m) {
    placeFrom(m)
    HERE.active = m.active !== false
    if (!HERE.turn) return openPlace(HERE.at)
    refresh()
    for (const w of OPENED) w.redraw()
  },
  async reload() {
    const { at, turn, asked } = HERE
    HERE.asked = false
    try {
      const shared = await call('state')
      const show = await screenOf(at).read(restOf(at))
      return () => {
        if (turn !== HERE.turn) return
        window.SHARED = shared
        HERE.day = new Date().toDateString()
        drawTop()
        show()
      }
    } catch (e) {
      const gone = restOf(at) && String(e?.message).includes('error.not_there')
      if (gone && turn === HERE.turn && !screenOf(at).dirty?.()) { sayError(e); markPlace(tabOf(at), true); openPlace(tabOf(at)) } else if (asked && !gone) sayError(e)
      else console.error(e)
    }
  },
  route: placeFrom,
  active(m) { HERE.active = m.active !== false; peek() },
  files(m) { if (SHARED && m.items?.length) dropHere()?.take(m.items) },
})
