// Received reports: a mail or a file goes in, what was found is looked over, and then it is kept.
const INBOX = { text: '', job: null, busy: false, got: null, picks: {}, at: null, quote: null, error: '' }
const INBOX_MOST = 50 * 1024 * 1024
const IN_ICON = { new: 'plus', changed: 'redo', same: 'ok', old: 'ok', files: 'clip', here: 'look', deleted: 'trash', own: 'look' }

SCREENS.inbox = {
  load: async () => ({ fields: (await readFields()).list }),
  draw({ fields }) {
    const { got } = INBOX
    const n = got?.rows.filter((r) => INBOX.picks[r.n].on).length
    return h('div', { class: 'sub-screen' },
      h('header', { class: 'titlebar' }, icoBtn('back', t('c.back'), () => go(HOME.ship ? `ship/${HOME.ship}` : ''), { id: 'back' }), h('h1', {}, t('inbox.title')), h('span', { class: 'gap' }),
        got && [btn(t('inbox.again'), clearInbox, { id: 'inbox-again' }), btn(t('inbox.save', { n }), saveInbox, { cls: 'main', id: 'inbox-save', disabled: !n || INBOX.saving })]),
      got ? foundReports(got, fields) : h('div', { class: 'scroll' }, inboxInput()))
  },
  keys(e) { if (e.key === 'Escape') INBOX.job ? stopInbox() : go(HOME.ship ? `ship/${HOME.ship}` : '') },
  files(m) { takeInboxFile(m.items) },
  leave() { stopInbox() },
}
const drawInbox = () => { if (NOW.name === 'inbox') return refresh() }
function clearInbox() {
  Object.assign(INBOX, { text: '', got: null, picks: {}, at: null, quote: null, error: '' })
  show().then(() => byId('inbox-text')?.focus())
}
function stopInbox() {
  if (!INBOX.job) return
  call('job.cancel', { job: INBOX.job }).catch(console.error)
  INBOX.job = null
  drawInbox()
}

// ---------- putting it in ----------
function inboxInput() {
  const { job, error, text } = INBOX
  const file = h('input', { type: 'file', class: 'away', id: 'inbox-file', tabindex: '-1', 'aria-label': t('inbox.choose'), accept: '.zip,.txt,.eml,.html,.htm,.md,.csv', onchange: (e) => { const f = e.target.files[0]; e.target.value = ''; if (f) readInbox(() => upload(f, INBOX_MOST, 'error.bundle_big')) } })
  const over = (on) => (e) => { if (!e.dataTransfer?.types.includes('Files')) return; e.preventDefault(); byId('inbox-drop').classList.toggle('over', on) }
  return h('div', { class: 'drop', id: 'inbox-drop', ondragover: over(true), ondragleave: over(false), ondrop: (e) => { over(false)(e); const f = e.dataTransfer?.files[0]; if (f && !job) readInbox(() => upload(f, INBOX_MOST, 'error.bundle_big')) } },
    h('textarea', { class: 'f', id: 'inbox-text', placeholder: t('inbox.paste'), 'aria-label': t('inbox.paste'), value: text, readOnly: !!job, spellcheck: 'false', oninput: (e) => { INBOX.text = e.target.value; byId('inbox-go').disabled = !e.target.value.trim() }, onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey)) readInbox() } }),
    error ? h('div', { class: 'lookline', role: 'alert' }, error) : h('span'),
    h('div', { class: 'acts' }, file,
      job ? wait(t('inbox.reading'), stopInbox) : [h('small', {}, t('inbox.sent_to_ai')), btn(t('inbox.choose'), () => file.click(), { icon: 'file', id: 'inbox-choose' }), btn(t('inbox.read'), () => readInbox(), { cls: 'main', id: 'inbox-go', disabled: !text.trim() })]))
}
/** A file dropped on the window: the app has already put it into the plugin's folder. */
function takeInboxFile(items) {
  if (!items?.length || INBOX.job) return
  readInbox(() => takeDropped(items[0], INBOX_MOST, 'error.bundle_big'))
}
/** `file` gives the token of a file; without it the pasted text is read. */
async function readInbox(file) {
  if (INBOX.job || !file && !INBOX.text.trim()) return
  const job = newJob()
  Object.assign(INBOX, { job, error: '' })
  drawInbox()
  try {
    const from = file ? { token: await file() } : { text: INBOX.text }
    if (INBOX.job !== job) return
    const got = await call('inbox.read', { ...from, job })
    // An answer that comes after "cancel" is not wanted any more.
    if (INBOX.job !== job) return
    if (!got.rows.length) throw new Error(got.broken ? 'error.broken' : 'error.no_reports')
    Object.assign(INBOX, { got, quote: null, at: got.rows[0].n, picks: Object.fromEntries(got.rows.map((r) => [r.n, { on: r.on, ship: r.ship.id, kind: r.kind }])) })
  } catch (e) {
    if (INBOX.job !== job) return
    INBOX.error = errorText(e)
  }
  INBOX.job = null
  drawInbox()
}

