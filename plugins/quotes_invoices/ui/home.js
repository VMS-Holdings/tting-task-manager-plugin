// The first screen: a client's words turned into a document, the money still to come, and what to look after today.
/** Every screen: `screens.<at> = (route, root) => …`. */
const screens = {}
/** Set by a screen that holds unsaved work: `async () => true` lets the person leave. */
let leaveGuard = null

// ---------- words to a document ----------
// Kept outside the screen, so reading goes on while the person looks at something else.
const ASK = { text: '', open: false, busy: null, ready: null, turn: 0, draw: () => {} }

function askBox() {
  const box = h('div', { class: 'ask' })
  const area = h('textarea', { id: 'ask', maxlength: 6000, value: ASK.text, 'aria-label': t('new.read'),
    onfocus: () => { ASK.open = true; shape() },
    onblur: () => setTimeout(() => { if (!ASK.text && !box.contains(document.activeElement)) { ASK.open = false; shape() } }, 150),
    oninput: () => { ASK.text = area.value },
    onkeydown: (e) => { if (e.key === 'Enter' && (e.metaKey || e.ctrlKey) && !e.isComposing) readWords('quote') } })
  const example = btn(t('home.fill_example'), () => { ASK.text = t('home.example'); ASK.open = true; ASK.draw(); area.focus() }, 'bare', { id: 'ask-example' })
  const line = h('div', { class: 'in-ask' }, svg('spark'), area)
  const bar = h('div', { class: 'bar' })
  const shut = () => !(S.empty || ASK.open || ASK.text || ASK.busy || ASK.ready)
  const shape = () => {
    box.classList.toggle('shut', shut())
    area.placeholder = t(shut() ? 'home.ask_short' : 'home.ask_long')
    ;(shut() ? line : bar).append(example)
    example.hidden = !!(ASK.busy || ASK.ready)
  }
  ASK.draw = () => {
    if (area.value !== ASK.text) area.value = ASK.text
    area.readOnly = !!ASK.busy
    bar.replaceChildren(...(ASK.busy
      ? [h('button', { class: 'btn pri', type: 'button', disabled: true }, spin(), t('home.reading')), btn(t('act.stop'), stopReading, '', { id: 'ask-stop' }), h('span', { class: 'gap' }), h('span', { class: 'dim small' }, t('home.reading_note'))]
      : ASK.ready
        ? [btn(t('home.ready_open'), openRead, 'pri', { id: 'ask-ready' }), btn(t('home.ready_drop'), () => { ASK.ready = null; ASK.draw() }, 'bare')]
        : [btn([svg('spark', 15), t('home.to_quote')], () => readWords('quote'), 'pri', { id: 'ask-quote' }), btn(t('home.to_invoice'), () => readWords('invoice'), '', { id: 'ask-invoice' }), h('span', { class: 'gap' })]))
    shape()
  }
  box.append(line, bar)
  ASK.draw()
  return box
}
function stopReading() {
  ASK.turn++
  ASK.busy = null
  ASK.draw()
}
async function readWords(kind) {
  if (ASK.busy) return
  if (!ASK.text.trim()) { byId('ask')?.focus(); return say(t('error.nothing'), { error: true }) }
  const mine = ++ASK.turn
  ASK.busy = kind
  ASK.ready = null
  ASK.draw()
  let read
  try { read = await call('ai.read', { text: ASK.text, kind }) } catch (e) { if (mine === ASK.turn) sayError(e) }
  if (mine !== ASK.turn) return
  ASK.busy = null
  if (read) {
    ASK.ready = { kind, read }
    if (U.route.at === 'home' && !dialogs.length) return openRead()
    say(t('home.done'), { act: [t('act.open'), openRead], ms: 15000 })
  }
  ASK.draw()
}
async function openRead() {
  const { kind, read } = ASK.ready
  if (!(await go({ at: 'form', kind, read }))) return
  Object.assign(ASK, { text: '', open: false, ready: null })
}

