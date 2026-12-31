// Pieces more than one screen uses.
const S = {
  tab: null, meta: null, data: {}, failed: '', pop: null, active: true,
  inbox: { show: 'waiting', text: '', kind: 'chat', person: '', company: '', more: false, csv: null, again: null, sample: null, notice: null, watch: null },
  list: { sort: 'votes', status: 'active', area: '', q: '' },
  open: { request: null, company: null },
}
const STATUSES = ['open', 'review', 'planned', 'doing', 'done', 'closed']
const PRIORITIES = ['must', 'high', 'nice']
const KINDS = ['chat', 'mail', 'review', 'meeting', 'other']
const statusOpts = () => STATUSES.map((s) => [s, t('status.' + s)])
const kindOpts = () => KINDS.map((k) => [k, t('kind.' + k)])
const priorityOpts = () => [['', t('priority.none')], ...PRIORITIES.map((p) => [p, t('priority.' + p)])]
const isShut = (status) => status === 'done' || status === 'closed'
const votes = (n) => t('votes', { n })
const place = (n) => t('rank', { n })
const unknown = (n) => n ? h('span', { class: 'soft' }, t('revenue_unknown', { n })) : null

const priorityBadge = (p) => p ? badge(t('priority.' + p), 'p-' + p) : null
const statusBadge = (s) => badge(t('status.' + s), 's-' + s)
/** Person, company, and what else is known about one quote. */
const who = (...parts) => { const known = parts.flat().filter(Boolean); return h('span', { class: 'who' }, known.length ? known.flatMap((p, i) => i ? [h('i', {}, '·'), p] : [p]) : t('evidence.nobody')) }
const areaList = () => h('datalist', { id: 'areas' }, S.meta.areas.map((a) => h('option', { value: a })))
const empty = (title, text, ...actions) => h('div', { class: 'empty' }, h('h2', {}, title), text ? h('p', {}, text) : null, actions.length ? h('div', { class: 'line center' }, actions) : null)

/** Lets the person choose one request. The ones like `like` stand first. */
function pickRequest(title, { but, like, hint }, done) {
  const st = { q: '', rows: null, turn: 0 }
  const find = async () => {
    const mine = ++st.turn
    const [all, near] = await Promise.all([call('requests.list', { status: 'all', q: st.q }), like && !st.q ? call('requests.similar', { title: like, but }) : []])
    if (mine !== st.turn) return
    const first = near.map((n) => n.id)
    st.rows = all.rows.filter((r) => r.id !== but).sort((a, b) => (first.includes(b.id) - first.includes(a.id)) || (first.includes(a.id) ? first.indexOf(a.id) - first.indexOf(b.id) : 0))
    box.replaceChildren(...list())
  }
  const list = () => !st.rows ? [h('p', { class: 'soft' }, t('common.loading'))] : st.rows.length ? st.rows.slice(0, 50).map((r) => h('button', { type: 'button', class: 'pickrow', 'data-id': 'pick' + r.id, onclick: () => done(r) },
    h('b', {}, r.title), h('span', { class: 'soft' }, votes(r.votes), ' · ', t('status.' + r.status), r.area ? ' · ' + r.area : ''))) : [h('p', { class: 'soft' }, t('list.none'))]
  const box = h('div', { class: 'picklist' }, list())
  popup(title, () => [hint ? h('p', { class: 'soft' }, hint) : null,
    input('pick', st.q, (v) => { st.q = v; find().catch((e) => toast(errorText(e), 'error')) }, { type: 'search', placeholder: t('list.search'), 'aria-label': t('list.search') }), box])
  find().catch((e) => toast(errorText(e), 'error'))
}

/** Marks where the words stand, whatever the spaces between them. */
function marked(text, quote) {
  const re = quote && new RegExp(quote.trim().split(/\s+/).map((w) => w.replace(/[.*+?^${}()|[\]\\]/g, '\\$&')).join('\\s+'))
  const m = re && re.exec(text)
  return m ? [text.slice(0, m.index), h('mark', {}, m[0]), text.slice(m.index + m[0].length)] : [text]
}
async function showText(id, quote = '', row = null) {
  let v
  try { v = await call('inbox.text', { id }) } catch (e) { return toast(errorText(e), 'error') }
  popup(t('texts.original'), () => [
    h('p', { class: 'soft' }, [t('kind.' + v.kind), v.name, moment(v.at)].filter(Boolean).join(' · ')),
    v.rows ? h('div', { class: 'original' }, v.rows.map((r) => h('div', { class: 'textrow' + (r.n === row ? ' on' : '') }, h('small', {}, [t('csv.row', { n: r.n }), r.person, r.company].filter(Boolean).join(' · ')), h('div', {}, r.n === row ? marked(r.body, quote) : r.body))))
      : h('div', { class: 'original' }, marked(v.body, quote)),
  ], { w: 680 })
  document.querySelector('.pop mark')?.scrollIntoView({ block: 'center' })
}

// ---------- the example ----------
async function addSamples() {
  const r = await send('samples.add')
  if (!r) return
  Object.assign(S.inbox, { text: r.text, sample: r.text, kind: 'chat', person: '', company: '', csv: null, again: null, show: 'waiting', notice: r.added ? { kind: 'samples' } : null })
  go('inbox')
}
async function removeSamples() {
  const n = S.meta.samples
  if (!await confirmAsk(t('samples.remove_ask'), t('samples.remove_text', n), t('samples.remove'), true)) return
  if (!await sendAway('samples.remove', {}, () => { S.open.request = S.open.company = null })) return
  Object.assign(S.inbox, { notice: null, watch: null })
  if (S.inbox.text === S.inbox.sample) S.inbox.text = ''
  toast(t('samples.removed'))
  await load(true)
}
const sampleBtn = () => workBtn('samples.add', [svg('sparkles', 15), t('samples.try')], addSamples, 'primary', { 'data-k': 'sample' })
const viewSamples = () => S.meta.samples.on ? h('div', { class: 'strip' }, h('span', {}, t('samples.on')), workBtn('samples.remove', t('samples.remove'), removeSamples, 'small', { 'data-k': 'sample-remove' })) : null
