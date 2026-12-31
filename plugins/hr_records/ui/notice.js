// The announcement: which moves go in, the words around them, and copying it. Nothing is sent.
/** `{ what, batch, rows, on, tone, title, open, close, by, stale, busy, was }`. `was`: the words and the choice as the server had them last. */
let N = null

async function openNotice(what) {
  N = null
  openPanel({ kind: 'notice', place: `notice-${what.batch ? 'b' + what.batch : what.ids.slice(0, 50).join('.')}` }, { over: !!U.panel, first: '#panel-close' })
  try {
    const r = await call('notice.open', what)
    N = { ...r, what, on: chosenIn(r), tone: r.tone || 'polite', busy: false, touched: !!r.saved, was: noticeBoxes(r, chosenIn(r)) }
    paint('panel')
    whenDrawn(() => byId('notice-write')?.focus({ preventScroll: true }))
  } catch (e) {
    sayError(e)
    if (U.panel?.kind === 'notice') dropPanel()
    if (!/error\.gone/.test(String(e?.message))) return
    // Canceled meanwhile, by the assistant for one.
    chosen.clear()
    if (what.batch && W.done?.batch === what.batch) W.done = null
    await load({ gone: false })
  }
}
const chosenIn = (r) => new Set(r.rows.filter((x) => x.on).map((x) => x.id))
const noticeBoxes = (n, on) => ({ title: n.title, open: n.open, close: n.close, tone: n.tone || 'polite', by: n.by, on: n.rows.filter((r) => on.has(r.id)).map((r) => r.id).join() })
/** What the assistant wrote or canceled since comes in, except over what was changed here. */
async function followNotice({ gone = true } = {}) {
  const mine = N
  if (!mine) return
  let r
  try { r = await call('notice.open', mine.what) } catch (e) { if (!/error\.gone/.test(String(e?.message))) return console.error(e) }
  if (N !== mine) return
  if (!r || (!r.rows.length && mine.rows.length)) {
    clearTimeout(noticeTimer)
    N = null
    // The person has left it already, while the AI was writing for one.
    if (U.panel?.kind !== 'notice') return
    dropPanel()
    if (gone) sayError(new Error('error.gone'))
    return
  }
  const old = JSON.stringify([mine.rows, mine.was, mine.stale])
  const v = noticeBoxes({ ...mine, rows: r.rows }, mine.on)
  if (!mine.touched) mine.was = { ...v }
  // Nothing is saved under what was opened: then what stands here is all there is.
  follow(mine.was, v, r.saved ? noticeBoxes(r, chosenIn(r)) : { ...v })
  Object.assign(mine, { ...v, rows: r.rows, on: new Set(v.on.split(',').filter(Boolean)), stale: r.stale, touched: mine.touched || r.saved, saved: r.saved })
  if (old !== JSON.stringify([mine.rows, mine.was, mine.stale])) paint('panel')
}
const noticeRows = () => N.rows.filter((r) => N.on.has(r.id))
const noticeIds = () => noticeRows().map((r) => r.id)
let noticeTimer
function keepNotice() {
  const mine = N
  if (!mine.batch) return
  clearTimeout(noticeTimer)
  noticeTimer = setTimeout(async () => {
    try {
      await followNotice()
      if (N !== mine) return
      const { batch, tone, title, open, close, by } = mine, ids = noticeIds()
      await call('notice.save', { batch, ids, tone, title, open, close, by })
      mine.was = { title, open, close, tone, by, on: ids.join() }
      for (const [id, text] of [['title', title], ['open', open], ['end', close]]) if (byId('notice-' + id)) TYPED.saved(byId('notice-' + id), text)
    } catch (e) { console.error(e) }
  }, 600)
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
  const words = () => JSON.stringify([mine.title, mine.open, mine.close]), before = words()
  await guard(async () => {
    const r = await call('notice.write', { ids: noticeIds(), tone: N.tone })
    await followNotice()
    if (N !== mine) return
    // Someone wrote them meanwhile: this answer comes too late.
    if (words() !== before) return say(t('common.both_title'))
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
  return h('div', { 'data-id': U.panel.place }, h('div', { id: 'notice' },
    h('div', { class: 'nleft' },
      h('fieldset', {}, h('legend', {}, t('notice.which')), h('ul', { class: 'things' }, N.rows.map((r) => h('li', { 'data-id': r.id }, h('label', { class: 'check top' },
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
      field(t('notice.close'), liveBox({ id: 'notice-end', rows: 2, readOnly: N.busy }, N.close, type('close'), 'textarea')))))
}
const noticeFoot = () => N ? [h('span', { class: 'gap' }), btn([svg('copy', 15), t('notice.copy')], copyNotice, N.by === 'model' && !N.stale ? 'accent' : '', { id: 'notice-copy', disabled: !N.on.size })] : []
