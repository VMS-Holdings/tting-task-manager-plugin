// Change orders: the list, one order, and the draft while it is being edited.
const CHANGE_LIST = { q: '', state: '', result: '', kind: '' }
const openChange = (id) => go('change', { id })
const newChange = ({ items = [], prefill } = {}) => go('change', { id: null, items, prefill })
const listChanges = later(() => refresh(), 200)

// ---------- when the new version starts ----------
/** What an order says about dates and lots, in pieces: [text, strong]. */
function effectWords(eff, lines = []) {
  const only = (key) => { const all = [...new Set(lines.map((l) => l[key]).filter(Boolean))]; return all.length === 1 ? all[0] : null }
  const next = only('next_rev'), now = only('now_rev')
  const of = (key, rev, vars) => t(rev ? `change.${key}` : `change.${key}_any`, { ...vars, rev })
  return [
    eff.by_date && eff.start && [of('eff_start', next, { day: day(eff.start) }), true],
    eff.by_date && eff.end && [of('eff_end', now, { day: day(eff.end) }), false],
    eff.by_lot && (eff.lot ? [of('eff_lot', next, { lot: lotName(eff.lot) }), true] : [t('change.eff_next_lot'), true]),
  ].filter(Boolean)
}
const effectShort = (eff) => [eff.by_date && eff.start && t('change.from_day', { day: day(eff.start) }), eff.by_lot && (eff.lot ? t('change.from_day', { day: lotName(eff.lot) }) : t('change.next_lot'))].filter(Boolean).join(', ')

const CHANGE_STATE = { draft: 'amber', open: 'blue', closed: '' }
const CHANGE_RESULT = { approved: 'green', rejected: 'red', withdrawn: '' }
const statePill = (s) => h('span', { class: `pill ${CHANGE_STATE[s]}` }, t(`eco.${s}`))
const resultPill = (r) => r === 'none' ? h('span', { class: 'dim' }, '-') : h('span', { class: `pill ${CHANGE_RESULT[r]}` }, t(`eco.${r}`))

// ---------- the list ----------
screen('changes', {
  load: () => call('changes.list', { ...Object.fromEntries(Object.entries(CHANGE_LIST).filter(([, v]) => v)), limit: 300, offset: 0 }),
  draw({ total, rows }) {
    const some = Object.values(CHANGE_LIST).some(Boolean)
    const ai = btn(t('change.from_text'), () => readChange(), { icon: 'ai', id: 'change-ai' })
    const add = btn(t('change.new'), () => newChange(), { cls: 'main', icon: 'plus', id: 'new-change' })
    if (!S.counts.changes && !some) return put('main', h('div', { class: 'page' }, h('div', { class: 'head' }, h('h1', {}, t('nav.changes'))), empty(t('change.empty'), t('change.empty_body'), add, ai)))
    const filter = (key, all, values) => pick(all, CHANGE_LIST[key], [['', all], ...values.map((v) => [v, t(`eco.${v}`)])], (v) => { CHANGE_LIST[key] = v; refresh() })
    const clear = () => { for (const k in CHANGE_LIST) CHANGE_LIST[k] = ''; byId('change-find').value = ''; refresh() }
    put('main', h('div', { class: 'page' },
      h('div', { class: 'head wraps' }, h('h1', {}, t('nav.changes')), h('span', { class: 'gap' }), ai, add),
      h('div', { class: 'tools' }, searchBox(t('change.find'), CHANGE_LIST.q, (q) => { CHANGE_LIST.q = q; listChanges() }, { id: 'change-find' }),
        filter('state', t('change.all_states'), ['draft', 'open', 'closed']), filter('result', t('change.all_results'), ['approved', 'rejected', 'withdrawn']), filter('kind', t('change.all_kinds'), ['eco', 'mco', 'dco']),
        h('span', { class: 'gap' }), h('span', { class: 'dim small' }, t('common.count', { n: total }))),
      rows.length ? h('div', { class: 'box scroll' }, h('table', { class: 'change-list' },
        h('thead', {}, h('tr', {}, [t('change.number'), t('field.name'), t('change.held'), t('change.effect'), t('field.status'), t('change.result'), t('field.updated')].map((x, n) => h('th', { class: n === 2 ? 'right' : null }, x)))),
        h('tbody', {}, rows.map((r) => h('tr', { class: 'go', 'data-id': r.id, onclick: () => openChange(r.id) },
          h('td', {}, link(r.number, () => openChange(r.id), { 'aria-label': `${r.number} ${r.name}` })),
          h('td', { class: 'wide', title: r.name }, r.name, ' ', example(r.sample)),
          h('td', { class: 'right num' }, comma(r.count)),
          h('td', { class: 'num dim' }, effectShort(r.eff) || '-'),
          h('td', {}, statePill(r.state)), h('td', {}, resultPill(r.result)), h('td', { class: 'num dim' }, day(dayOf(r.updated))))),
        h('tr', { class: 'add-row' }, h('td', { colspan: 7 }, btn(t('change.add_row'), () => newChange(), { cls: 'quiet small', icon: 'plus' }))))))
        : empty(t('common.search_none'), null, btn(t('common.clear_filters'), clear))))
  },
})

// ---------- one order ----------
/** The draft being edited, or null while the order is only shown. The server's answers never overwrite it. */
let CE = null
const throwAway = () => confirmAsk(t('common.throw_title'), t('common.throw_body'), t('common.throw'), true)
let changeTab = 'lines'
let changeMerge = null
const CHANGE_TABS = ['lines', 'approvers', 'notify', 'files', 'log']
const RANK = ['design', 'proto', 'prod', 'old']
const effectBlank = () => ({ by_date: false, start: null, end: null, by_lot: false, lot: null, override: false })
const newLine = (item) => ({ item, auto: false, for: [], now_rev: item.last?.rev ?? '', now_status: item.last?.status ?? item.status, next_rev: null, next_status: item.last?.status ?? item.status, open: false })

function editChange(d) {
  CE = { id: d.id, v: d.v, number: d.number, kind: d.kind, name: d.name, descr: d.descr, mode: d.mode, lines: d.lines.map((l) => ({ ...l })), eff: { ...effectBlank(), ...d.eff },
    approvers: d.approvers.map((a) => ({ ...a })), suppliers: [...d.suppliers], files: [...d.files], add: [], uploading: [], drop: [], log: d.log, checks: d.checks ?? [], checked: !!d.checked, asked: new Set(),
    picked: new Set(), shut: new Set(), dirty: false, side: false, found: null, plan: 0, planning: false, checking: false }
  if (!CE.checked) for (const l of CE.lines) CE.asked.add(l.item.id)
}
function blankChange() {
  editChange({ id: null, v: null, number: '', kind: 'eco', name: '', descr: '', mode: 'first', lines: [], eff: effectBlank(), approvers: [{ name: S.me || t('common.me'), me: true, decision: null }], suppliers: [], files: [], log: [], checks: null, checked: false })
}
screen('change', {
  nav: 'changes',
  async load({ id, items, prefill }) {
    if (id != null) return call('changes.get', { id })
    if (!CE) {
      const held = await Promise.all((items ?? []).map((x) => call('items.get', { id: x })))
      if (CE) return null
      changeTab = 'lines'
      if (!S) S = await call('state')
      blankChange()
      CE.lines = held.map(newLine)
      if (held.length) { CE.dirty = true; if (held.length === 1) CE.name = t('change.name_of', { name: held[0].name }) }
      if (prefill) fillChange(prefill)
      if (CE.lines.length) replan()
    }
    return null
  },
  draw(d) { CE ? drawChangeEdit() : drawChange(d) },
  dirty: () => !!CE?.dirty,
  leave() { CE = null; changeMerge = null; changeTab = 'lines' },
})

