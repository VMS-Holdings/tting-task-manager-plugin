// The documents that go with the report, and the report as paper.

// ---------- the documents ----------
const DOC_MOST = 50 * 1024 * 1024
/** What is on its way, by document: the name of the file and how far it is. What went wrong stays until the next try. */
const SENDING = {}
const DOC_WRONG = {}
const MUST_NONE = (d) => ['todo', 'ready', ...(d.need === 'must' ? [] : ['none'])]
const sizeText = (n) => (n < 1024 * 1024 ? `${comma(Math.max(1, Math.round(n / 1024)))} KB` : `${new Intl.NumberFormat(lang, { maximumFractionDigits: 1 }).format(n / 1024 / 1024)} MB`)

async function attach(key, files) {
  if (SENDING[key]) return
  const { id } = U
  delete DOC_WRONG[key]
  for (const file of files) {
    SENDING[key] = { name: file.name, part: 0 }
    draw()
    try {
      // The server says the same after 50 MB have been sent.
      if (file.size > DOC_MOST) throw new Error('error.file_big')
      const { token } = await sendFile(file, (p) => { SENDING[key].part = p; const el = byId(`part-${key}`); if (el) el.textContent = pct(Math.round(p * 1000)) })
      await change(() => call('doc.attach', { id, doc: key, token }), { quiet: true, id })
    } catch (e) { DOC_WRONG[key] = `${file.name}: ${errorText(e)}`; break }
  }
  delete SENDING[key]
  await queue
  draw()
}
async function removeFile(f) {
  if (await confirmAsk(t('dox.gone.title'), t('dox.gone.body', { name: f.name }), t('dox.delete'), true)) change(() => call('doc.remove', { file: f.id })).catch(() => {})
}
const takeOut = (method, args) => call(method, args).then(saveOut).catch(sayError)

TABS.documents = () => {
  const left = R.checks.filter((k) => k.section === 'documents' && k.level === 'blank').length
  return [section('documents', { state: left ? ['blank', t('dox.left', { n: left })] : ['full', t('dox.done')] }, h('p', { class: 'hint docs-note' }, t('dox.note')), h('div', { class: 'docs' }, R.docs.map(docRow)))]
}
function docRow(d) {
  const files = R.files.filter((f) => f.doc === d.key)
  const sending = SENDING[d.key]
  // The state that is shown is "todo" for a field that is empty.
  const was = val(d.key)
  const pick = h('select', { id: `f-${d.key}`, 'data-key': d.key, 'aria-label': `${label(d.key)} ${t('dox.state')}`, 'data-hold': placeOf(d.key), onchange: (e) => saveField(d.key, e.target.value, e.target, was) }, MUST_NONE(d).map((k) => h('option', { value: k }, code('doc_status', k))))
  pick.value = d.status
  const level = d.status === 'ready' ? 'full' : d.status === 'todo' && d.on ? 'blank' : 'off'
  const file = (f) => {
    const looks = R.checks.filter((k) => k.section === 'documents' && k.level === 'look' && !k.passed && k.field === d.key && k.vars.name === f.name)
    return h('li', { 'data-id': `file${f.id}` }, h('div', { class: 'row' }, icon('file', 14), h('span', { class: 'cut' }, f.name), h('span', { class: 'hint num' }, sizeText(f.size)), h('span', { class: 'gap' }), icoBtn('down', `${f.name} ${t('dox.get')}`, () => takeOut('doc.out', { file: f.id })), icoBtn('trash', `${f.name} ${t('dox.delete')}`, () => removeFile(f))),
      looks.map((k) => h('p', { class: 'look-at' }, state('look'), h('span', {}, t(`checks.${k.id}_why`, k.vars)))))
  }
  const ko = official(d.key)
  const row = h('div', { class: `doc${d.on || files.length ? '' : ' idle'}`, 'data-id': d.key },
    h('span', { class: `state ${level}`, title: code('doc_status', d.status) }, icon(MARKS[level], 16, 2.6)),
    h('div', { class: 'doc-name' }, h('b', {}, label(d.key)), ko && h('span', { class: 'orig', lang: 'ko' }, ` ${ko}`), h('div', { class: 'hint' }, d.why ? t(d.why, { date: d.date && dateText(d.date) }) : d.on ? '' : t(d.need === 'free' ? 'dox.free' : 'dox.idle')),
      files.length > 0 && h('ul', { class: 'files' }, files.map(file)),
      sending && h('p', { class: 'row hint', role: 'status' }, spin(), h('span', { class: 'cut' }, t('dox.sending', { name: sending.name })), h('span', { class: 'num', id: `part-${d.key}` }, pct(Math.round(sending.part * 1000)))),
      DOC_WRONG[d.key] && h('p', { class: 'wrong', role: 'alert' }, DOC_WRONG[d.key])),
    h('span', { class: 'doc-need' }, pill(code('doc_need', d.need), d.need === 'must' ? 'brand' : '')), h('div', { class: 'doc-state in-line' }, pick, clashOf(d.key, 'code:doc_status')),
    h('div', { class: 'doc-acts' }, d.key === 'doc.plan' && linkBtn(t('dox.write'), () => goTo('plan'), { id: 'doc-plan' }), fileButton(`pick-${d.key}`, t('dox.attach'), '', (files) => attach(d.key, files), { many: true, disabled: !!sending, 'aria-label': `${label(d.key)} ${t('dox.attach')}` })))
  return dropOn(row, (files) => attach(d.key, files))
}

