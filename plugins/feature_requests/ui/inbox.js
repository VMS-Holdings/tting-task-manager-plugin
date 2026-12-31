// Putting texts in, and deciding on what the AI found in them.
const LETTERS = 20000, FILE_BYTES = 2 * 1024 * 1024
const CSV_FIELDS = ['body', 'person', 'company', 'revenue', 'kind']

// ---------- putting a text in ----------
const letters = (text) => [...text.trim()].length
function readArgs() {
  const s = S.inbox
  return s.csv ? { csv: s.csv.text, map: s.csv.look.map, name: s.csv.name, kind: s.kind } : { text: s.text, kind: s.kind, person: s.person, company: s.company, name: s.name }
}
async function startReading(again = false) {
  const s = S.inbox, args = { ...readArgs(), again }
  const r = await send('inbox.read', args)
  if (!r) return
  if (r.already) { s.again = { rows: r.rows }; return draw() }
  Object.assign(s, { text: '', person: '', company: '', name: '', more: false, csv: null, again: null, notice: null, watch: r.id, show: 'waiting' })
  S.data = {}
  await load(true)
}
function pickFile() {
  const el = h('input', { type: 'file', accept: '.txt,.csv,.tsv,text/plain,text/csv', hidden: true })
  el.addEventListener('cancel', () => el.remove())
  el.addEventListener('change', () => { const f = el.files[0]; el.remove(); if (f) takeFile(f) })
  document.body.append(el)
  el.click()
}
/** Files are UTF-8, or UTF-16 with its mark, or in the old encoding of the person's language. */
const OLD = { ko: 'euc-kr', ja: 'shift_jis', zh: 'gb18030' }
function decode(bytes) {
  const [a, b] = new Uint8Array(bytes)
  if (a === 0xff && b === 0xfe) return new TextDecoder('utf-16le').decode(bytes)
  if (a === 0xfe && b === 0xff) return new TextDecoder('utf-16be').decode(bytes)
  try { return new TextDecoder('utf-8', { fatal: true }).decode(bytes) } catch { /* an old encoding */ }
  // English apps run on computers of every language.
  const of = (lang === 'en' ? navigator.language : lang).slice(0, 2)
  return new TextDecoder(OLD[of] ?? 'windows-1252').decode(bytes)
}
async function takeFile(file) {
  if (file.size > FILE_BYTES) return toast(t('error.file_big'), 'error')
  const text = decode(await file.arrayBuffer())
  const s = S.inbox
  s.again = null
  if (!/\.(csv|tsv)$/i.test(file.name)) { Object.assign(s, { text, name: file.name, csv: null }); draw(); return focusOn('text') }
  const look = await act('inbox.csv', () => call('inbox.csv', { csv: text }))
  if (look) { s.csv = { text, name: file.name, look }; draw() }
}
async function mapColumn(k, column) {
  const { csv } = S.inbox
  const map = { ...csv.look.map }
  if (column === '') delete map[k]
  else map[k] = Number(column)
  const look = await act('inbox.csv', () => call('inbox.csv', { csv: csv.text, map }))
  if (look) { csv.look = look; S.inbox.again = null; draw() }
}
function viewCsv() {
  const { name, look } = S.inbox.csv
  const columns = [['', t('csv.no_column')], ...look.heads.map((x, i) => [i, x || t('csv.column', { n: i + 1 })])]
  const of = (i) => CSV_FIELDS.filter((k) => look.map[k] === i).map((k) => t('csv.' + k)).join(', ')
  const notes = [look.rows ? t('csv.rows', { n: look.rows }) : t('csv.no_rows'), look.over && t('csv.over'), look.blank && t('csv.blank', { n: look.blank }), look.seen && t('csv.seen', { n: look.seen }), look.bad_money && t('csv.bad_money', { n: look.bad_money })].filter(Boolean)
  return h('div', { class: 'csv' },
    h('div', { class: 'line' }, svg('text'), h('b', { class: 'grow' }, name), icoBtn('x', t('csv.drop'), () => { S.inbox.csv = S.inbox.again = null; draw() })),
    h('div', { class: 'fields' }, CSV_FIELDS.map((k) => field(k === 'body' ? t('csv.body_needed') : t('csv.' + k), select('csv-' + k, look.map[k] ?? '', columns, (v) => mapColumn(k, v))))),
    h('div', { class: 'preview' }, h('table', {}, h('thead', {}, h('tr', {}, look.heads.map((x, i) => h('th', { class: of(i) ? 'on' : '' }, x, of(i) ? h('small', {}, of(i)) : null)))),
      h('tbody', {}, look.preview.map((r) => h('tr', {}, look.heads.map((_, i) => h('td', { class: of(i) ? 'on' : '' }, r[i] ?? ''))))))),
    h('p', { class: 'soft' }, notes.join(' · ')))
}
function viewPut() {
  const s = S.inbox, reading = S.meta.reading
  const count = h('span', { class: 'soft count' }), long = h('p', { class: 'bad', role: 'alert' }, t('error.text_long'))
  const measure = () => {
    const n = letters(s.text)
    count.textContent = t('put.letters', { n, max: LETTERS })
    count.classList.toggle('bad', n > LETTERS)
    count.hidden = !!s.csv || !s.text
    long.hidden = !!s.csv || n <= LETTERS
  }
  measure()
  const ready = () => !S.meta.reading && (s.csv ? s.csv.look.rows > 0 : !!s.text.trim() && letters(s.text) <= LETTERS)
  const go = workBtn('inbox.read', [svg('sparkles', 15), t('put.find')], () => startReading(), 'primary', { 'data-k': 'find', disabled: !ready() })
  const type = (v) => {
    s.text = v
    s.name = ''
    if (s.again) { s.again = null; draw() }
    go.disabled = !ready()
    measure()
  }
  return h('section', { class: 'put', id: 'put', ondragover: (e) => e.preventDefault(), ondrop: (e) => { e.preventDefault(); if (e.dataTransfer.files[0]) takeFile(e.dataTransfer.files[0]) } },
    s.csv ? viewCsv() : area('text', s.text, type, { rows: s.text ? 9 : 4, placeholder: t('put.placeholder'), 'aria-label': t('put.label') }),
    s.more && !s.csv ? h('div', { class: 'fields two' }, field(t('evidence.company'), input('put-company', s.company, (v) => { s.company = v }, { maxlength: 80 })), field(t('evidence.person'), input('put-person', s.person, (v) => { s.person = v }, { maxlength: 60 }))) : null,
    long,
    s.again ? h('div', { class: 'note' }, h('span', { class: 'grow' }, t(s.again.rows ? 'put.already_rows' : 'put.already')), workBtn('inbox.read', t('put.again'), () => startReading(true), 'small', { disabled: !!reading })) : null,
    h('div', { class: 'line' },
      select('put-kind', s.kind, kindOpts(), (v) => { s.kind = v }, { 'aria-label': t('put.kind') }),
      s.csv ? null : btn([svg(s.more ? 'down' : 'right', 14), t('put.more')], () => { s.more = !s.more; draw(); if (s.more) focusOn('put-company') }, 'quiet', { 'aria-expanded': String(s.more), 'data-k': 'more' }),
      workBtn('inbox.csv', [svg('file', 15), t('put.file')], pickFile, 'quiet', { 'data-k': 'file' }),
      h('span', { class: 'grow' }), count, go))
}