// ---------- one order, shown ----------
function changeSteps(state, arrived) {
  return h('span', { class: 'steps' }, ['draft', 'open', 'closed'].flatMap((s, n) => [n > 0 && svg('right', 12), h('span', { class: `pill ${s === state ? CHANGE_STATE[s] || 'teal' : ''}${s === state && arrived ? ' arrive' : ''}`, 'aria-current': s === state ? 'step' : null }, t(`eco.${s}`))]))
}
function changeActions(d) {
  const mine = d.approvers.find((a) => a.me)
  const back = () => reopenChange(d)
  if (d.state === 'draft') return [btn(t('common.delete'), () => deleteChange(d), { cls: 'danger', icon: 'bin' }), btn(t('common.edit'), () => { editChange(d); redraw() }, { icon: 'pen', cls: 'main', id: 'change-edit' })]
  if (d.state === 'open') return [
    btn(t('change.withdraw'), () => withdrawChange(d)), btn(t('common.edit'), back, { icon: 'pen', id: 'change-edit', cls: d.result === 'rejected' ? 'main' : '' }),
    d.result === 'none' && !mine?.decision && [btn(t('change.reject'), () => decideWindow(d, 'no'), { cls: 'danger', id: 'change-reject' }), btn(t('change.approve'), () => decideWindow(d, 'yes'), { cls: 'main', icon: 'ok', id: 'change-approve' })],
  ]
  return d.result === 'approved' && d.ready > 0 && btn(t('change.go_send'), () => go('suppliers', { view: 'deliveries' }), { cls: 'main', icon: 'mail', id: 'change-send' })
}
function drawChange(d) {
  const words = effectWords(d.eff, d.lines.filter((l) => l.item.kind !== 'doc'))
  const merged = changeMerge?.id === d.id
  const mine = d.approvers.find((a) => a.me)
  put('main', h('div', { class: 'page', id: 'change-view' },
    h('div', { class: 'head wraps' }, changeSteps(d.state, merged), d.result !== 'none' && resultPill(d.result), h('span', { class: 'gap' }), changeActions(d)),
    h('div', { class: 'change-top' }, h('div', {}, h('h1', {}, d.name, ' ', example(d.sample)), d.descr && h('p', { class: 'dim said-text' }, d.descr)),
      h('div', { class: 'kv' }, h('span', {}, t('change.number')), h('b', { class: 'num' }, d.number), h('span', {}, t('change.kind')), h('span', {}, t(`eco.${d.kind}`)), h('span', {}, t('change.mode')), h('span', {}, t(`change.mode_${d.mode}`)))),
    d.result === 'rejected' && note('red', 'bad', h('span', {}, t('change.was_rejected'))),
    d.state === 'open' && d.result === 'none' && mine?.decision && note('teal', 'clock', h('span', {}, t('change.waits_others'))),
    d.state === 'closed' && d.result === 'approved' && d.ready > 0 && note('teal', 'mail', h('span', {}, t('change.ready', { n: d.ready }))),
    note('teal', 'clock', h('span', { class: 'eff-line' }, words.length ? words.flatMap(([text, strong], n) => [n > 0 && ' · ', strong ? h('b', {}, text) : text]) : t(d.kind === 'dco' ? 'change.eff_dco' : 'change.eff_none'))),
    changeWide(d.checks),
    changeTabs(d), changeBody(d, false)))
}
const changeTabs = (d, bad = 0) => {
  const n = { lines: d.lines.length, approvers: d.approvers.length, notify: d.suppliers.length, files: d.files.length + (d.add?.length ?? 0) + (d.uploading?.length ?? 0), log: d.log.length }
  return h('div', { class: 'tabs-scroll' }, tabs(CHANGE_TABS.map((key) => ({ id: `tab-${key}`, key, text: t(`change.tab_${key}`), n: n[key], bad: key === 'lines' ? bad : 0 })), changeTab, (key) => { changeTab = key; redraw() }))
}
const changeBody = (d, edit) => ({ lines: lineTable, approvers: approverTable, notify: notifyTable, files: fileTable, log: logTable })[changeTab](d, edit)

// ---------- checks ----------
const checkText = (c) => t(c.key, { ...c.vars, ...(c.vars?.status && RANK.includes(c.vars.status) && { status: t(`status.${c.vars.status}`) }) })
const checksOf = (d, id) => (d.checks ?? []).filter((c) => c.item === id)
/** ok, warn, error, or ask when it has not been checked since it was changed. */
function markOf(d, line) {
  if (d.asked ? d.asked.has(line.item.id) : !d.checked) return 'ask'
  const mine = checksOf(d, line.item.id)
  return mine.some((c) => c.level === 'error') ? 'error' : mine.length ? 'warn' : 'ok'
}
const MARK = { ok: ['ok', 'green'], warn: ['warn', 'amber'], error: ['bad', 'red'], ask: ['q', 'faint'] }
/** What the check says about the whole order. `fix` puts the start after the lots that are running. */
function changeWide(checks, fixable = false) {
  return (checks ?? []).filter((c) => c.item == null).map((c) => note(c.level === 'error' ? 'red' : '', c.level === 'error' ? 'bad' : 'warn', h('span', {}, checkText(c)), h('span', { class: 'gap' }), fixable && fixButton(c)))
}
const fixButton = (c) => c.fix?.lot && btn(t('change.fix_lot'), () => { Object.assign(CE.eff, { by_lot: true, lot: c.fix.lot }); touchChange(); }, { cls: 'small' })

