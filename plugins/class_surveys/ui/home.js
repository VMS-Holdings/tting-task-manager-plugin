// Home: which vessels need what, the few to look at first, and what has been asked for.
function drawHome() {
  if (!V.total && !V.company) return h('div', { class: 'card' }, nothing(t('first.fleet'), btn(t('fleet.manage'), openFleets)))
  return h('div', { class: 'home' }, fleetCard(), firstCard(), tableCard())
}
function fleetCard() {
  const show = (state) => { clearVesselFilter(); vesselFilter.state = state; go('vessels') }
  const box = (s) => h('button', { type: 'button', id: `state-${s}`, class: s === 'overdue' && V.counts[s] ? 'hot' : V.counts[s] ? '' : 'zero', onclick: () => show(s) }, statePic(s), h('span', {}, h('b', {}, comma(V.counts[s])), ' ', t(`state.${s}`)))
  const line = (icon, text, onclick, id) => h('li', {}, h('button', { type: 'button', id, onclick }, icon, h('span', {}, text)))
  const bookings = (status) => { bookingFilter.status = status; go('bookings') }
  return h('section', { class: 'card', id: 'fleet-card' },
    h('header', {}, h('h2', {}, t('home.status'))),
    h('div', { class: 'fleet' }, ring(V.counts, V.total, show), h('div', { class: 'boxes' }, ['overdue', 'due', 'none', 'soon', 'later'].map(box))),
    h('h3', {}, t('home.requested_title')),
    h('ul', { class: 'lines' },
      line(svg('anchor', 17), t('home.requested', { n: V.requested }), () => bookings('requested'), 'requested'),
      line(svg('turn', 17), t('home.ongoing', { n: V.ongoing }), () => bookings('ongoing'), 'ongoing'),
      V.company && line(svg('building', 17), [t('home.company', { name: V.company.name, state: t(`state.${V.company.state}`) }), statePic(V.company.state, { size: 15 }), V.company.warn && h('span', { class: 'bad' }, t('home.company_warn'))], () => go('vessels', { vessel: 'company' }), 'company')),
    h('footer', {}, btn(t('home.book'), () => openBooking({}), '', { id: 'book' }), btn(t('home.vessel_list'), () => { clearVesselFilter(); go('vessels') }, 'fill', { id: 'vessel-list' })))
}
function firstCard() {
  const row = (i) => h('li', { 'data-id': `item-${i.id}` }, h('button', { type: 'button', 'data-item': i.id, onclick: () => openItem(i.id) },
    statePic(i.state, { named: true }),
    h('span', {}, h('b', {}, whose(i)), h('span', { class: 'sub' }, itemTitle(i), i.booking && [' ', h('span', { class: 'tag sea' }, t(`status.${i.booking.status}`))])),
    h('span', { class: 'when' }, h('span', { class: 'date' }, i.due ?? t('item.no_date')), h('span', { class: `left t-${i.state}` }, leftText(i.left)))))
  return h('section', { class: 'card', id: 'first-card' },
    h('header', {}, h('h2', {}, t('home.first')), h('button', { type: 'button', class: 'link', onclick: () => go('schedule') }, t('home.see_schedule'))),
    V.first.length ? h('ul', { class: 'first-list' }, V.first.map(row)) : nothing(t('home.first_empty')))
}
function tableCard() {
  return h('section', { class: 'card wide', id: 'surveys' },
    h('header', {}, h('h2', {}, t('home.table'))),
    V.bookings.length ? bookingTable(V.bookings) : nothing(t('home.table_empty'), btn(t('home.book'), () => openBooking({}))),
    V.bookings.length > 0 && h('footer', {}, btn(t('home.see_all'), () => { bookingFilter.status = ''; go('bookings') }, '', { id: 'see-all' })))
}
/** One line that ends in dots when it is long, and says the whole of it to the pointer. */
const clip = (text, cls = '') => (text ? h('span', { class: `clip ${cls}`, title: text }, text) : '')
/** Two lines at the most, the whole of it to the pointer. A button cannot be cut itself. */
const two = (text) => (text ? h('span', { class: 'two', title: text }, text) : '')
/** A finished visit shows the day the surveys were done, not the one that was planned. */
const visitOf = (b) => { const on = b.status === 'done' && b.items.map((i) => i.done_on).filter(Boolean).sort().at(-1); return on ? t('item.done', { date: on }) : b.attend ?? '' }
/** The same table on home and, with two more columns, on the bookings tab. On a vessel's own page its name is left out. */
function bookingTable(rows, full = false, named = true) {
  const head = [named && 'for', full && 'items', 'office', full && 'port', 'attend', 'status'].filter(Boolean)
  return h('table', { class: `folds${full && named ? '' : ' keep'}` },
    h('thead', {}, h('tr', {}, head.map((k) => h('th', { scope: 'col' }, t(`table.${k}`))))),
    h('tbody', {}, rows.map((b) => h('tr', { 'data-id': `booking-${b.id}`, 'data-go': b.id, onclick: () => openBooking({ id: b.id }) },
      named && h('td', { class: 'main' }, h('button', { type: 'button', class: 'link' }, two(whose(b)))),
      full && h('td', { class: named ? 'rest' : 'main' }, named ? two(b.items.map(itemTitle).join(', ')) : h('button', { type: 'button', class: 'link' }, two(b.items.map(itemTitle).join(', ') || t('common.none')))),
      h('td', { class: 'rest' }, two(b.office)),
      full && h('td', { class: 'rest' }, clip(b.port)),
      h('td', { class: 'side date' }, visitOf(b)),
      h('td', { class: 'side status' }, t(`status.${b.status}`))))))
}

