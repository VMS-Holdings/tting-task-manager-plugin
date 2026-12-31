// The first screen: the meetings, the chosen one at a glance, and all minutes. Also the dialog that registers a meeting.
const PICK = { id: null, jump: false }
const HOME = {
  async load() {
    const { meetings } = await call('state')
    if (!meetings.some((m) => m.id === PICK.id)) PICK.id = (meetings.find((m) => m.date) ?? meetings[0])?.id ?? null
    return PICK.id ? call('meeting.card', { id: PICK.id }) : null
  },
  draw(card) {
    const all = S.meetings
    const top = h('div', { class: 'top' }, h('h1', {}, t('home.title')), h('span', { class: 'gap' }), btn(t('home.rules'), () => go('rules'), 'quiet', { id: 'open-rules' }),
      all.length > 0 && h('button', { type: 'button', class: 'btn main', id: 'new-meeting', onclick: openMeeting }, svg('plus'), t('home.new')))
    if (!all.length) return [top, h('section', { class: 'card first come' }, drawing(), h('p', {}, t('home.empty')), h('div', { class: 'line' }, btn(t('home.new'), openMeeting, 'main', { id: 'new-meeting' }), btn(t('home.try'), () => change(async () => { PICK.id = (await call('sample.load')).id }), '', { id: 'load-sample' })))]
    return [top, h('div', { class: 'home' }, listCard(all), card && meetingCard(card)), minutesCard(all)]
  },
}
/** Blank papers with ticks on the middle one. */
function drawing() {
  const box = h('span', { 'aria-hidden': 'true' })
  box.innerHTML = '<svg width="168" height="112" viewBox="0 0 168 112" fill="none" stroke="currentColor" stroke-width="2.500" stroke-linecap="round" stroke-linejoin="round"><rect x="8" y="24" width="50" height="66" rx="6" opacity=".5"/><path d="M18 40h30M18 52h30M18 64h20" opacity=".5"/><rect x="110" y="24" width="50" height="66" rx="6" opacity=".5"/><path d="M120 40h30M120 52h18M120 64h30" opacity=".5"/><rect x="50" y="10" width="68" height="92" rx="8" fill="var(--panel)"/><path d="M64 32l5 5 9-10M88 33h16M64 54l5 5 9-10M88 55h16M64 82h40"/></svg>'
  return box
}
function dayBox(date) {
  if (!date) return h('span', { class: 'day' }, h('b', {}, '–'))
  const d = asDate(date)
  return h('span', { class: 'day num' }, h('b', {}, d.getDate()), h('span', {}, new Intl.DateTimeFormat(lang, { month: 'short' }).format(d)))
}
function listCard(all) {
  const rows = []
  let year = Number(S.today.slice(0, 4))
  for (const m of all) {
    const own = m.date ? Number(m.date.slice(0, 4)) : year
    if (own !== year) rows.push(h('p', { class: 'year num' }, String(own)))
    year = own
    rows.push(h('button', { type: 'button', class: 'meet', id: `meet-${m.id}`, 'aria-pressed': m.id === PICK.id, onclick: () => pickMeeting(m.id) },
      dayBox(m.date), h('span', { class: 'what' }, kindChip(m.kind), h('b', {}, m.name), h('span', { class: 'dim small' }, m.place)), svg('right')))
  }
  return h('section', { class: 'card' }, h('header', {}, h('h2', {}, t('home.list')), chip(t('home.count', { n: all.length }), 'num')), h('div', { class: 'meets' }, rows))
}
async function pickMeeting(id) {
  PICK.id = id
  await load()
  if (matchMedia('(max-width: 860px)').matches) byId('chosen')?.scrollIntoView({ block: 'start', behavior: matchMedia('(prefers-reduced-motion: reduce)').matches ? 'instant' : 'smooth' })
}
function meetingCard(m) {
  const board = m.kind === 'board'
  const signText = !m.sign.board ? t('home.sign_general', { n: m.sign.members }) : t(m.sign.all ? 'home.sign_board' : 'home.sign_picked')
  const facts = [
    ['kind', t(`kind.${m.kind}`)], ['when', [fmtWhen(m), m.place].filter(Boolean).join(' · ')],
    ['who', m.voters === null ? t('home.no_roster') : t(board ? 'home.voters_board' : 'home.voters', { n: m.voters })],
    ['agenda', m.agenda.first ? t('home.agenda_more', { title: m.agenda.first, n: m.agenda.more }) : t('home.no_agenda')],
    ['signers', signText], ['open', t(m.open ? 'home.open_yes' : 'home.open_no')],
  ]
  const { n, of } = m.signed
  const done = m.status === 'signing' || m.status === 'signed'
  const step = t(`step.${m.next.step}`)
  return h('section', { class: 'card', id: 'chosen' },
    h('header', {}, h('h2', {}, m.name), m.sample && chip(t('status.sample')), statusChip(m.status)),
    h('dl', { class: 'facts' }, facts.map(([k, v]) => h('div', {}, h('dt', {}, t(`home.${k}`)), h('dd', {}, v)))),
    h('div', { class: 'signs' }, h('div', {}, h('h3', {}, t('home.signs')), h('p', { class: 'dim small' }, t(done ? 'home.signs_on' : 'home.signs_wait'))),
      h('div', {}, h('p', { class: 'n num' }, of ? t('home.signed', { n, of }) : t('home.signed_none')), h('div', { class: 'track' }, h('i', { style: `width:${of ? (n / of) * 100 : 0}%` })))),
    h('div', { class: 'acts' }, btn(m.next.n ? t('home.continue_n', { step, n: m.next.n }) : m.next.step === 'minutes' ? t('home.look') : t('home.continue', { step }), () => go(`m/${m.id}/${m.next.step}`), 'main', { id: 'continue' }),
      h('span', { class: 'gap' }), btn(t('meet.delete'), () => removeMeeting(m), 'quiet s stop', { id: 'delete-meeting' })))
}
const minutesCard = (all) => h('section', { class: 'card below' }, h('header', {}, h('h2', {}, t('home.minutes'))),
  table([t('home.doc'), t('home.date'), t('home.sign'), t('home.state')], all.map((m) => h('tr', { 'data-id': `doc-${m.id}` },
    h('td', {}, link(t('home.doc_name', { name: m.name }), () => go(`m/${m.id}/minutes`))), h('td', { class: 'num nowrap' }, m.date ? fmtDate(m.date) : '–'),
    h('td', { class: 'num nowrap' }, m.signed.of ? t('home.signed', m.signed) : '–'), h('td', {}, statusChip(m.status))))))