// ---------- what to look after ----------
const careState = { rows: null, day: '', busy: false }
/** Fills `box` with up to three things to look after; `slim` is the version over the list of invoices. */
async function drawCare(box, slim = false) {
  const paint = () => careRows(box, slim)
  const show = () => { if (box.contains(document.activeElement)) drawAround(paint); else if (box.isConnected || !box.childNodes.length) paint() }
  careState.rows ??= []
  show()
  try { careState.rows = (await call('care.list')).rows } catch (e) { return console.error(e) }
  show()
  if (careState.day === S.today || !careState.rows.length) return
  careState.day = S.today
  think({}, show)
}
async function think(args, show) {
  careState.busy = true
  show()
  try { careState.rows = (await call('care.think', args)).rows } catch (e) { if (args.force) sayError(e) }
  careState.busy = false
  show()
}
let careWide = false
function careRows(box, slim) {
  const { rows, busy } = careState
  box.hidden = !rows.length
  if (!rows.length) return box.replaceChildren()
  const redraw = () => careRows(box, slim)
  const open = (r) => (r.act === 'remind' && r.doc_id ? go({ at: 'mail', use: 'remind', doc_id: r.doc_id })
    : r.doc_id ? go({ at: 'list', kind: String(r.key).startsWith('quote') ? 'quote' : 'invoice', id: r.doc_id }) : go({ at: 'contacts', id: r.contact_id }))
  const hide = async (r) => {
    careState.rows = rows.filter((x) => x !== r)
    redraw()
    try { await call('care.hide', { key: r.key }) } catch (e) { sayError(e) }
  }
  const again = h('button', { class: 'icon', type: 'button', 'aria-label': t('home.care_again'), title: t('home.care_again'), disabled: busy, onclick: () => think({ force: true }, redraw) }, busy ? spin() : svg('refresh', 15))
  const line = (r, i) => h('div', { class: 'row', 'data-id': `care-${r.key}` }, h('span', { class: 'n' }, i + 1),
    h('button', { class: 'link who', type: 'button', onclick: () => (r.doc_id ? go({ at: 'list', kind: String(r.key).startsWith('quote') ? 'quote' : 'invoice', id: r.doc_id }) : open(r)) }, h('span', { class: 'cut' }, r.title)),
    r.amount && h('span', { class: 'num sum' }, money(r.amount, r.currency)), h('span', { class: 'why', title: r.why }, h('span', { class: 'cut' }, r.why)),
    btn(t(r.act === 'remind' ? 'home.care_remind' : 'act.open'), () => open(r), 'sm'),
    slim && i === 0 && rows.length > 1 && btn([t(careWide ? 'home.care_less' : 'home.care_more', { n: rows.length - 1 }), svg(careWide ? 'up' : 'down', 13)], () => { careWide = !careWide; redraw() }, 'sm bare', { 'aria-expanded': String(careWide) }),
    icoBtn('x', t('home.care_hide'), () => hide(r), { class: 'icon sm' }))
  const lines = (slim && !careWide ? rows.slice(0, 1) : rows).map(line)
  box.className = slim ? 'care slim' : 'box'
  box.replaceChildren(...(slim ? lines : [h('header', {}, h('h2', {}, t('home.care')), h('span', { class: 'gap' }), again), h('div', { class: 'care' }, lines)]))
}

// ---------- the money still to come ----------
const BUCKETS = ['current', 'b1', 'b2', 'b3', 'b4']
const bucketDays = (b) => (b === 'current' ? t('bucket.before') : b === 'b4' ? t('bucket.over', { n: 45 }) : t('bucket.days', { from: { b1: 1, b2: 16, b3: 31 }[b], to: { b1: 15, b2: 30, b3: 45 }[b] }))
function receivable(a, pick) {
  const total = Number(a.total)
  const open = (bucket) => go({ at: 'aging', bucket })
  return h('section', { class: 'box recv' },
    h('header', {}, h('h2', {}, t('nav.aging')), h('span', { class: 'gap' }),
      a.currencies.length > 1 && select(a.currency, a.currencies.map((c) => [c, c]), pick, { 'aria-label': t('home.currency') }),
      btn([svg('plus', 14), t('new.invoice')], () => go({ at: 'form', kind: 'invoice' }), 'bare a')),
    h('div', { class: 'sum' }, h('p', {}, t('home.total'), h('b', { class: 'num' }, money(a.total, a.currency))),
      h('div', { class: 'bar12' }, total > 0 && BUCKETS.map((b, i) => Number(a.buckets[b]) > 0 && h('button', { type: 'button', style: `width:${(Number(a.buckets[b]) / total) * 100}%;background:var(--a${i})`, title: `${bucketDays(b)} ${money(a.buckets[b], a.currency)}`, 'aria-label': `${bucketDays(b)} ${money(a.buckets[b], a.currency)}`, onclick: () => open(b) })))),
    h('div', { class: 'ages num' + (Object.values(a.buckets).some((v) => num(v, a.currency).length > 13) ? ' tight' : '') }, BUCKETS.map((b, i) => h('div', {}, h('button', { type: 'button', class: Number(a.buckets[b]) ? '' : 'zero', 'data-bucket': b, onclick: () => open(b) },
      h('small', { class: 'st ' + (i ? 'late' : 'blue') }, i === 0 ? t('bucket.current') : i === 1 ? t('bucket.late') : ''), h('b', {}, num(a.buckets[b], a.currency)), h('em', {}, bucketDays(b)))))))
}
/** Five documents, each named after the list in `of`; `due` shows the day each is due instead of the day it was written. */
const miniList = (of, title, rows, none, due = false) => h('section', { class: 'box' }, h('header', {}, h('h3', {}, title)),
  rows.length ? rows.map((r) => h('button', { class: 'mini num', type: 'button', 'data-id': `${of}-${r.id}`, onclick: () => go({ at: 'list', kind: r.kind, id: r.id }) },
    h('b', { class: 'cut' }, r.contact), h('span', {}, money(r.kind === 'invoice' && r.balance && !['paid', 'written_off'].includes(r.state) ? r.balance : r.total, r.currency)), h('small', { class: 'pair' }, h('span', { class: 'cut' }, r.number), h('span', {}, due ? t('pay.due', { date: dayShort(r.due) }) : dayShort(r.date))), stateTag(r))) : h('p', { class: 'none' }, none))

