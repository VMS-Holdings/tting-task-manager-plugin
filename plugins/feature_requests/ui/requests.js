// The requests in order, one request, and adding one by hand.
const openRequest = (id) => { S.open.request = id; S.pop = null; S.data = {}; SEEN.main = 0; go('requests', true) }
const shutRequest = () => { S.open.request = null; S.data = {}; SEEN.main = 0; load(true) }

function addRequest() {
  const st = { title: '', body: '', area: '', near: [], turn: 0 }
  const near = h('div', { class: 'near' })
  const look = async () => {
    const mine = ++st.turn
    const rows = await call('requests.similar', { title: st.title }).catch(() => [])
    if (mine !== st.turn) return
    near.replaceChildren(...(rows.length ? [h('p', { class: 'soft' }, t('add.similar')), ...rows.map((r) => h('button', { type: 'button', class: 'pickrow', 'data-id': 'near' + r.id, onclick: () => openRequest(r.id) }, h('b', {}, r.title), h('span', { class: 'soft' }, votes(r.votes), ' · ', t('status.' + r.status))))] : []))
  }
  const save = async () => {
    if (!st.title.trim()) { toast(t('error.need_title'), 'info'); return focusOn('add-title') }
    const r = await send('requests.add', { title: st.title, body: st.body, area: st.area })
    if (r) openRequest(r.id)
  }
  popup(t('add.title'), () => [
    field(t('request.title'), input('add-title', st.title, (v) => { st.title = v; look() }, { maxlength: 120, placeholder: t('add.title_hint'), onkeydown: (e) => e.key === 'Enter' && !e.isComposing && save() })), near,
    field(t('request.body'), area('add-body', st.body, (v) => { st.body = v }, { rows: 4, maxlength: 5000 })),
    field(t('request.area'), input('add-area', st.area, (v) => { st.area = v }, { maxlength: 40, list: 'areas' })),
  ], { foot: () => [btn(t('common.cancel'), closePop), workBtn('requests.add', t('add.save'), save, 'primary')] })
}

// ---------- the list ----------
const setStatus = (id, status) => send('requests.update', { id, status }, 'status' + id)
const statusSelect = (r) => select('status' + r.id, r.status, statusOpts(), (v) => setStatus(r.id, v), { class: 'status s-' + r.status, 'aria-label': t('request.status') })
function viewList() {
  const f = S.list, { rows = [], total } = S.data.list ?? {}
  const set = (k, v) => { f[k] = v; load(true) }
  const filtered = f.status !== 'active' || f.area || f.q
  if (S.data.list && !S.meta.requests) return empty(t('list.first'), t('list.first_text'), sampleBtn(), btn(t('list.put'), () => go('inbox')), btn(t('add.open'), addRequest, 'quiet'))
  const num = (k, ...x) => h('td', { class: 'num' + (f.sort === k ? ' on' : ''), 'data-label': t(k === 'votes' ? 'sort.votes' : 'list.revenue') }, h('span', {}, x))
  return [
    h('div', { class: 'line bar' }, segments(t('list.sort'), f.sort, ['votes', 'revenue', 'recent'].map((k) => [k, t('sort.' + k)]), (v) => set('sort', v)),
      select('f-status', f.status, [['active', t('list.active')], ['all', t('list.all')], ...statusOpts()], (v) => set('status', v), { 'aria-label': t('request.status') }),
      select('f-area', f.area, [['', t('list.any_area')], ...S.meta.areas.map((a) => [a, a])], (v) => set('area', v), { 'aria-label': t('request.area') }),
      input('f-q', f.q, (v) => { f.q = v; load() }, { type: 'search', class: 'search', placeholder: t('list.search'), 'aria-label': t('list.search') }),
      h('span', { class: 'grow' }), btn([svg('plus', 15), t('add.open')], addRequest, 'primary', { 'data-k': 'add' })),
    !S.data.list ? null : !rows.length ? empty(t('list.none'), '', filtered ? btn(t('list.clear'), () => { Object.assign(f, { status: 'active', area: '', q: '' }); load(true) }) : null)
      : h('table', { class: 'list ranked' }, h('thead', {}, h('tr', {}, h('th', { class: 'no' }, t('list.rank')), h('th', {}, t('request.title')), h('th', { class: 'num' }, t('sort.votes')), h('th', { class: 'num' }, t('list.revenue')), h('th', { class: 'num wide' }, t('priority.must')), h('th', {}, t('request.status')), h('th', { class: 'wide' }, t('request.area')))),
        h('tbody', {}, rows.map((r) => h('tr', { 'data-id': 'request' + r.id, onclick: (e) => { if (!e.target.closest('select, button')) openRequest(r.id) } },
          h('td', { class: 'no' }, comma(r.rank)),
          h('td', { class: 'name' }, link(r.title, () => openRequest(r.id), { 'data-k': 'open' + r.id }), f.sort === 'recent' ? h('div', { class: 'soft' }, day(r.last_at ?? r.created_at)) : null),
          num('votes', comma(r.votes)), num('revenue', money(r.revenue), unknown(r.revenue_unknown)), h('td', { class: 'num wide' }, r.must ? comma(r.must) : '-'),
          h('td', { class: 'at' }, statusSelect(r)), h('td', { class: 'wide' }, h('div', { class: 'words' }, r.area)))))),
    total ? h('p', { class: 'soft' }, t('list.total', { n: total })) : null,
    areaList(),
  ]
}

