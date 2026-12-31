// Purchase requests: what a ship asks for, up to the approval.
const REQ_FIELDS = ['number', 'title', 'kind', 'class', 'requester', 'date', 'needed', 'urgency', 'reason', 'memo']

/** The window of a request. `d` is a saved one, `found` what was read from a text (`r`). */
function requestWin(d = null, { found = null, r = null } = {}) {
  const from = d ?? { kind: 'general', class: 'spare', urgency: 'normal', date: F.today, ...found }
  const o = Object.fromEntries(REQ_FIELDS.map((k) => [k, from[k] ?? (k === 'needed' ? null : '')]))
  o.ship_id = d?.ship.id ?? found?.ship_id ?? U.ship ?? (F.ships.filter((s) => !s.hidden).length === 1 ? F.ships.find((s) => !s.hidden).id : null)
  let touched = !!r
  const touch = () => { touched = true }
  const source = r?.text ? sourceBox(r.text) : null
  const text = (k, max = 120) => input(o[k], (v) => { o[k] = v; touch() }, { maxlength: max, ...(k === 'title' && !r && { 'data-first': true }) })
  const lines = lineEditor({ lines: d?.lines ?? found?.lines, ship: () => o.ship_id, onchange: () => touch(), onfocus: (l) => l.quote && source?.show(l.quote) })
  touched = !!r
  const choose = (k, list) => pick(o[k], list, (v) => { o[k] = v; touch() })
  const day = (k) => dateInput(o[k], (v) => { o[k] = v; touch() })
  const nodes = [r && rulesNote(r.by), h('div', { class: 'form' },
    field(t('item.ship'), choose('ship_id', [['', t('item.choose_ship')], ...F.ships.filter((s) => !s.hidden || s.id === o.ship_id).map((s) => [s.id, s.name])])),
    field(t('requests.title'), text('title', 200)),
    unsureField(field(t('requests.needed'), day('needed')), found?.unsure?.includes('needed')), field(t('requests.urgency'), choose('urgency', codes('urgency', CODES.urgency))),
    field(t('requests.kind'), choose('kind', codes('request_kind', CODES.request_kind))), field(t('requests.class'), choose('class', codes('class', CODES.class))),
    field(t('requests.requester'), text('requester', 60)), field(t('requests.date'), day('date')),
    d && field(t('item.doc_number'), text('number', 40))),
  lines.node,
  h('div', { class: 'form', style: 'margin-top:12px' }, field(t('requests.reason'), h('textarea', { rows: 2, maxlength: 2000, oninput: (e) => { o.reason = e.target.value; touch() } }, o.reason)), field(t('item.memo'), h('textarea', { rows: 2, maxlength: 2000, oninput: (e) => { o.memo = e.target.value; touch() } }, o.memo)))]
  const args = () => ({ id: d?.id ?? null, ver: d?.ver ?? null, fields: { ...o, ship_id: o.ship_id ? Number(o.ship_id) : null, ...(!d && { number: undefined }) }, lines: lines.value() })
  const win = openWin({
    title: () => (d ? t('requests.edit') : t('requests.new')), tags: () => r && readTag(r.by), w: source ? 1080 : 920, flat: !!source, dirty: () => touched,
    body: () => (source ? h('div', { class: 'beside tall' }, source, h('div', { class: 'read' }, nodes)) : nodes),
    foot: () => [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), doBtn(t('requests.save'), () => store('requests.save', args, {
      look: () => win.close(true), done: async (x) => { await win.close(true); await go(`requests/${x.id}`); say(t('common.saved')) } }), 'main', { id: r ? 'read-save' : 'request-save' })],
  })
}
const pasteRequest = () => readWin({ kind: 'request', ship: U.ship, done: (r) => requestWin(null, { found: r.found, r }) })