// ---------- the paper ----------
/** `at`: the page that is shown, or every page with `all`. */
const PAPER = { id: null, what: 'report', pages: [], at: 0, all: false, turn: 0, busy: false }
AFTER.preview = async () => {
  if (PAPER.id !== U.id) Object.assign(PAPER, { id: U.id, what: 'report', pages: [], at: 0, all: false })
  const mine = ++PAPER.turn
  const { pages } = await call('paper', { id: PAPER.id, what: PAPER.what })
  if (mine !== PAPER.turn) return
  Object.assign(PAPER, { pages, at: Math.min(PAPER.at, pages.length - 1) })
}
function showPaper(what) {
  Object.assign(PAPER, { what, at: 0 })
  AFTER.preview().then(() => { draw(); byId('main').scrollTo(0, 0) }, sayError)
}
function turnTo(n) {
  PAPER.at = n
  draw()
  byId('main').scrollTo(0, 0)
}
TABS.preview = () => {
  const { pages, at, all, what } = PAPER
  const kind = (k) => h('button', { type: 'button', 'aria-pressed': what === k, id: `paper-${k}`, onclick: () => showPaper(k) }, t(`paper.${k}`))
  return [h('div', { class: 'paper-top' }, h('h2', {}, t('foot.paper')), h('div', { class: 'choice', role: 'group', 'aria-label': t('paper.which') }, kind('report'), kind('plan')), what === 'report' && h('span', { class: 'hint' }, t('paper.unit')), h('span', { class: 'gap' }),
    pages.length > 1 && h('div', { class: 'row pager' }, !all && [icoBtn('left', t('paper.before'), () => turnTo(at - 1), { disabled: at === 0, id: 'page-before' }), h('span', { class: 'num', role: 'status' }, t('paper.page', { n: at + 1, all: pages.length })), icoBtn('right', t('paper.after'), () => turnTo(at + 1), { disabled: at >= pages.length - 1, id: 'page-after' })], btn(t('paper.all'), () => { PAPER.all = !all; draw() }, '', { id: 'page-all', 'aria-pressed': all })),
    btn([PAPER.busy ? spin() : icon('down'), t('paper.out')], (e) => openMenu(e.currentTarget, OUTS.map(outItem)), 'go', { id: 'export', 'aria-haspopup': 'menu', 'aria-expanded': 'false', disabled: PAPER.busy })),
  h('div', { class: 'papers', lang: 'ko' }, pages.map((p, i) => (all || i === at) && paperPage(p, i)))]
}
/** Pages after the second one of the report are the staff list. */
const paperPage = (blocks, i) => h('article', { class: 'paper', 'aria-label': t('paper.page', { n: i + 1, all: PAPER.pages.length }), 'data-tting-private': (PAPER.what === 'report' && i > 1) || null }, blocks.map(paperBlock))
function paperBlock(b) {
  if (b.t === 'title') return h('h2', {}, b.text)
  if (b.t === 'h') return h('h3', {}, b.text)
  if (b.t === 'p') return h('p', { class: 'said-there' }, b.text)
  const cell = (c) => h(c.th ? 'th' : 'td', { colspan: c.cols, rowspan: c.rows, class: c.n ? 'n' : null }, c.open ? h('span', { class: 'open', title: t('empty') }, c.v || '\u00a0'.repeat(8)) : c.v)
  return h('div', { class: 'scroll' }, h('table', {}, h('tbody', {}, b.rows.map((r) => h('tr', {}, r.map(cell))))))
}

const OUTS = ['report', 'plan', 'evidence', 'staff', 'blank']
const NAMED = { staff: 'paper.named', evidence: 'paper.named', blank: 'paper.ours' }
const outItem = (what) => [h('span', { class: 'out-item' }, h('span', {}, t(`out.${what}`)), NAMED[what] && h('span', { class: 'hint' }, t(NAMED[what]))), () => sendOut(what), { 'data-what': what }]
async function sendOut(what) {
  PAPER.busy = true
  draw()
  try {
    if (await saveOut(await call('export', { id: U.id, what }))) say(what === 'staff' || what === 'blank' ? t('list.form_note') : t('paper.told'))
  } catch (e) { sayError(e) }
  PAPER.busy = false
  draw()
}