// ---------- before anything is there ----------
const SCENE = `<svg viewBox="0 0 320 170" fill="none" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true">
<circle cx="236" cy="52" r="30" fill="var(--r-due)" opacity=".7"/>
<path d="M22 118h196l-22 34H48Z" fill="var(--sea)"/><path d="M29 128h183" stroke="var(--on-sea)" stroke-width="2" opacity=".5"/>
<path d="M44 118V74h46v44Z" fill="var(--card)" stroke="var(--sea-ink)" stroke-width="2.5"/><path d="M54 86h8M70 86h8M54 100h8M70 100h8" stroke="var(--sea-ink)" stroke-width="4"/>
<path d="M58 74V54h14v20" fill="var(--r-overdue)" stroke="var(--sea-ink)" stroke-width="2.5"/>
<path d="M104 118V96h26v22M136 118V96h26v22M168 118V96h26v22" fill="var(--sea-soft)" stroke="var(--sea-ink)" stroke-width="2.5"/>
<path d="M8 158c9 0 9-5 18-5s9 5 18 5 9-5 18-5 9 5 18 5 9-5 18-5 9 5 18 5 9-5 18-5 9 5 18 5 9-5 18-5 9 5 18 5 9-5 18-5 9 5 18 5 9-5 18-5 9 5 18 5 9-5 18-5 9 5 18 5" stroke="var(--sea-ink)" stroke-width="2.5" opacity=".55"/>
<g transform="rotate(5 262 84)"><rect x="222" y="30" width="80" height="104" rx="4" fill="var(--card)" stroke="var(--sea-ink)" stroke-width="2.5"/><path d="M236 48h52M236 60h40M236 72h46" stroke="var(--box)" stroke-width="4"/><circle cx="262" cy="104" r="16" fill="var(--r-later)" stroke="var(--s-later)" stroke-width="2.5"/><path d="m254 104 6 6 10-12" stroke="var(--s-later)" stroke-width="3"/></g></svg>`
function startView() {
  const pic = h('div', {})
  pic.innerHTML = SCENE
  return h('div', { class: 'start' }, pic, h('h1', {}, t('first.title')), h('p', {}, t('first.body')),
    h('div', { class: 'acts' }, btn([svg('scan'), t('first.read')], () => openRead(), 'fill', { id: 'start-read' }), btn(t('first.add'), () => openVessel(null), '', { id: 'start-add' }), btn(t('first.sample'), () => change(() => call('sample.load')), '', { id: 'start-sample' })))
}