// ---------- how the reading goes ----------
const stopReading = () => send('inbox.stop')
const resume = (id) => { S.inbox.watch = id; S.inbox.again = null; return send('inbox.resume', { id }) }
function foundText(x) {
  const n = x.attached + x.made
  const parts = [n ? t('found.some', { n, attached: x.attached, made: x.made }) : t('found.none')]
  if (x.quiet_rows) parts.push(t('found.quiet', { n: x.quiet_rows }))
  if (x.dropped) parts.push(t('found.dropped', { n: x.dropped }))
  return parts.join(' ')
}
function viewReading() {
  const r = S.meta.reading
  if (r) return h('div', { class: 'note', id: 'reading', role: 'status' }, spin(), h('span', { class: 'grow' }, t('reading.now', { n: Math.min(r.done + 1, r.total), total: r.total })), workBtn('inbox.stop', t('reading.stop'), stopReading, 'small', { 'data-k': 'stop' }))
  const x = S.data.texts?.find((x) => x.id === S.inbox.watch) ?? S.data.texts?.[0]
  if (!x) return null
  if (x.state === 'failed' || x.state === 'stopped') return h('div', { class: 'note' + (x.state === 'failed' ? ' warn' : ''), id: 'reading', role: 'status' }, h('span', { class: 'grow' }, t('reading.' + x.state, { done: x.done, total: x.total })), workBtn('inbox.resume', t('reading.resume'), () => resume(x.id), 'small', { 'data-k': 'resume' }))
  if (x.id !== S.inbox.watch) return null
  return h('div', { class: 'note', id: 'reading', role: 'status' }, svg('check'), h('span', { class: 'grow' }, foundText(x)), icoBtn('x', t('common.close'), () => { S.inbox.watch = null; draw() }))
}