// ---------- items of an order ----------
/** Drawings that came along stand under the item that brought them. */
function inOrder(lines) {
  const own = lines.filter((l) => !l.auto)
  const auto = lines.filter((l) => l.auto)
  const out = own.flatMap((l) => [l, ...auto.filter((a) => (a.for ?? [])[0] === l.item.id)])
  return [...out, ...auto.filter((a) => !out.includes(a))]
}
function versionCell(d, l) {
  const merging = changeMerge?.id === d.id
  if (d.state === 'closed' && d.result === 'approved' && !merging) return h('b', { class: 'num' }, revText(l.next_rev))
  return merging ? h('span', { class: 'next merge', style: `--gone:${changeMerge.at - Date.now()}ms` }, h('i', {}, revText(l.now_rev)), svg('arrow', 12), h('b', {}, revText(l.next_rev))) : move(l.now_rev, l.next_rev)
}
const statusMove = (l) => l.next_status === l.now_status ? status(l.now_status) : h('span', { class: 'next' }, status(l.now_status), svg('arrow', 12), status(l.next_status))
/** Compares the version an order made, or the working copy, with the release before it. */
async function compareLine(d, l) {
  try {
    const { rows } = await call('items.history', { id: l.item.id })
    const made = rows.filter((r) => r.kind === 'release')
    const here = d.state === 'closed' ? made.findIndex((r) => r.change?.id === d.id) : -1
    const old = made[here + 1]
    if (!old) return say(t('change.first_release'))
    openCompare([{ item: l.item.id, hist: old.id }, here < 0 ? { item: l.item.id } : { item: l.item.id, hist: made[here].id }])
  } catch (e) { sayError(e) }
}
async function usedPop(anchor, item) {
  try {
    const { rows } = await call('items.used', { id: item.id })
    pop(anchor, () => h('div', { class: 'used-pop' }, h('h3', {}, t('change.used_in', { name: item.name })), rows.length ? rows.map((r) => h('div', { class: 'pick' }, itemLink(r.item), h('span', { class: 'cut' }, r.item.name), h('span', { class: 'dim num' }, `× ${amount(r.qty)}`))) : h('p', { class: 'dim pad' }, t('change.used_none'))), { right: false })
  } catch (e) { sayError(e) }
}
const whyRows = (d, l, cols, edit) => (d.shut ?? CHANGE_SHUT).has(l.item.id) ? [] : checksOf(d, l.item.id).map((c) => h('tr', { class: `why-row ${c.level === 'error' ? 'red' : 'amber'}` }, h('td', { colspan: cols[0] }), h('td', { colspan: cols[1] }, h('span', {}, checkText(c)), edit && fixButton(c))))
const CHANGE_SHUT = new Set()
function markButton(d, l) {
  const mark = markOf(d, l), shut = d.shut ?? CHANGE_SHUT, has = checksOf(d, l.item.id).length > 0 && mark !== 'ask'
  const [icon, color] = MARK[mark]
  const name = t(`change.mark_${mark}`)
  return has ? icoBtn(icon, name, () => { shut.has(l.item.id) ? shut.delete(l.item.id) : shut.add(l.item.id); redraw() }, { cls: `mark ${color}`, 'aria-expanded': !shut.has(l.item.id) })
    : h('span', { class: `mark ${color}`, role: 'img', 'aria-label': name, title: name }, svg(icon))
}
function lineTable(d, edit) {
  if (edit) return lineEditor(d)
  return h('div', { class: 'box scroll' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', { 'aria-label': t('change.check') }), [t('field.number'), t('field.name'), t('change.last_release'), t('field.rev'), t('field.status'), ''].map((x) => h('th', {}, x)))),
    h('tbody', {}, inOrder(d.lines).flatMap((l) => [
      h('tr', { 'data-id': l.item.id }, h('td', { class: 'slim' }, d.state === 'closed' && d.result === 'approved' ? h('span', { class: 'mark green' }, svg('ok')) : markButton(d, l)),
        h('td', { class: l.auto ? 'under' : null }, h('span', { class: 'num-tools' }, itemLink(l.item), icoBtn('tree', t('change.used'), (e) => usedPop(e.currentTarget, l.item), { size: 14 }))),
        h('td', { class: 'wide', title: l.item.name }, l.item.name, ' ', l.auto && h('span', { class: 'pill', title: t('change.auto_why') }, t('change.auto'))),
        h('td', {}, l.now_status === 'design' ? h('span', { class: 'dim' }, '-') : [status(l.now_status), ' ', revText(l.now_rev)]),
        h('td', {}, versionCell(d, l)), h('td', {}, statusMove(l)),
        h('td', { class: 'right' }, btn(t('change.differs'), () => compareLine(d, l), { cls: 'quiet small', 'aria-label': `${t('change.differs')}: ${l.item.name}` }))),
      ...(d.state === 'closed' ? [] : whyRows(d, l, [1, 6]))]))))
}

// ---------- the other tabs ----------
const needOf = (d) => d.mode === 'majority' ? Math.floor(d.approvers.length / 2) + 1 : d.mode === 'all' ? d.approvers.length : 1
function approverTable(d, edit) {
  const open = d.state === 'open' && d.result === 'none'
  const rule = d.mode === 'majority' ? t('change.rule_majority', { n: d.approvers.length, need: needOf(d) }) : t(`change.rule_${d.mode}`, { n: d.approvers.length })
  return h('div', {},
    h('div', { class: 'tools modes' }, edit ? h('span', { role: 'radiogroup', 'aria-label': t('change.mode'), class: 'tools' }, ['first', 'majority', 'all'].map((m) => h('label', { class: 'check' }, h('input', { type: 'radio', name: 'mode', checked: d.mode === m, onchange: () => { d.mode = m; dirtyChange(); redraw() } }), h('span', {}, t(`change.mode_${m}`))))) : null, h('span', { class: 'dim' }, rule)),
    h('div', { class: 'box scroll' }, h('table', {}, h('thead', {}, h('tr', {}, [t('field.name'), t('change.decision'), t('field.memo'), t('field.time'), ''].map((x) => h('th', {}, x)))),
      h('tbody', {}, d.approvers.map((a) => h('tr', { 'data-id': a.name }, h('td', {}, a.name, ' ', a.me && a.name !== t('common.me') && h('span', { class: 'pill' }, t('common.me'))),
        h('td', {}, a.decision ? h('span', { class: `pill ${a.decision === 'yes' ? 'green' : 'red'}` }, t(a.decision === 'yes' ? 'eco.approved' : 'eco.rejected')) : h('span', { class: 'dim' }, t('eco.none')), ' ', a.proxy && h('span', { class: 'dim small' }, t('change.proxy'))),
        h('td', { class: 'wide', title: a.memo || null }, a.memo || h('span', { class: 'dim' }, '-')), h('td', { class: 'num dim' }, a.at ? when(a.at) : '-'),
        h('td', { class: 'right' }, edit ? icoBtn('x', t('change.take_out_of', { name: a.name }), () => { d.approvers = d.approvers.filter((x) => x !== a); dirtyChange(); redraw() }, { size: 14, why: a.me && t('change.me_stays') }) : open && !a.decision && !a.me && btn(t('change.write_answer'), () => answerWindow(d, a), { cls: 'small' }))))))))
}
function notifyTable(d, edit) {
  if (!d.suppliers.length) return h('div', { class: 'box' }, empty(t('change.notify_none'), t('change.notify_body'), edit && btn(t('change.pick_suppliers'), () => openSide(), { cls: 'narrow-only' })))
  return h('div', {}, h('p', { class: 'dim small under-tabs' }, t('change.notify_body')), h('div', { class: 'box scroll' }, h('table', {}, h('thead', {}, h('tr', {}, [t('del.supplier'), t('field.mail'), ''].map((x) => h('th', {}, x)))),
    h('tbody', {}, d.suppliers.map((s) => h('tr', { 'data-id': s.id }, h('td', {}, link(s.name, () => go('suppliers', { view: 'board', supplier: s.id }))), h('td', { class: 'wide dim' }, s.mail || '-'),
      h('td', { class: 'right' }, edit && icoBtn('x', t('change.take_out_of', { name: s.name }), () => { d.suppliers = d.suppliers.filter((x) => x.id !== s.id); dirtyChange(); changePane(true); redraw() }, { size: 14 }))))))))
}
function fileTable(d, edit) {
  const rows = [...d.files.map((f) => ({ ...f, id: f.id })), ...(d.add ?? []).map((f) => ({ ...f, fresh: true })), ...(d.uploading ?? []).map((f) => ({ name: f.name, size: f.size, busy: true }))]
  if (!rows.length) return h('div', { class: 'box' }, empty(t('change.files_none'), t('change.files_body')))
  return h('div', { class: 'box scroll' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', {}, t('field.file')), h('th', { class: 'right' }, t('change.size')), h('th'))),
    h('tbody', {}, rows.map((f) => h('tr', { 'data-id': f.id ?? f.name }, h('td', { class: 'wide' }, svg('file', 15), ' ', f.name, ' ', f.fresh && h('span', { class: 'pill' }, t('change.file_fresh')), f.busy && h('span', { class: 'pill teal', role: 'status' }, spin(), t('change.uploading'))), h('td', { class: 'right num dim' }, f.size ? size(f.size) : '-'),
      h('td', { class: 'right' }, !f.fresh && !f.busy && btn(t('change.take'), async () => { try { keep((await call('changes.take_file', { file: f.id })).files) } catch (e) { sayError(e) } }, { cls: 'quiet small', 'aria-label': `${t('change.take')}: ${f.name}` }),
        edit && !f.busy && icoBtn('x', t('change.take_out_of', { name: f.name }), () => { if (f.fresh) d.add = d.add.filter((x) => x.upload !== f.upload); else { d.files = d.files.filter((x) => x.id !== f.id); d.drop.push(f.id) } dirtyChange(); redraw() }, { size: 14 })))))))
}
const logTable = (d) => d.log.length ? h('div', { class: 'box scroll' }, h('table', {}, h('thead', {}, h('tr', {}, [t('field.time'), t('change.who'), t('change.what'), t('field.memo')].map((x) => h('th', {}, x)))),
  h('tbody', {}, d.log.map((r) => h('tr', {}, h('td', { class: 'num dim' }, when(r.at)), h('td', {}, who(r.by)), h('td', {}, t(`log.${r.what}`, { number: d.number, name: r.name || d.name }), r.what === 'change_vote' && r.name ? ` · ${r.name}` : ''), h('td', { class: 'wide dim', title: r.memo || null }, r.memo || '-')))))) : h('div', { class: 'box' }, empty(t('change.log_none')))

