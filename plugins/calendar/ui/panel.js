// The drawer at the side: a day, an event, a date of another place, or a text to read.
let P = null
/** `leave`: may it be closed? `back`: what Escape does first. */
function openPanel(id, title, body, { foot = null, wide = false, leave = async () => true, first = null, submit = null } = {}) {
  const from = P ? P.from : { el: document.activeElement, at: handle(document.activeElement) }
  P = { id, from, leave, foot: h('footer', {}, foot), escape: null }
  byId('app').inert = true
  const inner = h(submit ? 'form' : 'div', { id, class: 'inside', ...(submit && { novalidate: true, oninput: clearBad, onsubmit: (e) => { e.preventDefault(); submit() } }) }, h('div', { class: 'content' }, body), foot && P.foot)
  put('panel', h('div', { class: 'scrim', onclick: closePanel }), h('div', { class: 'sheet' + (wide ? ' wide' : ''), role: 'dialog', 'aria-modal': 'true', 'aria-label': title, tabindex: -1 },
    h('header', {}, h('h2', {}, title), icoBtn('x', t('day.close'), closePanel, { id: 'panel-close' })), inner))
  ;(first ?? byId('panel').querySelector('.sheet')).focus()
}
async function closePanel() {
  if (!P || P.asking) return
  const mine = P
  P.asking = true
  const go = await P.leave()
  mine.asking = false
  if (go && P === mine) shutPanel()
}
function shutPanel() {
  const from = P?.from
  P = null
  byId('app').inert = false
  put('panel')
  const back = from?.el?.isConnected ? from.el : from?.at && document.querySelector(from.at)
  if (back && back !== document.body) back.focus({ preventScroll: true })
}

function openDay(day) {
  const d = S.days.find((x) => x.date === day)
  if (!d) return
  openPanel('day-panel', dayText(day), dayRows(d), { foot: [h('span', { class: 'gap' }), btn([svg('plus', 15), t('day.add')], () => newEvent({ start: day }), 'accent', { id: 'day-add' })] })
}
/** From a card: the day may be outside of what is on the screen. */
async function seeDay(day) {
  if (!S.days.some((d) => d.date === day)) await goTo(day)
  openDay(day)
}

function openFrom(i, day) {
  const where = t('other.' + i.source)
  const open = () => {
    if (i.sample || !i.open) return say(t('sample.tapped'))
    post(i.open)
    shutPanel()
  }
  const before = plus(i.start, -1), start = before < S.today ? S.today : before
  openPanel('from-panel', t('from.title'), [
    h('h3', { class: 'big' }, itemTitle(i), i.sample && tag(t('sample.mark'))),
    h('p', {}, daysText(i.start, i.end), (i.start_time || i.at) && ` · ${itemTime(i)}`),
    i.place && h('p', {}, i.place),
    h('p', { class: 'source', 'data-from': i.source }, unseen(t('from.source')), svg(i.source, 15), where),
    h('p', { class: 'hint' }, t('from.fixed')),
    h('div', { class: 'acts' }, btn(t('from.open', { source: where }), open, 'accent', { id: 'from-open' }), i.deadline && btn(t('from.prepare'), () => newEvent({ title: t('from.prepare_title', { title: i.title }), start, prepares: i.key }), '', { id: 'from-prepare' })),
  ])
}

const lastList = () => (listOf(S.last_list) ?? S.lists[0]).id
function newEvent(some = {}) {
  const start = some.start ?? (S.today >= S.from && S.today <= S.to && !outside(S.today) ? S.today : S.days.find((d) => !outside(d.date)).date)
  eventForm({ title: '', list: lastList(), start, end: start, start_time: null, end_time: null, place: '', note: '', repeat: null, prepares: null, ...some })
}
async function openEvent(id, day) {
  let e
  try { e = (await call('event.get', { id, day })).event } catch (err) { sayError(err); return load() }
  eventForm(e, id)
}