// ---------- the cards ----------
async function approve(ids) {
  const r = await send('inbox.approve', { ids }, 'approve' + (ids.length > 1 ? '' : ids[0]))
  if (r) { S.inbox.notice = { kind: 'approved', ids, changes: r.changes }; draw() }
}
async function undo(ids) {
  if (!await send('inbox.undo', { ids })) return
  S.inbox.notice = null
  toast(t('inbox.undone'))
  draw()
}
function changeText(c) {
  if (c.new) return t('change.new', { title: c.title, votes: votes(c.votes.after), rank: place(c.rank.after) })
  const v = { title: c.title, was: votes(c.votes.before), now: votes(c.votes.after) }
  if (c.rank.after == null) return t('change.votes', v)
  return c.rank.before === c.rank.after ? t('change.same_rank', { ...v, rank: place(c.rank.after) }) : t('change.moved', { ...v, from: place(c.rank.before), to: place(c.rank.after) })
}
function viewNotice() {
  const n = S.inbox.notice
  if (!n) return null
  const shut = icoBtn('x', t('common.close'), () => { S.inbox.notice = null; draw() })
  if (n.kind === 'samples') return h('div', { class: 'note good', id: 'notice', role: 'status' }, svg('check'), h('span', { class: 'grow' }, t('samples.added')), btn(t('samples.see'), () => go('requests'), 'small'), shut)
  const more = n.changes.length - 3
  return h('div', { class: 'note good tall', id: 'notice', role: 'status' }, svg('check'),
    h('div', { class: 'grow changes' }, n.changes.slice(0, 3).map((c) => h('div', { 'data-id': 'change' + c.id }, h('span', {}, changeText(c)), link(t('inbox.see'), () => openRequest(c.id)))), more > 0 ? h('div', { class: 'soft' }, t('inbox.more_changes', { n: more })) : null),
    workBtn('inbox.undo', t('inbox.undo'), () => undo(n.ids), 'small', { 'data-k': 'undo' }), shut)
}
const attachTo = (card) => pickRequest(t('inbox.attach_other'), { but: card.request?.id, like: card.title || card.evidence[0]?.quote }, async (r) => { closePop(); await send('inbox.attach', { ids: [card.id], to: r.id }) })
async function asNew(card) { if (await send('inbox.as_new', { ids: [card.id] })) focusOn('title' + card.id) }
function viewQuote(q, action) {
  return h('li', { class: 'quote', 'data-id': 'quote' + q.id }, h('q', {}, q.quote), h('div', { class: 'line' }, who(q.person, q.company), priorityBadge(q.priority), h('span', { class: 'grow' }), action))
}
function viewCard(card) {
  const fresh = card.kind === 'new'
  return h('article', { class: 'card', 'data-id': 'card' + card.id },
    h('div', { class: 'line' }, badge(t(fresh ? 'inbox.new' : 'inbox.join'), fresh ? 'fresh' : 'join'), card.request && isShut(card.request.status) ? badge(t('inbox.shut', { status: t('status.' + card.request.status) }), 'warn') : null, h('span', { class: 'grow' }), h('span', { class: 'soft' }, t('inbox.evidence', { n: card.evidence.length }))),
    fresh ? h('div', { class: 'newtitle' }, keep('title' + card.id, card.title, (title) => send('inbox.edit', { id: card.id, title }, 'title' + card.id), { class: 'h', maxlength: 120, 'aria-label': t('request.title') }),
      keep('area' + card.id, card.area, (area) => send('inbox.edit', { id: card.id, area }, 'area' + card.id), { maxlength: 40, list: 'areas', placeholder: t('request.area'), 'aria-label': t('request.area') }))
      : link(card.request?.title ?? '', () => openRequest(card.request.id), { class: 'link h' }),
    fresh && card.body ? h('p', {}, card.body) : null,
    card.reason ? h('p', { class: 'reason' }, svg('sparkles', 14), card.reason) : null,
    h('ul', {}, card.evidence.map((q) => viewQuote(q, [q.text_id ? link(t('evidence.original'), () => showText(q.text_id, q.quote, q.row), { class: 'link soft' }) : null, link(t('inbox.take_off'), () => send('inbox.remove_evidence', { quote_id: q.id }), { class: 'link soft' })]))),
    h('div', { class: 'line' }, workBtn('approve' + card.id, [svg('check', 15), t('inbox.approve')], () => approve([card.id]), 'primary', { 'data-k': 'approve' + card.id }),
      btn(t('inbox.attach_other'), () => attachTo(card), '', { 'data-k': 'attach' + card.id }), fresh ? null : btn(t('inbox.as_new'), () => asNew(card), '', { 'data-k': 'asnew' + card.id }),
      h('span', { class: 'grow' }), btn(t('inbox.discard'), () => send('inbox.discard', { ids: [card.id] }), 'quiet', { 'data-k': 'discard' + card.id })))
}
function viewHandled(rows) {
  if (!rows.length) return empty(t('inbox.no_handled'))
  return h('ul', { class: 'rows' }, rows.map((p) => {
    const done = p.state === 'approved'
    return h('li', { 'data-id': 'handled' + p.id }, badge(t(done ? 'inbox.approved' : 'inbox.discarded'), done ? 'join' : ''), h('div', { class: 'grow' }, h('b', {}, p.request?.title ?? p.title), h('div', { class: 'soft' }, [t(p.kind === 'new' ? 'inbox.new' : 'inbox.join'), t('inbox.evidence', { n: p.evidence.length }), moment(p.at)].join(' · '))),
      done && p.request ? btn(t('inbox.see'), () => openRequest(p.request.id), 'small quiet') : null,
      done ? p.request ? workBtn('inbox.undo', t('inbox.undo'), () => undo([p.id]), 'small') : h('span', { class: 'soft' }, t('error.request_gone')) : workBtn('inbox.restore', t('inbox.restore'), () => send('inbox.restore', { ids: [p.id] }), 'small'))
  }))
}
async function removeText(x) { if (await confirmAsk(t('texts.remove_ask'), t('texts.remove_text'), t('common.remove'), true)) await send('inbox.remove_text', { id: x.id }) }
function viewTexts(rows) {
  if (!rows.length) return empty(t('texts.none'))
  return h('ul', { class: 'rows' }, rows.map((x) => h('li', { 'data-id': 'text' + x.id }, h('div', { class: 'grow' }, h('b', { class: 'cut' }, x.name || x.head), h('div', { class: 'soft' }, [t('kind.' + x.kind), moment(x.at), x.rows != null && t('csv.rows', { n: x.rows })].filter(Boolean).join(' · ')),
    h('div', { class: x.state === 'failed' ? 'bad' : 'soft' }, x.state === 'done' ? foundText(x) : t('texts.' + x.state, { done: x.done, total: x.total }))),
    x.state === 'failed' || x.state === 'stopped' ? workBtn('inbox.resume', t('reading.resume'), () => resume(x.id), 'small', { disabled: !!S.meta.reading }) : null,
    btn(t('texts.original'), () => showText(x.id), 'small quiet'), icoBtn('trash', t('common.remove'), () => removeText(x)))))
}
const SCREENS = {}
SCREENS.inbox = {
  load: async () => {
    const show = S.inbox.show
    const [texts, cards] = await Promise.all([call('inbox.texts'), show === 'texts' ? null : call('inbox.list', { state: show })])
    return { texts, cards }
  },
  view() {
    const s = S.inbox, { cards, texts } = S.data
    const first = !S.meta.requests && !S.meta.waiting && !S.meta.texts && s.show === 'waiting'
    const views = [['waiting', t('inbox.waiting')], ['handled', t('inbox.handled')], ['texts', t('inbox.texts')]]
    return [
      first ? h('div', { class: 'hero' }, h('h1', {}, t('inbox.first')), h('p', {}, t('inbox.first_text')), h('div', { class: 'line center' }, sampleBtn())) : null,
      viewNotice(), viewPut(), viewReading(),
      first ? null : h('div', { class: 'line bar' }, segments(t('tabs.inbox'), s.show, views, (v) => { s.show = v; S.data = {}; load(true) }), h('span', { class: 'grow' }),
        s.show === 'waiting' && cards?.length > 1 ? workBtn('approve', t('inbox.approve_all', { n: cards.length }), () => approve(cards.map((c) => c.id)), '', { 'data-k': 'approve-all' }) : null),
      first || !texts ? null : s.show === 'texts' ? viewTexts(texts) : !cards ? null : s.show === 'handled' ? viewHandled(cards) : cards.length ? cards.map(viewCard) : S.meta.reading ? null : empty(t('inbox.none')),
      areaList(),
    ]
  },
}