// ---------- answers ----------
/** Shows the order the server just gave. Runs inside `act`, before the frame reads again. */
function tookChange(out) { NOW.args = { id: out.id }; NOW.data = out; return out }
const seeNew = () => { CE = null; refresh() }
function decideWindow(d, decision) {
  let memo = ''
  const yes = decision === 'yes'
  const words = effectWords(d.eff, d.lines.filter((l) => l.item.kind !== 'doc'))
  const rises = d.lines.filter((l) => l.next_status !== l.now_status && ['prod', 'old'].includes(l.next_status))
  const same = d.lines.filter((l) => !rises.includes(l))
  const list = (lines) => h('div', { class: 'box release-list' }, inOrder(lines).map((l) => h('div', { class: 'release' }, h('span', { class: 'num dim' }, l.item.number), h('span', { class: 'cut' }, l.item.name), move(l.now_rev, l.next_rev), statusMove(l))))
  const last = d.approvers.length === 1 || d.mode === 'first'
  const w = dialog((close) => ({
    title: t(yes ? 'change.approve_title' : 'change.reject_title', { number: d.number }),
    body: [
      yes ? [rises.length > 0 && [h('h3', {}, t('change.rises')), list(rises)], same.length > 0 && [h('h3', {}, t('change.will_release', { n: same.length })), list(same)],
        h('div', { class: 'kv decide' }, h('span', {}, t('change.effect')), h('span', {}, words.map(([x]) => x).join(' · ') || t(d.kind === 'dco' ? 'change.eff_dco' : 'change.eff_none')), h('span', {}, t('change.tab_notify')), h('span', {}, d.suppliers.map((s) => s.name).join(', ') || t('common.none'))),
        note('', 'warn', h('span', {}, t(last ? 'change.approve_forever' : 'change.approve_partly')))] : h('p', { class: 'dim' }, t('change.reject_body')),
      h('div', { class: 'form' }, label(t('change.memo_free'), h('textarea', { rows: 2, id: 'decide-memo', value: memo, oninput: (e) => { memo = e.target.value } }))),
    ],
    foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => w.shut()), btn(t(yes ? 'change.approve' : 'change.reject'), () => decide(d, { decision, memo }, close), { cls: yes ? 'main' : 'danger', icon: yes ? 'ok' : null, id: yes ? 'approve-yes' : 'reject-yes' })],
  }), { sure: () => !memo.trim() || throwAway() })
}
function answerWindow(d, a) {
  const F = { decision: 'yes', day: S.today, memo: '' }
  const start = JSON.stringify(F)
  const w = dialog((close) => ({
    title: t('change.answer_title', { name: a.name }),
    body: h('div', { class: 'form' }, h('p', { class: 'dim' }, t('change.answer_body')), seg(t('change.decision'), F.decision, [['yes', t('eco.approved'), 'ok'], ['no', t('eco.rejected'), 'x']], (v) => { F.decision = v; w.draw() }),
      label(t('field.day'), h('input', { type: 'date', value: F.day, max: S.today, onchange: (e) => { F.day = e.target.value; drawSoon(w.draw) } })), label(t('change.memo_free'), h('textarea', { rows: 2, value: F.memo, oninput: (e) => { F.memo = e.target.value } }))),
    foot: [h('span', { class: 'gap' }), btn(t('common.cancel'), () => w.shut()), btn(t('change.write'), () => decide(d, { ...F, name: a.name }, close), { cls: 'main', id: 'answer-yes', why: !F.day && t('change.day_first') })],
  }), { cls: 'narrow', sure: () => JSON.stringify(F) === start || throwAway() })
}
async function decide(d, what, close) {
  const out = await act(async () => {
    const r = await call('changes.decide', { id: d.id, v: d.v, ...what })
    if (r.conflict || !r.lines) return r
    if (r.state === 'closed' && r.result === 'approved') changeMerge = { id: r.id, at: Date.now() }
    return tookChange(r)
  }, { seen: () => { close(); seeNew() } })
  if (!out) return
  close()
  if (out.checks && !out.lines) return failedChecks(d, out.checks)
  if (changeMerge) setTimeout(() => { changeMerge = null; if (NOW.name === 'change') redraw() }, 420)
  redraw()
  if (out.result === 'approved') out.made > 0 ? say(t('change.approved_send', { n: out.made }), { act: [t('change.go_send'), () => go('suppliers', { view: 'deliveries' })], ms: 9000 }) : say(t('change.approved'))
  else if (out.result === 'rejected') say(t('change.rejected'))
  else say(t('change.answered'))
}
/** The server checked again and said no: nothing has changed. */
function failedChecks(d, checks) {
  if (CE) { CE.checks = checks; CE.asked.clear(); CE.checked = true } else if (NOW.data) Object.assign(NOW.data, { checks, checked: true })
  changeTab = 'lines'
  redraw()
  say(t('error.checks'), { error: true, ms: 7000 })
}
async function reopenChange(d) {
  if (!await confirmAsk(t('change.reopen_title'), t('change.reopen_body'), t('common.edit'))) return
  const out = await act(async () => { const r = await call('changes.reopen', { id: d.id, v: d.v }); return r.conflict ? r : tookChange(r) }, { seen: seeNew })
  if (out?.lines) { editChange(out); redraw() }
}
async function withdrawChange(d) {
  if (!await confirmAsk(t('change.withdraw_title'), t('change.withdraw_body'), t('change.withdraw'), true)) return
  if (await act(async () => { const r = await call('changes.withdraw', { id: d.id, v: d.v }); return r.conflict ? r : tookChange(r) }, { seen: seeNew })) redraw()
}
async function deleteChange(d) {
  if (!await confirmAsk(t('change.delete_title', { number: d.number }), t('change.delete_body'), t('common.delete'), true)) return
  if (await act(async () => { const r = await call('changes.delete', { id: d.id, v: d.v }); if (!r?.conflict) Object.assign(NOW, { name: 'changes', args: {}, data: null, ready: false }); return r }, { seen: seeNew })) { say(t('common.deleted')); show(true) }
}