const REQ = {
  main(d) {
    const c = d.can, more = c.edit && btn(t('common.edit'), () => requestWin(d))
    if (c.submit) return [more, doBtn(t('requests.submit'), () => act(() => call('requests.submit', { id: d.id })), 'main', { id: 'main-act' })]
    if (c.approve) return [btn(t('requests.return'), () => REQ.back(d)), btn(t('item.approve'), () => approveWin('requests.approve', [d.id]), 'main', { id: 'main-act' })]
    if (c.quote) return [more, btn(t('requests.quote'), () => quoteWin(null, d), 'main', { id: 'main-act' })]
    return more || null
  },
  back: (d) => noteWin({ title: t('requests.return_title', { number: d.number }), label: t('requests.return_reason'), confirm: t('requests.return'), need: true, work: (reason) => call('requests.return', { id: d.id, reason }) }),
  menu: (d) => [
    d.can.order && [t('requests.order'), () => orderWin(null, { request: d })],
    [t('requests.copy'), () => copyAsRequest('request', d.id)],
    [t('item.export_lines'), () => exportFile({ what: 'lines', format: 'csv', kind: 'request', id: d.id, lang: lang === 'ko' ? 'ko' : 'en' })],
    d.can.withdraw && [t('requests.withdraw'), () => act(() => call('requests.withdraw', { id: d.id }))],
    d.can.unapprove && [t('requests.unapprove'), () => act(() => call('requests.unapprove', { id: d.id }))],
    ...caseItems(d), d.can.delete && [t('common.delete'), () => drop('requests.delete', d.id, 'requests'), { danger: true }],
  ],
  page(d) {
    const table = itemTable('request', d.lines, itemCols([{ key: 'ordered', head: t('requests.ordered'), num: true, early: true, cell: (r) => qty(r.ordered) }]), { title: t('item.title', { n: d.lines.length }), more: [linesOut('request', d.id)] })
    return docPage({
      back: 'requests', tags: [stateOf('request_state', d.state), d.urgency === 'high' && state(code('flag', 'urgent'), 'late'), d.sample && sampleTag()], meta: `${d.number}, ${date(d.date)}`,
      title: d.title || t('item.untitled'), sub: d.requester && t('requests.by', { name: d.requester }), act: REQ.main(d), more: () => REQ.menu(d), kase: d.case,
      cards: [shipCard(d), card('deliveries', t('requests.needed'), [h('b', { class: d.needed && d.needed < F.today ? 'late' : null }, date(d.needed) || t('item.no_date')), h('span', { class: 'sub' }, t('requests.urgency_is', { urgency: code('urgency', d.urgency) }))]), historyCard(d.case)],
      body: [d.state === 'returned' && d.returned_reason && h('div', { class: 'trouble', style: 'margin-top:12px;padding:10px 12px' }, h('span', {}, h('b', {}, t('requests.returned_because')), ' ', d.returned_reason)),
        facts([[t('requests.kind'), code('request_kind', d.kind)], [t('requests.class'), code('class', d.class)], [t('item.approver'), d.approved_by && `${d.approved_by}, ${date(d.approved_on)}`], [t('requests.reason'), d.reason], [t('item.memo'), d.memo]]),
        filesBox('request', d.id, d.files, { lines: d.lines, onchange: refresh }), table],
    })
  },
}
/** A new request with the lines and the ship of an old document. */
async function copyAsRequest(kind, id) {
  const r = await act(() => call('requests.copy', { kind, id }))
  if (!r) return
  await go(`requests/${r.id}`)
  say(t('requests.copied', { number: r.number }))
}
/** What is done with the marked rows of a list, in place of its heading. */
const chosenBar = (name, acts) => { const set = chosenOf(name); return set.size > 0 && h('div', { class: 'chosen' }, h('b', {}, t('item.chosen', { n: set.size })), h('span', { class: 'gap' }), acts, icoBtn('x', t('item.unchoose'), () => { set.clear(); draw() })) }
const isFiltered = (name) => { const f = filterOf(name); return !!(f.text || f.state || f.flag || f.from || f.to) }
/** Why a list is empty: nothing there yet, or nothing that fits the filter. */
const noRows = (name) => h('li', { class: 'empty', style: 'min-height:160px' }, h('p', { class: 'sub' }, t('item.none_found')), btn(t('item.clear_filter'), () => { delete FILTERS[name]; reread() }))

SCREENS.requests = {
  async load(id) {
    // 'requests/new' is how another screen asks for the empty form, which is a window over the list.
    if (id === 'new') { U.id = id = null; setTimeout(requestWin) }
    const [list, doc] = await Promise.all([listOf('requests.list', 'requests'), docOf('requests.get', id)])
    return { list, doc, at: id }
  },
  draw(data, id) {
    const { list } = data, open = id != null
    const start = [btn([svg('spark'), t('requests.paste')], pasteRequest, '', { id: 'paste-request' }), btn([svg('plus'), t('requests.new')], () => requestWin(), '', { id: 'new-request' })]
    const none = !list.total && !isFiltered('requests')
    return [topBar(t('nav.requests'), h('span', { class: 'sub' }, t('item.count', { n: list.total })), h('span', { class: 'gap' }), !none && start),
      none && !open ? h('div', { class: 'scroll' }, emptyBox(t('requests.empty'), [btn(t('requests.new'), () => requestWin(), 'main', { id: 'new-request' }), btn([svg('spark'), t('requests.paste')], pasteRequest, '', { id: 'paste-request', style: 'height:36px' })])) : split('requests', {
        tools: [chosenBar('requests', btn(t('item.approve'), () => approveWin('requests.approve', [...chosenOf('requests')]))), listTools('requests', list, { set: 'request_state', flags: ['urgent'] })],
        rows: list.rows.length ? list.rows.map((r) => docRow('requests', r, { on: r.id === id, place: `requests/${r.id}`, tags: stateOf('request_state', r.state) })) : noRows('requests'), more: list.more,
        page: pageOf(data, id, REQ.page, t('requests.blank')), open })]
  },
}