// ---------- the fields of a meeting ----------
const KINDS = ['regular', 'special', 'delegates', 'board']
const MEET_KEYS = ['kind', 'name', 'date', 'time', 'place', 'base_date', 'notice_date', 'chair', 'clerk', 'open']
const meetLabels = () => ({ kind: [t('meet.kind'), (v) => t(`kind.${v}`)], ...Object.fromEntries(['name', 'date', 'time', 'place'].map((k) => [k, [t(`meet.${k}`)]])), base_date: [t('meet.base')], notice_date: [t('meet.notice')], chair: [t('meet.chair')], clerk: [t('meet.clerk')], open: [t('meet.open'), (v) => t(v ? 'sheet.yes' : 'sheet.no')] })
/** `mine` is changed in place; `onchange(key)` hears of it. The day of the roster follows the date until someone sets it. */
function meetFields(mine, onchange, disabled = false) {
  const set = (key) => (e) => {
    const v = e.target.value
    if (key === 'date' && (!mine.base_date || mine.base_date === mine.date)) { mine.base_date = v || null; const box = byId('m-base'); if (box) box.value = v }
    mine[key] = ['date', 'time', 'base_date', 'notice_date'].includes(key) ? v || null : v
    onchange?.(key)
  }
  const text = (key, id, props = {}) => input(mine[key], { id, disabled, maxlength: 100, oninput: set(key), ...props })
  return h('div', { class: 'grid' },
    field(t('meet.kind'), select(mine.kind, KINDS.map((k) => [k, t(`kind.${k}`)]), { id: 'm-kind', disabled, onchange: set('kind') })),
    field(t('meet.name'), text('name', 'm-name', { placeholder: t('meet.name_example') })),
    field(t('meet.date'), text('date', 'm-date', { type: 'date' })), field(t('meet.time'), text('time', 'm-time', { type: 'time' })),
    field(t('meet.place'), text('place', 'm-place'), { cls: 'wide' }),
    field(t('meet.base'), text('base_date', 'm-base', { type: 'date' }), { hint: t('meet.base_hint') }), field(t('meet.notice'), text('notice_date', 'm-notice', { type: 'date' })),
    field(t('meet.chair'), text('chair', 'm-chair')), field(t('meet.clerk'), text('clerk', 'm-clerk')),
    h('div', { class: 'wide' }, tick(t('meet.open'), mine.open, (v) => { mine.open = v; onchange?.('open') }, { id: 'm-open', disabled }), h('p', { class: 'dim small' }, t('meet.open_hint'))))
}
function openMeeting() {
  const mine = { kind: 'regular', name: '', date: null, time: null, place: '', base_date: null, notice_date: null, chair: '', clerk: '', open: false }
  const was = JSON.stringify(mine)
  const save = () => change(async () => {
    const { id } = await call('meeting.save', mine)
    box.close(true)
    PICK.id = id
    follow(`m/${id}/info`)
  })
  const box = dialog({ title: t('meet.new'), body: h('form', { onsubmit: (e) => { e.preventDefault(); save() } }, meetFields(mine), h('button', { type: 'submit', hidden: true })), dirty: () => JSON.stringify(mine) !== was, foot: [btn(t('act.cancel'), () => box.close()), btn(t('meet.create'), save, 'main', { id: 'm-save' })] })
}