// ---------- editing ----------
const BRIEFS = new Map()
let pressing = false
addEventListener('pointerdown', () => { pressing = true }, true)
addEventListener('pointerup', () => { pressing = false }, true)
addEventListener('pointercancel', () => { pressing = false }, true)
/** Drawing while a field gives up the focus would take away the button that is being pressed, so it waits for the press to end. */
function drawSoon(draw = redraw) {
  if (!pressing) return setTimeout(draw)
  addEventListener('pointerup', () => setTimeout(draw, 30), { once: true })
}
function dirtyChange() { CE.dirty = true; drawChangeBar() }
/** Something the check looks at has changed: these items, or all of them, have to be checked again. */
function touchChange(ids) {
  for (const l of CE.lines) if (!ids || ids.includes(l.item.id)) { CE.asked.add(l.item.id); CE.checks = CE.checks.filter((c) => c.item !== l.item.id) }
  CE.checks = CE.checks.filter((c) => c.item != null)
  // An answer to what was asked before this change would undo it.
  Object.assign(CE, { checked: false, dirty: true, checking: false, planning: true, plan: CE.plan + 1 })
  drawSoon()
  replan()
}
function changeArgs() {
  return { ...(CE.id != null && { id: CE.id, v: CE.v }), kind: CE.kind, name: CE.name.trim(), descr: CE.descr, mode: CE.mode,
    lines: CE.lines.filter((l) => !l.auto || l.touched).map((l) => ({ item: l.item.id, next_status: l.next_status, ...(l.open && l.next_rev != null && { next_rev: l.next_rev }), ...(l.auto && { auto: true }) })),
    eff: { ...CE.eff, start: CE.eff.by_date ? CE.eff.start || null : null, end: CE.eff.by_date ? CE.eff.end || null : null, lot: CE.eff.by_lot ? CE.eff.lot : null },
    approvers: CE.approvers.map((a) => a.name), suppliers: CE.suppliers.map((s) => s.id), add_files: CE.add.map((f) => f.upload), drop_files: CE.drop }
}
/** Asks for the next versions, the drawings that come along and the checks. Only the newest question counts. */
async function askPlan() {
  const mine = CE
  const n = ++mine.plan
  mine.planning = true
  try {
    const { add_files, drop_files, ...args } = changeArgs()
    const out = await call('changes.plan', args)
    if (CE !== mine || n !== mine.plan) return null
    const known = new Map(mine.lines.map((l) => [l.item.id, l]))
    for (const l of out.lines) if (!known.has(l.item.id)) mine.asked.add(l.item.id)
    mine.lines = out.lines.map((l) => ({ ...l, touched: l.touched || known.get(l.item.id)?.touched, quote: known.get(l.item.id)?.quote }))
    return out
  } catch (e) {
    if (CE !== mine || n !== mine.plan) return null
    mine.checking = false
    throw e
  } finally { if (n === mine.plan) mine.planning = false }
}
const replan = later(() => runPlan(), 200)
async function runPlan() {
  if (!CE) return
  try {
    const out = await askPlan()
    if (!out) return
    CE.checking ? showChecks(out.checks) : drawSoon()
  } catch (e) { drawSoon(); sayError(e) }
}
/** The checks come with whichever plan is the newest, unless something is changed meanwhile. */
function checkChange() { CE.checking = true; return runPlan() }
function showChecks(checks) {
  Object.assign(CE, { checks, checked: true, checking: false })
  CE.asked.clear(); CE.shut.clear()
  changeTab = 'lines'
  redraw()
  byId('change-room')?.querySelector('.why-row.red, .why-row')?.scrollIntoView({ block: 'center' })
  const bad = checks.filter((c) => c.level === 'error').length
  say(bad ? t('change.checked_bad', { n: bad }) : checks.length ? t('change.checked_warn', { n: checks.length }) : t('change.checked_ok'), { error: bad > 0 })
}
const uploadWhy = () => CE.uploading.length > 0 && t('change.uploading_wait')
/** What keeps the order from being sent, in words. */
function submitWhy() {
  return [uploadWhy(), !CE.name.trim() && t('check.name'), !CE.lines.length && t('check.empty'), !effectFull() && t('change.eff_missing'),
    CE.lines.length > 0 && (!CE.checked || CE.asked.size > 0) && t('change.check_first'), CE.checked && CE.checks.some((c) => c.level === 'error') && t('change.has_errors')]
}
const effectFull = () => (!CE.eff.by_date || CE.eff.start && CE.eff.end && CE.eff.start <= CE.eff.end) && (!CE.eff.by_lot || CE.eff.lot !== 0)
/** `then` runs in the same go once it is saved. `after` gets the answer, also when the person first had to choose whose change stays. */
async function saveChange({ v, then, after }) {
  const args = { ...changeArgs(), ...(v != null && { v }) }
  const out = await act(async () => {
    const r = await call('changes.save', args)
    if (r.conflict) return r
    // Saved: from here on a new order has its number, whatever happens to what comes next.
    if (r.lines) tookChange(r); else NOW.args = { id: r.id }
    if (!then) { CE = null; return r }
    Object.assign(CE, { id: r.id, v: r.v, number: r.number ?? CE.number, dirty: false, add: [], drop: [], files: r.files ?? CE.files })
    return then(r)
  }, { again: (now) => saveChange({ v: now, then, after }), seen: seeNew })
  out ? after(out) : redraw()
}
const keepDraft = () => saveChange({ after() { say(t('common.saved')); NOW.data ? redraw() : show() } })
async function submitChange() {
  if (!await confirmAsk(t('change.submit_title'), t('change.submit_body'), t('change.submit'))) return
  await saveChange({
    then: async (r) => { const s = await call('changes.submit', { id: r.id, v: r.v }); if (s.conflict || !s.lines) return s; CE = null; return tookChange(s) },
    after(out) { if (!out.lines) return failedChecks(NOW.data, out.checks ?? []); redraw(); say(t('change.submitted')) },
  })
}
async function cancelChange() {
  if (CE.dirty && !await throwAway()) return
  const fresh = CE.id == null
  CE = null
  fresh ? back() : redraw()
}
function addLines(items) {
  const known = new Set(CE.lines.filter((l) => !l.auto).map((l) => l.item.id))
  const fresh = items.filter((b) => !known.has(b.id) && b.lock?.state !== 'open')
  CE.lines = [...CE.lines.filter((l) => !fresh.some((b) => b.id === l.item.id)), ...fresh.map(newLine)]
  if (fresh.length) touchChange(fresh.map((b) => b.id))
  return fresh.length
}
async function addPicked(ids) {
  const mine = CE
  const items = await Promise.all(ids.map(async (id) => BRIEFS.get(id) ?? call('items.get', { id }).catch(() => null)))
  if (!CE || CE !== mine) return
  const n = addLines(items.filter(Boolean))
  say(n ? t('change.added', { n }) : t('change.added_none'))
  changePane(true)
}
async function addAround(lines, way) {
  const mine = CE
  try {
    const found = await Promise.all(lines.map((l) => call('changes.around', { item: l.item.id, way })))
    if (!CE || CE !== mine) return
    const items = [...new Map(found.flatMap((f) => f.items).map((b) => [b.id, b])).values()]
    const n = addLines(items)
    const locked = items.filter((b) => b.lock?.state === 'open').length
    say([n ? t('change.added', { n }) : t(items.length ? 'change.added_none' : way === 'up' ? 'change.no_up' : 'change.no_down'), locked > 0 && t('change.added_locked', { n: locked })].filter(Boolean).join(' '))
    changePane(true)
  } catch (e) { sayError(e) }
}
function dropLines(ids) { CE.lines = CE.lines.filter((l) => !ids.includes(l.item.id) && !(l.auto && l.for?.length && l.for.every((x) => ids.includes(x)))); for (const id of ids) { CE.picked.delete(id); CE.asked.delete(id) } CE.checks = CE.checks.filter((c) => !ids.includes(c.item)); touchChange([]); changePane(true) }
function setStatus(lines, s) {
  const can = lines.filter((l) => RANK.indexOf(s) >= RANK.indexOf(l.now_status))
  for (const l of can) Object.assign(l, { next_status: s, next_rev: null, touched: l.auto || undefined })
  if (can.length < lines.length) say(t('change.status_down', { n: lines.length - can.length }))
  if (can.length) touchChange(can.map((l) => l.item.id))
}
async function setKind(kind) {
  if (kind === 'dco' && CE.lines.some((l) => l.next_status !== l.now_status || l.typed) && !await confirmAsk(t('change.dco_title'), t('change.dco_body'), t('change.dco_yes'))) return redraw()
  if (kind === 'dco') for (const l of CE.lines) Object.assign(l, { next_status: l.now_status, next_rev: null, open: false, typed: false })
  CE.kind = kind
  touchChange()
}
/** What was read from a text, after the person has looked at it. */
function fillChange(f) {
  if (f.kind) CE.kind = f.kind
  if (f.name) CE.name = f.name
  if (f.descr) CE.descr = f.descr
  if (f.eff) CE.eff = { ...CE.eff, ...f.eff }
  CE.found = { missing: f.missing ?? [], eff: f.eff ? f.eff_quote : '' }
  const known = new Set(CE.lines.map((l) => l.item.id))
  for (const l of f.lines ?? []) if (!known.has(l.item.id)) CE.lines.push({ ...newLine(l.item), quote: l.quote })
  for (const s of f.suppliers ?? []) if (!CE.suppliers.some((x) => x.id === s.id)) CE.suppliers.push({ id: s.id, name: s.name, mail: s.mail ?? '' })
  CE.dirty = true
}