/** A repeating event shows the day that was pressed. `all` moves the first day by as much as that day was moved. */
function eventForm(saved, id = null) {
  const again = !!saved.repeat, day = again ? saved.day ?? saved.start : saved.start
  const e = { ...structuredClone(saved), start: day, end: plus(saved.end, daysTo(saved.start, day)) }
  const was = JSON.stringify(e)
  const changed = () => JSON.stringify(e) !== was
  const title = h('input', { id: 'e-title', value: e.title, autocomplete: 'off', placeholder: t('event.title_hint'), 'data-field': 'title', oninput: (ev) => { e.title = ev.target.value } })
  const repeat = repeatFields(e, { id: 'e-repeat' })
  const field = (name, control) => h('label', { class: 'field' }, h('span', { class: 'name' }, t('event.' + name)), control, reason(name))
  const dot = h('i', { class: 'swatch', 'data-color': listOf(e.list)?.color })
  const body = [
    field('title', title),
    e.prepares && h('p', { class: 'hint prepares' }, svg('prepare', 14), t('event.prepares')),
    whenFields(e, { ids: { all_day: 'e-all-day', start: 'e-start', start_time: 'e-start-time', end: 'e-end', end_time: 'e-end-time' }, onstart: repeat.follow }),
    h('div', { class: 'field' }, h('span', { class: 'name' }, t('event.repeat')), repeat.box),
    field('list', h('span', { class: 'withdot' }, dot, select(e.list, S.lists.map((l) => [l.id, l.name]), (v) => { e.list = Number(v); dot.dataset.color = listOf(e.list).color }, { id: 'e-list', 'data-field': 'list' }))),
    field('place', h('input', { id: 'e-place', value: e.place ?? '', autocomplete: 'off', 'data-field': 'place', oninput: (ev) => { e.place = ev.target.value } })),
    field('note', h('textarea', { id: 'e-note', rows: 4, value: e.note ?? '', 'data-field': 'note', oninput: (ev) => { e.note = ev.target.value } })),
  ]
  const usual = () => [id && btn(t('event.delete'), () => again ? ask('which_delete', remove) : remove(), 'danger', { id: 'e-delete' }), h('span', { class: 'gap' }), h('button', { type: 'submit', class: 'btn accent', id: 'e-save' }, t('event.save'))]
  function ask(question, then) {
    const back = () => { P.escape = null; P.foot.replaceChildren(...usual().filter(Boolean)); byId('e-save').focus() }
    P.escape = back
    P.foot.replaceChildren(h('div', { id: 'which', role: 'group', 'aria-label': t('event.' + question) }, h('p', {}, t('event.' + question)), h('div', { class: 'acts' },
      btn(t('event.only'), () => { back(); then(day) }, '', { id: 'only' }), btn(t('event.all'), () => { back(); then(null) }, '', { id: 'all' }), h('span', { class: 'gap' }), btn(t('event.back'), back, 'quiet'))))
    byId('only').focus()
  }
  const save = once(async (only) => {
    const event = structuredClone(e)
    if (again && only) event.repeat = null
    if (again && !only && isDay(e.start) && isDay(e.end)) {
      const length = daysTo(e.start, e.end)
      event.start = byId('e-start').value = e.start = plus(saved.start, daysTo(day, e.start))
      event.end = byId('e-end').value = e.end = plus(event.start, length)
    }
    const button = byId('e-save')
    button.disabled = true
    button.textContent = t('event.saving')
    try {
      const r = await call('event.save', { event, ...(id && { id }), ...(only && { only }), ...(e.prepares && { prepares: e.prepares }) })
      if (r.bad) return showBad(byId('event-panel'), r.bad)
      shutPanel()
      mark([r.id])
      await reveal([event.list])
      await showDay(event.start)
      say(t('event.saved'))
    } finally {
      button.disabled = false
      button.textContent = t('event.save')
    }
  })
  const remove = once(async (only) => {
    const { removed } = await call('event.delete', { id, ...(only && { only }) })
    shutPanel()
    await load()
    say(t('event.deleted'), { ms: 10000, act: [t('event.undo'), () => run(async () => { mark([(await call('event.restore', { removed })).id]) })] })
  })
  openPanel('event-panel', t(id ? 'event.edit' : 'event.new'), body, {
    foot: usual(), first: title,
    submit: () => id && again ? ask('which_save', save) : save(null),
    leave: async () => !changed() || confirmAsk(t('event.leave_ask'), t('event.leave_body'), t('event.leave'), true),
  })
}
/** What was just saved is seen: its calendar is turned on. */
const reveal = (lists) => Promise.all([...new Set(lists)].filter((id) => listOf(id) && !listOf(id).shown).map((id) => call('show', { id, on: true })))
/** Loads, and moves when the day is not on the screen. */
const showDay = (day) => isDay(day) && (day < S.from || day > S.to) ? goTo(day) : load()