// ---------- the empty screen ----------
const pageArt = (color, mark) => {
  const box = h('span', { 'aria-hidden': 'true' })
  box.innerHTML = `<svg width="74" height="92" viewBox="0 0 74 92" fill="none"><path d="M6 5h48l14 14v68H6z" fill="var(--panel)" stroke="var(--tint-line)" stroke-width="1.5"/><path d="M54 5v14h14" stroke="var(--tint-line)" stroke-width="1.5"/><rect x="14" y="16" width="22" height="5" rx="2.5" fill="${color}"/><path d="M14 34h46M14 43h46M14 52h34" stroke="var(--tint-line)" stroke-width="3" stroke-linecap="round"/>${mark}</svg>`
  return box
}
const welcome = () => h('section', { class: 'box first' },
  h('div', {}, h('h1', {}, t('home.first_title')), h('p', {}, t('home.first_body')),
    h('div', { class: 'row' }, btn(t('sample.load'), loadSample, 'pri', { id: 'sample-load' }), btn(t('home.first_me'), () => go({ at: 'setup', tab: 'me' })))),
  h('div', { class: 'steps' }, [
    ['var(--a0)', '<path d="m44 66 12 12" stroke="var(--blue-fill)" stroke-width="4" stroke-linecap="round"/>'],
    ['var(--amber-fill)', '<circle cx="54" cy="70" r="10" fill="var(--amber-fill)"/><path d="M54 65v5l3 3" stroke="var(--orb-ink)" stroke-width="2" stroke-linecap="round"/>'],
    ['var(--done)', '<circle cx="54" cy="70" r="10" fill="var(--done)"/><path d="m49 70 4 4 7-7" stroke="#fff" stroke-width="2.5" stroke-linecap="round" stroke-linejoin="round"/>'],
  ].map(([color, mark], i) => h('div', {}, pageArt(color, mark), h('b', {}, t(`home.step${i + 1}`)), t(`home.step${i + 1}_body`)))))

async function loadSample(e) {
  e.currentTarget.disabled = true
  await attempt(() => call('sample.load'))
  await changed()
}
async function clearSample() {
  if (!(await confirmAsk(t('ask.sample_clear'), t('ask.sample_clear_body'), t('sample.clear'), true))) return
  await attempt(async () => { await call('sample.clear'); careState.rows = null })
  await changed()
}

screens.home = async (route, root) => {
  const body = h('div', { class: 'body' })
  const page = h('div', { class: 'home' })
  const rest = h('div', { style: 'display:contents' })
  const care = h('section', { class: 'box', hidden: true })
  const banner = h('div', { style: 'display:contents' })
  page.append(banner, askBox(), rest)
  body.append(page)
  root.append(body)
  let currency = null, turn = 0
  /** Reads the figures of `now` and gives what draws them; null when they were asked for again meanwhile. */
  const read = async (now = S) => {
    const mine = ++turn
    const got = now.empty ? null : await call('home', currency ? { currency } : {})
    return () => { if (mine === turn) paint(got) }
  }
  const top = () => {
    banner.replaceChildren(...(S.sample ? [h('div', { class: 'sample' }, h('span', {}, t('sample.on')), h('span', { class: 'gap' }), btn(t('sample.clear'), clearSample, 'bare sm', { id: 'sample-clear' }))] : []))
    ASK.draw()
  }
  const paint = (got) => {
    top()
    if (!got) return rest.replaceChildren(welcome())
    rest.replaceChildren(receivable(got.aging, (c) => { currency = c; draw() }), care,
      h('div', { class: 'two' }, miniList('recent', t('home.recent'), got.recent, t('home.recent_none')), miniList('soon', t('home.soon'), got.soon, t('home.soon_none'), true)))
    drawCare(care)
  }
  const draw = async () => {
    top()
    if (!S.empty && !rest.childNodes.length) rest.replaceChildren(h('section', { class: 'box' }, grayLines(6)))
    try { (await read())() } catch (e) { rest.replaceChildren(h('section', { class: 'box' }, failed(e, draw))) }
  }
  root.refresh = read
  root.ask = () => byId('ask').focus()
  if (route.ask) root.ask()
  await draw()
}