function drawChangeBar() {
  const box = byId('change-bar')
  if (!box) return
  const noLines = !CE.lines.length && t('check.empty')
  box.replaceChildren(svg('pen'), h('span', {}, CE.number ? t('change.editing', { number: CE.number }) : t('change.new')), h('span', { class: 'gap' }),
    btn(t('common.cancel'), cancelChange, { id: 'change-cancel' }), btn(t('change.check'), checkChange, { icon: 'ok', id: 'change-check', why: noLines }),
    btn(t('change.save_draft'), keepDraft, { cls: 'main', id: 'change-save', why: [uploadWhy(), !CE.name.trim() && t('check.name')] }), btn(t('change.submit'), submitChange, { cls: 'main', id: 'change-submit', why: submitWhy() }))
}
function drawChangeEdit() {
  const bad = new Set(CE.checks.filter((c) => c.level === 'error' && c.item != null).map((c) => c.item)).size
  const left = h('div', { class: 'change-left', id: 'change-left' }, h('div', { class: 'edit wraps', id: 'change-bar' }),
    h('div', { class: 'page' },
      h('div', { class: 'tools kinds' }, seg(t('change.kind'), CE.kind, [['eco', t('eco.eco'), 'change'], ['mco', t('eco.mco'), 'sup'], ['dco', t('eco.dco'), 'file']], setKind, { eco: 'kind-eco', mco: 'kind-mco', dco: 'kind-dco' }), h('span', { class: 'gap' }),
        btn(t('change.fill'), () => readChange(), { cls: 'quiet', icon: 'ai', id: 'change-ai' })),
      CE.kind !== 'eco' && h('p', { class: 'dim small under-tabs' }, t(`change.${CE.kind}_hint`)),
      h('div', { class: 'form' }, label(t('field.name'), h('input', { type: 'text', id: 'change-name', maxlength: 120, value: CE.name, placeholder: t('change.name_hint'), oninput: (e) => { CE.name = e.target.value; dirtyChange() } })),
        h('div', { class: 'descr' }, label(t('field.descr'), h('textarea', { rows: 2, id: 'change-descr', value: CE.descr, placeholder: t('change.descr_hint'), oninput: (e) => { CE.descr = e.target.value; dirtyChange() } })),
          btn(t('change.write_ai'), () => wordsDialog({ kind: 'change', id: CE.id, use: (text) => { if (!CE) return; CE.descr = text; dirtyChange(); redraw() } }), { cls: 'quiet small', icon: 'ai', why: CE.id == null && t('change.save_first') }))),
      effectPanel(),
      CE.found?.missing.length > 0 && note('', 'warn', h('span', {}, t('change.missing', { names: CE.found.missing.join(', ') })), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), () => { CE.found.missing = []; redraw() }, { size: 14 })),
      changeWide(CE.checks, true),
      changeTabs(CE, bad), changeBody(CE, true)))
  changePane()
  const room = byId('change-room')
  if (room && CE.pane?.parentNode === room) room.firstElementChild.replaceWith(left)
  else put('main', h('div', { class: `with${CE.pane ? '' : ' alone'}`, id: 'change-room' }, left, CE.pane))
  CE.pane?.classList.toggle('shy', !CE.side)
  drawChangeBar()
}
function effectPanel() {
  const e = CE.eff, n = Number(S.next_lot.slice(4)) || 1
  const set = (x) => { Object.assign(e, x); touchChange() }
  const late = e.start && e.end && e.start > e.end
  return h('div', { class: `panel effect${e.by_date || e.by_lot ? '' : ' shut'}` }, h('h3', {}, t('change.effect'), !e.by_date && !e.by_lot && h('span', { class: 'plain' }, t(CE.kind === 'dco' ? 'change.eff_dco' : 'change.eff_none'))),
    h('div', { class: 'effect-row' }, check(t('change.by_date'), e.by_date, (on) => set(on ? { by_date: true, start: e.start ?? plusDays(S.today, 1), end: e.end ?? plusDays(S.today, 2) } : { by_date: false }), { id: 'eff-date' }),
      e.by_date && [h('label', {}, t('field.start'), h('input', { type: 'date', id: 'eff-start', value: e.start ?? '', class: !e.start || late ? 'bad' : null, onchange: (x) => set({ start: x.target.value || null }) })),
        h('label', {}, t('field.end'), h('input', { type: 'date', id: 'eff-end', value: e.end ?? '', class: !e.end || late ? 'bad' : null, onchange: (x) => set({ end: x.target.value || null }) }))]),
    late && h('p', { class: 'small red-text' }, t('check.eff_order')), e.by_date && e.start && e.start < S.today && h('p', { class: 'small amber-text' }, t('check.past')),
    h('div', { class: 'effect-row' }, check(t('change.by_lot'), e.by_lot, (on) => set(on ? { by_lot: true, lot: e.lot || n } : { by_lot: false }), { id: 'eff-lot' }),
      e.by_lot && [pick(t('change.lot_which'), e.lot == null ? 'next' : 'number', [['number', t('change.lot_number')], ['next', t('change.next_lot')]], (v) => set({ lot: v === 'next' ? null : n })),
        e.lot != null && h('label', {}, h('span', { class: 'num' }, 'LOT-'), h('input', { type: 'text', inputmode: 'numeric', id: 'eff-lot-number', class: `lot-no${e.lot ? '' : ' bad'}`, 'aria-label': t('field.lot'), value: e.lot ? String(e.lot).padStart(5, '0') : '', onchange: (x) => set({ lot: Number(/^\s*(?:LOT-)?(\d+)\s*$/i.exec(x.target.value)?.[1] ?? 0) }) }), h('span', { class: 'dim small' }, t('change.lot_next_is', { lot: S.next_lot })))]),
    CE.kind === 'dco' && (e.by_date || e.by_lot) && h('div', { class: 'effect-row' }, check(t('change.override'), e.override, (on) => set({ override: on }))),
    CE.found?.eff && h('p', { class: 'small dim quote' }, CE.found.eff))
}
function lineEditor(d) {
  const lines = inOrder(d.lines), picked = lines.filter((l) => d.picked.has(l.item.id)), none = !picked.length && t('change.pick_first'), dco = d.kind === 'dco'
  const bulk = h('select', { 'aria-label': t('change.set_status'), id: 'bulk-status', disabled: !picked.length || dco, title: none || (dco ? t('change.dco_locked') : null), onchange: (e) => { const s = e.target.value; e.target.value = ''; if (s) setStatus(picked, s) } }, h('option', { value: '' }, t('change.set_status')), RANK.slice(1).map((s) => h('option', { value: s }, t(`status.${s}`))))
  const box = h('div', { class: 'box scroll' }, h('table', { class: 'line-edit' }, h('thead', {}, h('tr', {},
    h('th', { class: 'slim' }, h('input', { type: 'checkbox', 'aria-label': t('common.select_all'), checked: lines.length > 0 && picked.length === lines.length, disabled: !lines.length, onchange: (e) => { d.picked = new Set(e.target.checked ? lines.map((l) => l.item.id) : []); redraw() } })),
    h('th', { class: 'slim', 'aria-label': t('change.check') }), [t('field.number'), t('field.name'), t('field.rev'), t('field.status'), ''].map((x) => h('th', {}, x)))),
    h('tbody', {}, lines.length ? lines.flatMap((l, n) => [lineRow(d, l, n, lines, dco), ...whyRows(d, l, [2, 5], true)]) : h('tr', {}, h('td', { colspan: 7 }, h('div', { class: 'drop-here' }, svg('item', 22), h('span', {}, t('change.lines_none')), btn(t('change.pick_items'), () => openSide(), { cls: 'small narrow-only', icon: 'plus' })))))))
  box.addEventListener('dragover', (e) => { if ([...e.dataTransfer.types].includes('text/x-item')) { e.preventDefault(); box.classList.add('over') } })
  box.addEventListener('dragleave', (e) => { if (!box.contains(e.relatedTarget)) box.classList.remove('over') })
  box.addEventListener('drop', (e) => { box.classList.remove('over'); const x = e.dataTransfer.getData('text/x-item'); if (x) { e.preventDefault(); addPicked(JSON.parse(x)) } })
  return h('div', {}, h('div', { class: 'tools' }, bulk, btn(t('change.add_down'), () => addAround(picked, 'down'), { cls: 'small', why: none }), btn(t('change.add_up'), () => addAround(picked, 'up'), { cls: 'small', why: none }),
    btn(t('change.take_out'), () => dropLines(picked.filter((l) => !l.auto).map((l) => l.item.id)), { cls: 'small', why: none || !picked.some((l) => !l.auto) && t('change.auto_stays') }),
    btn(t('change.pick_items'), () => openSide(), { cls: 'small narrow-only', icon: 'plus' }), h('span', { class: 'gap' }), d.planning && spin(), h('span', { class: 'dim small' }, picked.length ? t('common.picked', { n: picked.length }) : t('common.count', { n: lines.length }))), box)
}
let lineLast = null
function lineRow(d, l, n, lines, dco) {
  const id = l.item.id
  const toggle = (e) => {
    const on = e.target.checked
    for (const x of e.shiftKey && lineLast != null ? lines.slice(Math.min(lineLast, n), Math.max(lineLast, n) + 1) : [l]) on ? d.picked.add(x.item.id) : d.picked.delete(x.item.id)
    lineLast = n
    redraw()
  }
  const auto = !l.open || dco
  const rows = [
    { text: t('change.add_down'), icon: 'tree', run: () => addAround([l], 'down') }, { text: t('change.add_up'), icon: 'up', run: () => addAround([l], 'up') },
    { text: t('change.differs'), icon: 'copy', run: () => compareLine(d, l) }]
  return h('tr', { 'data-id': id, 'aria-selected': d.picked.has(id) },
    h('td', { class: 'slim' }, h('input', { type: 'checkbox', checked: d.picked.has(id), 'aria-label': `${l.item.number} ${l.item.name}`, onclick: toggle })), h('td', { class: 'slim' }, markButton(d, l)),
    h('td', { class: l.auto ? 'under' : null }, h('span', { class: 'num-tools' }, itemLink(l.item), icoBtn('tree', t('change.used'), (e) => usedPop(e.currentTarget, l.item), { size: 14 }), icoBtn('copy', t('change.differs'), () => compareLine(d, l), { size: 14 }))),
    h('td', { class: 'wide', title: l.quote ? `${l.item.name}: ${l.quote}` : l.item.name }, l.item.name, ' ', l.auto && h('span', { class: 'pill', title: t('change.auto_why') }, t('change.auto')), l.quote && h('div', { class: 'small dim cut quote' }, l.quote)),
    h('td', {}, h('span', { class: 'next' }, revText(l.now_rev), svg('arrow', 12), h('input', { type: 'text', class: `rev-field${auto ? ' auto' : ''}`, value: l.next_rev ?? '', disabled: auto, maxlength: 3, 'aria-label': `${t('change.next_rev')}: ${l.item.name}`, title: auto ? t(dco ? 'change.dco_locked' : 'change.rev_auto') : null,
      onchange: (e) => { l.next_rev = e.target.value.trim().toUpperCase(); l.typed = true; if (l.auto) l.touched = true; touchChange([id]) } }))),
    h('td', {}, h('span', { class: 'next' }, status(l.now_status), svg('arrow', 12), h('select', { 'aria-label': `${t('change.next_status')}: ${l.item.name}`, disabled: dco, title: dco ? t('change.dco_locked') : null, onchange: (e) => setStatus([l], e.target.value) }, RANK.slice(RANK.indexOf(l.now_status)).map((s) => h('option', { value: s, selected: s === l.next_status }, t(`status.${s}`)))))),
    h('td', { class: 'right line-acts' }, icoBtn('dots', t('change.more_of', { name: l.item.name }), (e) => menu(e.currentTarget, rows), { size: 18 }), icoBtn('x', t('change.take_out_of', { name: l.item.name }), () => dropLines([id]), { size: 14, why: l.auto && t('change.auto_stays') })))
}

