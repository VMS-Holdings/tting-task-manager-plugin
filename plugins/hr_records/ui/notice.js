// The announcement: which moves go in, the words around them, and copying it. Nothing is sent.
/** `{ batch, ids, rows, on, tone, title, open, close, by, stale, busy }` */
let N = null

async function openNotice(what) {
  N = null
  openPanel({ kind: 'notice', place: `notice-${what.batch ? 'b' + what.batch : what.ids.slice(0, 50).join('.')}` }, { over: !!U.panel, first: '#panel-close' })
  try {
    const r = await call('notice.open', what)
    N = { ...r, on: new Set(r.rows.filter((x) => x.on).map((x) => x.id)), tone: r.tone || 'polite', busy: false, touched: !!r.saved }
    paint('panel')
    whenDrawn(() => byId('notice-write')?.focus({ preventScroll: true }))
  } catch (e) {
    sayError(e)
    if (U.panel?.kind === 'notice') U.panel.prev ? goBack() : closePanel()
    if (!/error\.gone/.test(String(e?.message))) return
    // Canceled meanwhile, by the assistant for one.
    chosen.clear()
    if (what.batch && W.done?.batch === what.batch) W.done = null
    await load()
  }
}
const noticeRows = () => N.rows.filter((r) => N.on.has(r.id))
const noticeIds = () => noticeRows().map((r) => r.id)
let noticeTimer
function keepNotice() {
  if (!N.batch) return
  clearTimeout(noticeTimer)
  const { batch, tone, title, open, close, by } = N
  const ids = noticeIds()
  noticeTimer = setTimeout(() => call('notice.save', { batch, ids, tone, title, open, close, by }).catch(console.error), 600)
}
/** Until someone or the model wrote something, the set words follow what was chosen. */
async function plainWords() {
  if (N.touched || !N.on.size) return
  const mine = N
  await guard(async () => {
    const r = await call('notice.plain', { ids: noticeIds() })
    if (N !== mine || N.touched) return
    Object.assign(N, r)
    paint('panel')
  })
}
async function writeNotice() {
  const mine = N
  if (N.busy || !N.on.size) return
  N.busy = true
  paint('panel')
  await guard(async () => {
    const r = await call('notice.write', { ids: noticeIds(), tone: N.tone })
    if (N !== mine) return
    Object.assign(N, r, { stale: false, touched: true, wrote: true })
    keepNotice()
  })
  mine.busy = false
  if (N === mine) paint('panel')
  whenDrawn(() => byId(N?.by === 'model' ? 'notice-copy' : 'notice-write')?.focus({ preventScroll: true }))
}
const byDay = () => {
  const days = new Map()
  for (const r of [...noticeRows()].sort((a, b) => a.date.localeCompare(b.date))) days.has(r.date) ? days.get(r.date).push(r) : days.set(r.date, [r])
  return [...days]
}
const lineWhat = (r, l) => l.f === 'status' ? t('kind.' + r.kind) : t('field.' + l.f)
/** Plain lines, so that it reads the same wherever it is pasted. */
function noticeText() {
  const said = (r) => r.lines.length
    ? r.lines.map((l) => `${r.name}: ${onlyTo(l) ? t('kind.' + r.kind) + ' ' : ''}${diffText(l, l.f !== 'org')}`) : [`${r.name}: ${r.title ?? t('kind.' + r.kind)}`]
  const days = byDay().map(([day, rows]) => [`[${dayText(day)}]`, ...rows.flatMap(said)].join('\n'))
  return [N.title, N.open, ...days, N.close].map((s) => s?.trim()).filter(Boolean).join('\n\n')
}
async function copyNotice() {
  if (await toClipboard(noticeText())) return say(t('notice.copied'))
  say(t('error.failed'), { error: true })
}

function noticeBody() {
  if (!N) return h('p', { class: 'dim', role: 'status' }, spin(), ' ', t('common.loading'))
  const type = (k) => (x) => { N[k] = x; N.touched = true; keepNotice() }
  const secret = noticeRows().some((r) => r.private)
  return h('div', { id: 'notice' },
    h('div', { class: 'nleft' },
      h('fieldset', {}, h('legend', {}, t('notice.which')), h('ul', { class: 'things' }, N.rows.map((r) => h('li', {}, h('label', { class: 'check top' },
        h('input', { type: 'checkbox', checked: N.on.has(r.id), 'data-notice-row': r.id, onchange: (e) => { e.target.checked ? N.on.add(r.id) : N.on.delete(r.id); paint('panel'); plainWords(); if (N.touched) keepNotice() } }),
        h('span', {}, h('b', {}, r.name), ' ', kindTag(r.kind), h('span', { class: 'sub num block' }, dayText(r.date)))))))),
      secret && h('p', { class: 'note', role: 'status' }, t('notice.private')),
      h('fieldset', { class: 'tones' }, h('legend', {}, t('notice.tone')), ['polite', 'light'].map((k) => h('label', { class: 'check' }, h('input', { type: 'radio', name: 'tone', id: 'tone-' + k, checked: N.tone === k, onchange: () => { N.tone = k; if (N.touched) keepNotice(); paint('panel') } }), t('notice.' + k)))),
      btn(N.busy ? [spin(), t('notice.writing')] : [svg('ai', 15), t(N.wrote || N.by ? 'notice.again' : 'notice.write')], writeNotice, N.by === 'model' && !N.stale ? '' : 'accent', { id: 'notice-write', disabled: N.busy || !N.on.size }),
      h('p', { class: 'hint' }, t('notice.sent_to_ai'))),
    h('div', { class: 'nright' + (N.busy ? ' busy' : '') },
      N.stale && h('p', { class: 'note', role: 'status' }, t('notice.stale')),
      N.wrote && N.by === 'rules' && h('p', { class: 'note', role: 'status' }, t('notice.by_rules')),
      field(t('notice.head'), liveBox({ id: 'notice-title', maxlength: 60, readOnly: N.busy }, N.title, type('title'))),
      field(t('notice.open'), liveBox({ id: 'notice-open', rows: 3, readOnly: N.busy }, N.open, type('open'), 'textarea')),
      N.on.size ? byDay().map(([day, rows]) => h('div', { class: 'nday' }, h('h3', { class: 'num' }, dayText(day)), h('table', { class: 'ntable' },
        h('thead', {}, h('tr', {}, ['name', 'what', 'from', 'to'].map((k) => h('th', { scope: 'col' }, t('notice.col_' + k))))),
        h('tbody', {}, rows.flatMap((r) => (r.lines.length ? r.lines : [{ f: 'status', from: '', to: r.title ?? '' }]).map((l, i) => h('tr', { class: i ? 'more' : '' }, h('th', { scope: 'row' }, i ? h('span', { class: 'unseen' }, r.name) : r.name), h('td', {}, lineWhat(r, l)), h('td', {}, shown(l.from)), h('td', {}, h('b', {}, shown(l.to)))))))))) : h('p', { class: 'empty' }, t('notice.empty')),
      field(t('notice.close'), liveBox({ id: 'notice-end', rows: 2, readOnly: N.busy }, N.close, type('close'), 'textarea'))))
}
const noticeFoot = () => N ? [h('span', { class: 'gap' }), btn([svg('copy', 15), t('notice.copy')], copyNotice, N.by === 'model' && !N.stale ? 'accent' : '', { id: 'notice-copy', disabled: !N.on.size })] : []
