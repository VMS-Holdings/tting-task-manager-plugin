// Pasting the words of an invoice or a receipt: the model makes drafts, the person corrects them and puts in the ones they pick.
// Kept outside the window, so that closing it by mistake does not lose a long text.
const WR = { source: {}, job: {}, result: null, items: [] }
/** The short names a draft's doubts may come in, as paths. */
const WRITE_PATH = { date: 'evidence.date', kind: 'evidence.kind', number: 'evidence.number', issued: 'evidence.issued', amount: 'evidence.amount', subs: 'evidence.subs', supply: 'lines.0.supply', vat: 'lines.0.vat', goods: 'lines.0.goods', line_id: 'lines.0.line_id' }
const writePath = (k) => WRITE_PATH[k] ?? k
const writeItem = (x) => ({ on: true, expense: { ...blankExpense(), ...x.expense }, doubts: new Set((x.doubts ?? []).map(writePath)), spans: Object.fromEntries(Object.entries(x.spans ?? {}).map(([k, v]) => [writePath(k), v])), reason: '', idea: null, error: '' })

async function openWrite() {
  const at = here()
  let lines
  try { lines = await budgetLines(at) } catch (e) { return sayError(e) }
  const suggest = {}
  let busy = false, page = null

  /** Colors the words a field came from. */
  function light(text) {
    if (!page) return
    const all = WR.result.source ?? ''
    const from = text ? all.indexOf(text) : -1
    page.replaceChildren(...(from < 0 ? [all] : [all.slice(0, from), h('mark', {}, text), all.slice(from + text.length)]))
    const mark = page.querySelector('mark')
    if (mark) page.scrollTop = mark.offsetTop - page.clientHeight / 2
  }
  async function read(args) {
    if (args.text != null && !args.text.trim()) return
    const r = await think(WR.job, () => p.el.isConnected && p.redraw(), 'ai.expenses', { ...args, ...at })
    if (!r) return
    WR.result = { ...r, source: r.source || WR.source.text || '' }
    WR.items = r.items.map(writeItem)
    if (!p.el.isConnected) return
    p.redraw()
    guess()
  }
  /** A budget line for each draft without one. It is only offered: the person applies it. */
  async function guess() {
    const open = WR.items.filter((x) => !x.expense.lines[0].line_id)
    if (!open.length || !lines.length) return
    const r = await think(suggest, () => {}, 'ai.items', { drafts: open.map((x) => ({ purpose: x.expense.purpose, goods: x.expense.lines[0].goods, vendor: x.expense.vendor })), ...at })
    if (!r || !p.el.isConnected) return
    for (const v of r.items) if (open[v.index] && v.line_id) Object.assign(open[v.index], { idea: v.line_id, reason: v.reason })
    p.redraw()
  }
  function draftCard(x, i) {
    const e = x.expense
    const cell = (path, w, make, { label = fieldName(path), must = false } = {}) => {
      const doubt = x.doubts.has(path)
      const get = path.split('.').reduce((o, k) => o?.[k], e)
      const set = (v) => {
        const parts = path.split('.'), leaf = parts.pop()
        parts.reduce((o, k) => o[k], e)[leaf] = v
        x.doubts.delete(path)
        el.querySelector('.doubt')?.classList.remove('doubt')
        el.querySelector('.under')?.remove()
        count()
      }
      const control = make(get, set)
      control.dataset.f = `${i}.${path}`
      if (doubt) control.classList.add('doubt')
      control.addEventListener('focus', () => light(x.spans[path]))
      const el = field(label, control, { w, must, under: doubt ? t(/supply|vat/.test(path) && !get ? 'write.unread' : 'ui.not_found') : null })
      return el
    }
    const text = (extra = {}) => (v, set) => textIn(v, set, extra)
    const line = cell('lines.0.line_id', 'w3', (v, set) => lineSelect(lines, v, (id) => { set(id); x.idea = null; p.redraw() }), { must: true })
    if (x.idea && !e.lines[0].line_id) line.append(h('div', { class: 'suggested' }, h('span', { class: 'hint' }, svg('spark', 13), h('b', {}, t('panel.suggested', { name: itemName(lines, x.idea) })), ' ', x.reason), btn(t('panel.suggest_apply'), () => { e.lines[0].line_id = x.idea; x.idea = null; p.redraw() }, 'small', { id: `idea-${i}` })))
    const flag = h('span', {})
    const count = () => flag.replaceChildren(...[x.doubts.size > 0 && pill(t('write.check', { n: x.doubts.size }), 'need', 'warn')].filter(Boolean))
    count()
    return h('section', { class: 'draft-card' + (x.on ? '' : ' off') }, h('div', { class: 'line-head' },
      check([h('b', { class: 'one' }, `${i + 1}. ${e.vendor || e.purpose || t('spend.untitled')}`)], x.on, (v) => { x.on = v; p.redraw() }, { 'data-f': `${i}.on` }), flag, gap(), icoBtn('trash', `${t('ui.delete')} ${i + 1}`, () => { WR.items.splice(i, 1); p.redraw() })),
    x.error && note('stop', x.error, 'bad'),
    h('div', { class: 'fields' }, cell('purpose', 'w6', text({ maxlength: 200 }), { must: true }), cell('vendor', 'w3', text({ maxlength: 100 }), { must: true }), cell('biz_no', 'w3', text({ maxlength: 20, inputmode: 'numeric' })),
      cell('evidence.kind', 'w3', (v, set) => select(v, ['', ...KINDS].map((k) => [k, orNone('evidence', k)]), (k) => { set(k); p.redraw() }), { must: true }), cell('evidence.date', 'w3', (v, set) => dateIn(v, set), { must: true, label: orNone('date_name', e.evidence.kind) }),
      cell('evidence.number', 'w6', text({ maxlength: 60, autocomplete: 'off' })), cell('lines.0.supply', 'w3', moneyIn, { must: true }), cell('lines.0.vat', 'w3', moneyIn), line, cell('lines.0.goods', 'w3', text({ maxlength: 200 }))))
  }
  async function putIn() {
    if (busy) return
    busy = true
    const fresh = await budgetLines(at).catch(() => lines)
    lines = fresh
    for (const x of WR.items) x.error = ''
    const lost = WR.items.filter((x) => x.on && x.expense.lines[0].line_id && !fresh.some((l) => l.id === x.expense.lines[0].line_id))
    for (const x of lost) { x.error = `${t('f.line')}: ${t('error.gone')}`; x.on = false; x.expense.lines[0].line_id = null }
    const on = WR.items.filter((x) => x.on)
    p.redraw()
    if (lost.length && (!on.length || !(await confirmAsk(t('bulk.gone_title'), t('bulk.gone_body', { n: lost.length }), t('bulk.gone_go'))))) { busy = false; return p.redraw() }
    p.redraw()
    try {
      const r = await call('adds', { expenses: on.map((x) => expenseInput(x.expense)), who: WR.result.by === 'model' ? 'ai' : 'me', ...at })
      WR.items = WR.items.filter((x) => !x.on)
      if (!WR.items.length) Object.assign(WR, { source: {}, result: null })
      busy = false
      if (WR.items.length) p.redraw()
      else p.close(true)
      await load()
      say(t(S.counts.active ? 'write.put_done' : 'write.put_done_unchecked', { n: r.ids.length, need: r.need }), { ms: 6000, act: [t('ui.undo'), () => run(async () => { const u = await call('undo', { batch: r.batch, ...at }); say(t('bulk.undone', { n: u.n })) })] })
    } catch (e) {
      busy = false
      p.redraw()
      const [, n, path] = /^(?:expenses\.)?(\d+)\.(.+)$/.exec(errorField(e)) ?? []
      refuse(p, e, on[n] ? `${WR.items.indexOf(on[n])}.${path}` : errorField(e))
    }
  }
  const p = openPanel({
    dirty: () => WR.items.length > 0,
    onclose: () => { WR.job.stop?.(); suggest.stop?.() },
    draw({ el }) {
      const wide = !!WR.result && !WR.job.busy
      el.classList.toggle('broad', wide)
      if (!wide) {
        page = null
        return { title: t('write.title'), body: [h('p', { class: 'hint' }, t('write.body')), readerBox({ source: WR.source, job: WR.job, busy: t('write.busy'), go: read, rows: 14 })] }
      }
      const n = WR.items.filter((x) => x.on).length
      page = h('pre', { class: 'source-text', tabindex: '0', 'aria-label': t('write.source') }, WR.result.source)
      return {
        title: t('write.title'), marks: [pill(t('write.draft', { n: WR.items.length }), 'brand')],
        body: h('div', { class: 'halves' }, h('section', { class: 'read-from' }, h('header', {}, h('h2', {}, t('write.source')), gap(), btn(t('write.again'), () => { WR.source.file_id = null; WR.source.text ||= WR.result.source; WR.result = null; WR.items = []; p.redraw() }, 'small plain', { id: 'write-again' })), page),
          h('section', { class: 'block draft-list' }, madeBy(WR.result), !WR.items.length && h('p', { class: 'hint' }, t('write.none')), WR.items.map(draftCard),
            btn([svg('plus', 14), t('write.blank')], () => { WR.items.push(writeItem({ expense: blankExpense() })); p.redraw(); p.focus(`${WR.items.length - 1}.purpose`) }, 'small', { id: 'draft-more' }))),
        foot: [gap(), btn([busy && spin(), t('write.put', { n })], putIn, 'accent', { id: 'put', disabled: !n || busy })],
      }
    },
  })
  WR.job.redraw = () => p.redraw()
  p.onoutside = async () => {
    const now = await budgetLines(at).catch(() => lines)
    if (sameJson(now, lines) || busy || !p.el.isConnected) return
    lines = now
    p.redraw()
  }
  p.el.querySelector('#text')?.focus()
}