// ---------- the panel on the right ----------
const openSide = () => { CE.side = true; redraw(); CE.pane?.querySelector('input')?.focus() }
const closeSide = () => { CE.side = false; redraw() }
/** Makes the panel of the open tab. It stays the same element while the rest is drawn, so what was typed in it stays. */
function changePane(again = false) {
  if (!CE || CE.paneTab === changeTab && !again) return
  if (again && CE.paneTab === changeTab && CE.pane?.reread) return CE.pane.reread()
  CE.paneTab = changeTab
  CE.pane = { lines: linePane, approvers: approverPane, notify: supplierPane, files: filePane, log: () => null }[changeTab]()
}
const paneOf = (title, ...rest) => h('aside', { class: 'pane', 'aria-label': title }, h('div', { class: 'head' }, h('h2', {}, title), h('span', { class: 'gap' }), icoBtn('x', t('common.close'), closeSide, { cls: 'narrow-only' })), rest)
function linePane() {
  const pane = itemPicker({ id: 'change-picker', title: t('change.pick_items'), add: t('change.put_in'), onadd: addPicked, closed: closeSide, async no(rows) {
    const why = {}
    for (const r of rows) {
      BRIEFS.set(r.id, r)
      if (CE?.lines.some((l) => !l.auto && l.item.id === r.id)) why[r.id] = t('change.already')
      else if (r.lock?.state === 'open') why[r.id] = t('common.locked_in', { number: r.lock.number })
      else if (r.last?.status === 'old') why[r.id] = t('check.old')
      else if (CE?.kind === 'dco' && !r.last) why[r.id] = t('change.never_released')
    }
    return why
  } })
  pane.querySelector('.head .icon')?.classList.add('narrow-only')
  return pane
}
function approverPane() {
  const list = h('div', { class: 'picks' })
  let q = '', n = 0
  const add = (name) => {
    name = name.trim()
    if (!name) return
    if (CE.approvers.some((a) => a.name.toLowerCase() === name.toLowerCase())) return say(t('error.approver_used', { name }))
    CE.approvers.push({ name, me: false, decision: null, memo: '', at: null, proxy: false })
    q = ''; pane.querySelector('input').value = ''
    dirtyChange(); redraw(); read()
  }
  const read = async () => {
    const mine = ++n
    const { rows } = await call('ask.people', { q }).catch(() => ({ rows: [] }))
    if (mine !== n || !CE) return
    const free = rows.filter((r) => !CE.approvers.some((a) => a.name === r.name))
    const name = q.trim()
    list.replaceChildren(...free.map((r) => h('div', { class: 'pick' }, h('span', { class: 'cut' }, r.name, ' ', h('span', { class: 'dim small' }, r.dept || (r.from === 'before' ? t('change.before') : ''))), btn(t('common.add'), () => add(r.name), { cls: 'small', 'aria-label': `${t('common.add')}: ${r.name}` }))),
      ...(name && !free.some((r) => r.name === name) ? [btn(t('change.add_name', { name }), () => add(name), { cls: 'quiet', icon: 'plus', id: 'approver-add' })] : []), ...(!name && !free.length ? [h('p', { class: 'dim pad' }, t('change.approver_hint'))] : []))
  }
  const slow = later(read, 300)
  const pane = paneOf(t('change.add_approver'), searchBox(t('change.approver_name'), '', (v) => { q = v; slow() }, { id: 'approver-name', onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) add(e.target.value) } }), h('p', { class: 'dim small pane-hint' }, t('change.approver_body')), list)
  pane.reread = read
  read()
  return pane
}
function supplierPane() {
  const list = h('div', { class: 'picks' }), F = { name: '', mail: '' }
  let all = [], q = ''
  const paint = () => {
    const rows = all.filter((s) => !s.ended && `${s.name} ${s.mail} ${s.person}`.toLowerCase().includes(q.trim().toLowerCase()))
    list.replaceChildren(...rows.map((s) => h('label', { class: 'pick', 'data-id': s.id }, h('input', { type: 'checkbox', checked: CE.suppliers.some((x) => x.id === s.id), onchange: (e) => { CE.suppliers = e.target.checked ? [...CE.suppliers, s] : CE.suppliers.filter((x) => x.id !== s.id); dirtyChange(); redraw() } }), h('span', { class: 'cut' }, s.name), h('span', { class: 'dim small cut' }, s.mail))), ...(rows.length ? [] : [h('p', { class: 'dim pad' }, t(all.length ? 'common.search_none' : 'sup.empty'))]))
  }
  const read = async () => { try { all = (await call('suppliers.list')).rows; if (CE) paint() } catch (e) { sayError(e) } }
  const add = async () => {
    const mine = CE
    const out = await act(() => call('suppliers.save', { name: F.name.trim(), person: '', mail: F.mail.trim(), phone: '', note: '', ended: false }))
    if (!out || CE !== mine) return
    CE.suppliers.push({ id: out.id, name: F.name.trim(), mail: F.mail.trim() })
    Object.assign(F, { name: '', mail: '' })
    for (const x of pane.querySelectorAll('.quick input')) x.value = ''
    dirtyChange(); redraw(); read()
  }
  const go = btn(t('common.add'), () => F.name.trim() ? add() : say(t('error.name')), { cls: 'small', icon: 'plus', id: 'quick-supplier' })
  const pane = paneOf(t('change.pick_suppliers'), searchBox(t('sup.find'), '', (v) => { q = v; paint() }), list,
    h('div', { class: 'quick form' }, h('h3', {}, t('change.new_supplier')), label(t('field.name'), h('input', { type: 'text', oninput: (e) => { F.name = e.target.value } })), label(t('field.mail'), h('input', { type: 'text', inputmode: 'email', oninput: (e) => { F.mail = e.target.value } })), h('div', {}, go)))
  pane.reread = read
  read()
  return pane
}
function filePane() {
  const take = async (files) => {
    const box = CE
    box.uploading.push(...files)
    const tell = () => { if (CE === box) { dirtyChange(); redraw() } }
    tell()
    for (const f of files) {
      try { const up = await upload(f); box.add.push({ upload: up, name: up.name, size: f.size ?? 0 }) } catch (e) { if (CE === box) sayError(e) }
      box.uploading.splice(box.uploading.indexOf(f), 1)
      tell()
      if (CE !== box) return
    }
  }
  return paneOf(t('change.add_files'), dropZone(h('div', { class: 'file-drop' }, svg('up', 22), h('p', {}, t('change.files_drop')), fileButton(t('common.choose_file'), take, { multiple: true, cls: 'small' })), take), h('p', { class: 'dim small pane-hint' }, t('change.files_body')))
}