// ---------- looking it over ----------
function foundReports(got, fields) {
  const row = got.rows.find((r) => r.n === INBOX.at)
  const note = got.broken ? t('error.broken') : got.by === 'model' ? t('inbox.from_text') : got.by === 'rules' ? t('inbox.by_rules') : null
  const list = [h('h2', {}, t('inbox.found')), note && h('div', { class: 'lookline', style: 'margin-bottom:10px' }, note), h('div', { id: 'inbox-list' }, got.rows.map(inboxRow))]
  const detail = h('div', { class: 'detail', id: 'inbox-detail' }, inboxDetail(row, got, fields))
  return h('div', { class: 'over-found', style: 'min-height:0' }, h('div', { class: 'found' }, got.source
    ? [h('section', { class: 'from' }, h('h2', {}, t('read.source')), h('pre', { class: 'source', id: 'inbox-source' }, marked(got.source, row.quotes))), h('section', {}, list, detail)]
    : [h('section', {}, list), h('section', {}, detail)]))
}
function inboxRow(r) {
  const pick = INBOX.picks[r.n]
  const name = pick.ship == null ? r.ship.name : NOW.state.ships.find((s) => s.id === pick.ship)?.name ?? r.ship.name
  const warn = ['here', 'deleted', 'own'].includes(r.state)
  const what = `${name} · ${t(`report_of.${pick.kind}`)}`
  return h('div', { class: 'in-row', 'data-id': r.n, 'aria-current': r.n === INBOX.at },
    h('input', { type: 'checkbox', checked: pick.on, 'aria-label': t('home.pick', { number: `${what} ${whenShort(r.when)}` }), onchange: (e) => { pick.on = e.target.checked; drawInbox() } }),
    h('button', { type: 'button', 'aria-pressed': r.n === INBOX.at, onclick: () => { Object.assign(INBOX, { at: r.n, quote: null }); drawInbox() } },
      h('b', { title: name }, what), warn ? h('span') : h('span', { class: `st ${r.state}` }, svg(IN_ICON[r.state], 14), t(`inbox.state.${r.state}`, { n: r.fresh })),
      h('small', {}, [whenShort(r.when), r.number && shortNo(r.number), r.late > 0 && t('inbox.late', { n: r.late })].filter(Boolean).join(' · ')), h('span'),
      warn && h('span', { class: 'st warn' }, svg(IN_ICON[r.state], 14), t(`inbox.state.${r.state}`))))
}
/** Another ship or kind may have this report already: it is held against what is kept once more, and is not chosen until then. */
async function holdAgain(r) {
  const { got } = INBOX
  const pick = INBOX.picks[r.n]
  const mine = pick.turn = (pick.turn ?? 0) + 1
  pick.on = false
  drawInbox()
  try {
    const now = await call('inbox.again', { batch: got.batch, n: r.n, ship: pick.ship, kind: pick.kind })
    if (INBOX.got !== got || pick.turn !== mine) return
    // `ship` stays what the mail says.
    Object.assign(r, now, { ship: r.ship })
    pick.on = now.on
  } catch (e) { sayError(e) }
  drawInbox()
}
function inboxDetail(r, got, fields) {
  const pick = INBOX.picks[r.n]
  const own = NOW.state.ships
  const changed = new Set(r.diff.map((d) => d.key))
  const value = (key, inner, cls = '') => {
    const quote = r.quotes[key]
    const body = [h('span', {}, r.labels[key] ?? r.diff.find((d) => d.key === key)?.label ?? key), h('b', {}, inner, r.notes[key] === 'date' && h('span', { class: 'late flag' }, t('read.date')))]
    return quote && got.source
      ? h('button', { class: `v ${cls}`.trim(), type: 'button', 'aria-pressed': INBOX.quote === key, title: quote, onclick: async () => { INBOX.quote = INBOX.quote === key ? null : key; await drawInbox(); byId('inbox-source')?.querySelector('.now')?.scrollIntoView({ block: 'nearest' }) } }, body)
      : h('div', { class: `v ${cls}`.trim() }, body)
  }
  return [h('div', { class: 'grid2' },
    h('div', { class: 'fld' }, h('label', { for: 'inbox-ship' }, t('inbox.ship')), h('select', { class: 'f', id: 'inbox-ship', onchange: (e) => { pick.ship = e.target.value ? Number(e.target.value) : null; holdAgain(r) } },
      own.map((s) => h('option', { value: s.id, selected: s.id === pick.ship }, s.name)), (r.ship.id == null) && h('option', { value: '', selected: pick.ship == null }, t('inbox.new_ship', { name: r.ship.name })))),
    // What a bundle says about its kind is certain. What was read from a text may be wrong.
    got.by !== 'data' && h('div', { class: 'fld' }, h('label', { for: 'inbox-kind' }, t('home.col_kind')), h('select', { class: 'f', id: 'inbox-kind', onchange: (e) => { pick.kind = e.target.value; holdAgain(r) } }, HOME.KINDS.map((k) => h('option', { value: k, selected: k === pick.kind }, t(`report_of.${k}`)))))),
  h('div', { class: 'vals' },
    r.diff.map((d) => value(d.key, [h('s', {}, showValue(d.key, d.from, fields)), svg('next', 14), showValue(d.key, d.to, fields)], 'diff')),
    r.order.filter((key) => !changed.has(key)).map((key) => value(key, showValue(key, r.values[key], fields))))]
}
/** The source with the words each value was read from marked. */
function marked(source, quotes) {
  const spots = Object.entries(quotes).filter(([, q]) => q).map(([key, q]) => ({ key, from: source.indexOf(q), len: q.length })).filter((x) => x.from >= 0).sort((a, b) => a.from - b.from || b.len - a.len)
  const out = []
  let at = 0
  for (const { key, from, len } of spots) {
    const now = key === INBOX.quote
    if (from < at) { if (now) out.findLast((x) => x instanceof Node)?.classList.add('now'); continue }
    out.push(source.slice(at, from), h('mark', { class: now ? 'now' : null }, source.slice(from, from + len)))
    at = from + len
  }
  return [...out, source.slice(at)]
}
async function saveInbox() {
  const { got, picks } = INBOX
  if (INBOX.saving) return
  INBOX.saving = true
  drawInbox()
  try {
    const on = got.rows.filter((r) => picks[r.n].on)
    const { ids, ship, n } = await call('inbox.save', { batch: got.batch, picks: on.map((r) => ({ n: r.n, ship: picks[r.n].ship, kind: picks[r.n].kind, replace: r.state !== 'new' })) })
    Object.assign(INBOX, { text: '', got: null, picks: {}, at: null, quote: null, error: '' })
    await showReports(ship, ids, on.map((r) => r.when?.day))
    say(t('inbox.saved', { n }))
  } catch (e) { sayError(e) } finally { INBOX.saving = false; drawInbox() }
}