// ---------- one request ----------
function evidenceForm(r, e) {
  const st = { quote: e?.quote ?? '', person: e?.person ?? '', company: e?.company ?? '', priority: e?.priority ?? '' }
  const save = async () => {
    if (!st.quote.trim()) { toast(t('error.need_quote'), 'info'); return focusOn('ev-quote') }
    if (await send(e ? 'requests.update_evidence' : 'requests.add_evidence', { ...(e ? { evidence_id: e.id } : { id: r.id }), ...st }, 'evidence')) closePop()
  }
  popup(t(e ? 'evidence.edit' : 'evidence.add'), () => [
    field(t('evidence.quote'), area('ev-quote', st.quote, (v) => { st.quote = v }, { rows: 4, maxlength: 1000, placeholder: t('evidence.quote_hint') })),
    h('div', { class: 'fields two' }, field(t('evidence.person'), input('ev-person', st.person, (v) => { st.person = v }, { maxlength: 60 })), field(t('evidence.company'), input('ev-company', st.company, (v) => { st.company = v }, { maxlength: 80 }))),
    field(t('evidence.priority'), select('ev-priority', st.priority, priorityOpts(), (v) => { st.priority = v })),
  ], { foot: () => [btn(t('common.cancel'), closePop), workBtn('evidence', t('common.save'), save, 'primary')] })
}
async function moveEvidence(e, to) {
  const r = await send('requests.move_evidence', { evidence_id: e.id, to })
  if (r) toast(t('evidence.moved', { title: r.title }))
}
async function removeEvidence(e) { if (await confirmAsk(t('evidence.remove_ask'), e.quote, t('common.remove'), true)) await send('requests.remove_evidence', { evidence_id: e.id }) }
function viewEvidence(r) {
  return h('section', {}, h('div', { class: 'line' }, h('h2', { class: 'grow' }, t('evidence.title', { n: r.evidence.length })), btn([svg('plus', 15), t('evidence.add')], () => evidenceForm(r), 'small', { 'data-k': 'ev-add' })),
    r.evidence.length ? h('ul', { class: 'evidence' }, r.evidence.map((e, i) => h('li', { class: 'quote', id: 'e' + e.id, tabindex: '-1' }, h('q', {}, e.quote),
      h('div', { class: 'line' }, h('span', { class: 'soft no' }, i + 1), who(e.person, e.company && h('span', {}, e.company, ' ', h('span', { class: 'soft' }, `(${e.revenue == null ? t('company.unknown') : money(e.revenue)})`))), priorityBadge(e.priority), h('span', { class: 'soft' }, [e.kind && t('kind.' + e.kind), day(e.at)].filter(Boolean).join(' · ')), h('span', { class: 'grow' }),
        h('span', { class: 'tools' }, e.text_id ? icoBtn('text', t('evidence.original'), () => showText(e.text_id, e.quote, e.row)) : null, icoBtn('edit', t('evidence.edit'), () => evidenceForm(r, e)),
          icoBtn('move', t('evidence.move'), () => pickRequest(t('evidence.move'), { but: r.id, like: e.quote }, (to) => { closePop(); moveEvidence(e, to.id) })), icoBtn('split', t('evidence.split'), () => moveEvidence(e)), icoBtn('trash', t('common.remove'), () => removeEvidence(e)))))))
      : empty(t('evidence.none'), '', btn(t('evidence.add'), () => evidenceForm(r), 'primary')))
}
const flash = (id) => { const el = byId('e' + id); if (!el) return; el.scrollIntoView({ block: 'center' }); el.focus({ preventScroll: true }); el.classList.add('flash'); setTimeout(() => byId('e' + id)?.classList.remove('flash'), 1600) }
function viewSummary(r) {
  const s = r.summary, busy = r.summary_state === 'busy', enough = r.evidence.length > 1
  const run = () => send('requests.summarize', { id: r.id })
  const number = (id) => r.evidence.findIndex((e) => e.id === id) + 1
  return h('section', { class: 'summary', id: 'summary' },
    h('div', { class: 'line' }, svg('sparkles'), h('h2', { class: 'grow' }, t('summary.title')),
      busy ? h('span', { class: 'line soft', role: 'status' }, spin(), t('summary.busy')) : s && !r.summary_old && r.summary_state !== 'failed' ? null : btn(t(s || r.summary_state ? 'summary.again' : 'summary.run'), run, 'small', { disabled: !enough, 'data-k': 'sum' })),
    r.summary_state === 'failed' ? h('p', { class: 'bad' }, t('summary.failed')) : null,
    !enough && !s ? h('p', { class: 'soft' }, t('summary.need')) : !s && !busy && !r.summary_state ? h('p', { class: 'soft' }, t('summary.hint')) : null,
    s ? [r.summary_old && !busy ? h('p', { class: 'warntext' }, t('summary.old')) : null, h('p', { class: 'problem' }, s.problem),
      s.splits.length ? [h('h3', {}, t('detail.splits')), h('ul', { class: 'dots' }, s.splits.map((x) => h('li', {}, x.text, ' ', x.evidence.filter(number).sort((a, b) => number(a) - number(b)).map((id) => h('button', { type: 'button', class: 'ref', 'aria-label': t('summary.ref', { n: number(id) }), onclick: () => flash(id) }, number(id))))))] : null,
      s.questions.length ? [h('h3', {}, t('detail.questions')), h('ul', { class: 'dots' }, s.questions.map((q) => h('li', {}, q)))] : null,
      h('div', { class: 'line' }, h('span', { class: 'soft grow' }, t(s.used < s.of ? 'summary.part' : 'summary.all', { n: s.used }), ' · ', moment(s.at)), workBtn('requests.keep_summary', t('summary.keep'), async () => { if (await send('requests.keep_summary', { id: r.id })) toast(t('summary.kept')) }, 'small', { 'data-k': 'sum-keep' }))] : null)
}
function historyText(x) {
  if (x.what === 'made') return t('history.made')
  if (x.what === 'merged') return t('history.merged', { title: x.was?.title ?? '' })
  return t('history.status', { was: t('status.' + x.was), now: t('status.' + x.now) })
}
function mergeInto(r) {
  pickRequest(t('merge.title'), { but: r.id, like: r.title, hint: t('merge.hint', { title: r.title }) }, async (into) => {
    let look
    try { look = await call('requests.merge_look', { into: into.id, from: r.id }) } catch (e) { return toast(errorText(e), 'error') }
    const line = (k, v) => [h('dt', {}, k), h('dd', {}, v)]
    popup(t('merge.title'), () => [h('dl', {}, line(t('merge.goes'), look.from), line(t('merge.stays'), look.into), line(t('merge.moves'), t('inbox.evidence', { n: look.moves })), line(t('merge.votes'), votes(look.votes)), line(t('merge.revenue'), [money(look.revenue), ' ', unknown(look.revenue_unknown)])), h('p', { class: 'warntext' }, t('merge.no_undo'))],
      { foot: () => [btn(t('common.cancel'), closePop), workBtn('requests.merge', t('merge.run'), async () => { if (await sendAway('requests.merge', { into: into.id, from: r.id }, () => { S.open.request = into.id })) { toast(t('merge.done')); openRequest(into.id) } }, 'danger')] })
  })
}
async function removeRequest(r) {
  if (await confirmAsk(t('request.remove_ask', { title: r.title }), t('request.remove_text', { n: r.evidence.length }), t('common.remove'), true) && await call('requests.remove', { id: r.id }).then(() => true, (e) => toast(errorText(e), 'error'))) shutRequest()
}
function viewRequest(r) {
  const save = (k) => (v) => send('requests.update', { id: r.id, [k]: v }, 'update-' + k)
  const tile = (label, value, more) => h('div', { class: 'tile' }, h('span', {}, label), h('b', {}, value), more)
  return [
    h('div', { class: 'line' }, btn([svg('back', 15), t('request.back')], shutRequest, 'quiet', { 'data-k': 'back' }), h('span', { class: 'grow' }), btn([svg('merge', 15), t('merge.open')], () => mergeInto(r), 'small', { 'data-k': 'merge' }), btn([svg('trash', 15), t('request.remove')], () => removeRequest(r), 'small', { 'data-k': 'remove' })),
    h('section', { class: 'about' }, keep('r-title' + r.id, r.title, save('title'), { class: 'h1', maxlength: 120, 'aria-label': t('request.title') }),
      h('div', { class: 'tiles' }, tile(t('sort.votes'), comma(r.votes)), tile(t('tabs.companies'), comma(r.companies)), tile(t('list.revenue'), money(r.revenue), unknown(r.revenue_unknown)), tile(t('priority.must'), comma(r.must))),
      h('div', { class: 'fields two' }, field(t('request.status'), statusSelect(r)), field(t('request.area'), keep('r-area' + r.id, r.area, save('area'), { maxlength: 40, list: 'areas', placeholder: t('request.no_area') }))),
      field(t('request.body'), keep('r-body' + r.id, r.body, save('body'), { rows: Math.min(14, Math.max(3, r.body.split('\n').length + Math.floor(r.body.length / 70))), maxlength: 5000, placeholder: t('request.no_body') }, 'textarea'))),
    viewSummary(r), viewEvidence(r),
    h('section', {}, h('h2', {}, t('history.title')), h('ul', { class: 'history' }, r.history.map((x) => h('li', {}, h('time', {}, moment(x.at)), h('span', {}, historyText(x), x.what === 'merged' && x.was?.body ? h('details', {}, h('summary', {}, t('request.body')), x.was.body) : null))))),
    areaList(),
  ]
}
SCREENS.requests = {
  load: async () => {
    if (S.open.request == null) return { list: await call('requests.list', S.list) }
    try { return { one: await call('requests.get', { id: S.open.request }) } } catch (e) {
      if (!/error\.no_request/.test(e.message)) throw e
      toast(errorText(e), 'info')
      S.open.request = null
      return { list: await call('requests.list', S.list) }
    }
  },
  view: () => S.open.request == null ? viewList() : S.data.one ? viewRequest(S.data.one) : null,
}
