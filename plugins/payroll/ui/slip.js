// Payslips: who on the left, one sheet as it will be printed on the right.
/** `at`: whose sheet is seen. `picked`: whose are saved. */
let V = null, sheetTurn = 0, wordTimer

function openSlip(staff = null) {
  const book = S.ledger
  if (!book) return
  V = { month: book.month, closed: book.closed, lines: book.lines, at: staff ?? book.lines[0]?.staff, picked: new Set(staff == null ? book.lines.map((l) => l.staff) : [staff]), each: false, word: book.word ?? '', kept: book.word ?? '' }
  V.dialog = openDialog({ id: 'slip', wide: true, title: () => t('slip_ui.title', { month: monthText(V.month) }), month: V.month, make: makeSlip, drawn: drawSlip, place: () => [V.at == null ? 'slip' : `slip-${V.at}`], turn: slipTurn, onclose: () => { keepWord(); V = null } })
  drawSlip()
  follow(V.dialog, () => {
    const { closed, lines, word } = S.ledger, was = V.lines.find((l) => l.staff === V.at)
    const locked = V.closed !== closed, typed = { word: V.word }
    Object.assign(V, { closed, lines })
    for (const id of V.picked) if (!lines.some((l) => l.staff === id)) V.picked.delete(id)
    if (was && !lines.some((l) => l.staff === V.at)) {
      V.at = null
      sayGone('gone.person', { name: was.name })
    }
    if (locked && closed && V.word.trim() !== V.kept) sayGone('gone.closed', { month: monthText(V.month) })
    const kept = { word: V.sent?.trim() === word ? word : V.kept }
    if (merge(typed, kept, { word: word ?? '' })) sayBoth()
    Object.assign(V, { word: typed.word, kept: kept.word })
    const el = byId('slip-word')
    if (locked) V.dialog.draw()
    else {
      if (el && el.value !== V.word) el.value = V.word
      drawSlip()
    }
  })
}
function drawSlip() {
  // The first time, before the window is known here.
  if (!V?.dialog) return
  drawPicks()
  drawActs()
  seeSheet(V.at)
}
/** Another sheet in the open window. */
function slipTurn([part, ...more]) {
  const at = Number(/^slip-(\d+)$/.exec(part)?.[1])
  if (more.length || !V.lines.some((l) => l.staff === at)) return false
  V.at = at
  drawSlip()
  return true
}
function makeSlip() {
  V.shown = null
  return {
    body: h('div', { class: 'slips' },
      h('div', { class: 'slip-side' }, h('div', { id: 'slip-who' }),
        V.closed ? V.word && h('p', { class: 'hint' }, t('slip_ui.word_closed'))
          : field(t('slip_ui.word'), h('textarea', { id: 'slip-word', rows: 3, maxlength: 200, value: V.word, oninput: (e) => { V.word = e.target.value; clearTimeout(wordTimer); wordTimer = setTimeout(keepWord, 700) }, onblur: () => keepWord() }), { hint: t('slip_ui.word_hint') })),
      h('div', { class: 'slip-main' }, h('article', { id: 'slip-page', tabindex: '-1', 'aria-live': 'polite' }))),
    foot: h('div', { id: 'slip-acts' }),
  }
}
/** Typed words are kept by themselves, one after another. */
let wordQueue = Promise.resolve()
function keepWord() {
  clearTimeout(wordTimer)
  const v = V
  if (!v || v.closed || v.word.trim() === v.kept || v.word === v.sent || !S.months.some((m) => m.month === v.month)) return wordQueue
  const word = v.sent = v.word
  return wordQueue = wordQueue.then(async () => {
    changing++
    try {
      await call('ledger.save', { month: v.month, word })
      // The server cuts what is around it. The box keeps it, since the person may be typing on.
      v.kept = word.trim()
      const el = byId('slip-word')
      if (el) TYPED.saved(el, word)
    } finally { changing--; v.sent = null }
    await load()
  }).catch(sayError)
}

// ---------- who ----------
function drawPicks() {
  const all = V.lines.length > 0 && V.lines.every((l) => V.picked.has(l.staff)), top = byId('slip-list')?.scrollTop ?? 0
  const at = byId('slip-who').contains(document.activeElement) ? handle(document.activeElement) : null
  put('slip-who',
    h('div', { class: 'slip-one' }, select(V.at, [...(V.at == null ? [['', t('input.pick')]] : []), ...V.lines.map((l) => [l.staff, [l.name, l.dept].filter(Boolean).join(' · ')])], (id) => { if (!id) return; if (!all) V.picked = new Set([+id]); V.at = +id; drawPicks(); drawActs(); seeSheet(+id) }, { id: 'slip-choose', 'aria-label': t('slip_ui.see') })),
    check(t('slip_ui.all', { n: V.lines.length }), all, (on) => { V.picked = new Set(on ? V.lines.map((l) => l.staff) : narrow() && V.at != null ? [V.at] : []); drawPicks(); drawActs() }, { id: 'slip-all' }),
    h('ul', { id: 'slip-list' }, V.lines.map((l) => h('li', { class: l.staff === V.at ? 'on' : '', 'data-id': l.staff },
      h('input', { type: 'checkbox', checked: V.picked.has(l.staff), 'data-key': 'pick' + l.staff, 'aria-label': t('slip_ui.pick', { name: l.name }), onchange: (e) => { e.target.checked ? V.picked.add(l.staff) : V.picked.delete(l.staff); drawPicks(); drawActs() } }),
      h('button', { type: 'button', 'data-key': 'see' + l.staff, 'aria-current': l.staff === V.at && 'true', onclick: () => { V.at = l.staff; drawPicks(); drawActs(); seeSheet(l.staff) } }, h('b', {}, l.name), h('span', { class: 'hint' }, l.dept), h('span', { class: 'hint num' }, money(l.net)))))))
  byId('slip-list').scrollTop = top
  mark()
  if (at) byId('slip-who').querySelector(at)?.focus({ preventScroll: true })
}
const narrow = () => matchMedia('(max-width: 760px)').matches
function drawActs() {
  const n = V.picked.size
  const at = byId('slip-acts').contains(document.activeElement) ? handle(document.activeElement) : null
  put('slip-acts',
    h('div', { class: 'slip-notes hint' }, h('p', {}, sentences(t('common.has_pay'), t('slip_ui.print'))), n > 1 && !V.each && h('p', { class: 'warn' }, t('slip_ui.one_each'))),
    n > 1 && check(t('slip_ui.each'), V.each, (on) => { V.each = on; drawActs() }, { id: 'slip-each' }),
    btn(t('slip_ui.copy'), copySlip, '', { id: 'slip-copy', disabled: V.at == null }),
    btn(V.busy ? [spin(), t('slip_ui.save', { n })] : t('slip_ui.save', { n }), saveSlips, 'accent', { id: 'slip-save', disabled: !n || V.busy }))
  if (at) byId('slip-acts').querySelector(at)?.focus({ preventScroll: true })
}
const copySlip = () => once('slip-copy', async () => { const { month, at } = V; await keepWord(); await copy((await call('slip.text', { month, staff: at })).text) })
const saveSlips = () => once('slip-save', async () => {
  const v = V
  v.busy = true
  drawActs()
  try {
    await keepWord()
    await saveFiles({ what: 'slips', month: v.month, staff: v.lines.map((l) => l.staff).filter((id) => v.picked.has(id)), each: v.each && v.picked.size > 1 })
  } finally {
    v.busy = false
    if (V === v) drawActs()
  }
})

// ---------- the sheet ----------
async function seeSheet(staff) {
  const mine = ++sheetTurn, v = V
  if (staff == null) return put('slip-page', h('p', { class: 'empty' }, t(v.lines.length ? 'gone.pick_person' : 'slip_ui.nobody')))
  try {
    const s = await call('slip', { month: v.month, staff })
    if (mine !== sheetTurn || V !== v) return
    put('slip-page', sheet(s))
    if (v.shown !== staff) byId('slip-page').parentElement.scrollTop = 0
    v.shown = staff
  } catch (e) {
    if (mine !== sheetTurn || V !== v) return
    // The sheet of the same person stays.
    if (v.shown === staff && !isGone(e)) return say(t('error.behind'), { error: true, ms: 6000 })
    v.shown = null
    put('slip-page', h('p', { class: 'bad' }, failText(e)))
  }
}
function sheet(s) {
  const facts = [['name', s.name], ['number', s.number], ['dept', s.dept], ['title', s.title], ['joined', dayText(s.joined)]].filter(([, x]) => x).map(([k, x]) => [t('common.' + k), x])
  facts.push([t('slip_ui.pay_day'), dayText(s.pay_day)], [t('slip_ui.span'), t('slip.span', { from: dayText(s.from), to: dayText(s.to) })])
  const part = (title, list, sum, valued) => h('table', {}, h('caption', {}, title),
    h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('slip_ui.item')), valued && h('th', { scope: 'col', class: 'num' }, t('slip_ui.value')), h('th', { scope: 'col', class: 'num' }, t('slip_ui.amount')), h('th', { scope: 'col' }, t('slip_ui.how')))),
    h('tbody', {}, list.map((x) => h('tr', {}, h('th', { scope: 'row' }, x.name), valued && h('td', { class: 'num value' }, x.value), h('td', { class: 'num amount' }, comma(x.amount)), h('td', { class: 'calc-way' }, x.how)))),
    h('tfoot', {}, h('tr', {}, h('th', { scope: 'row' }, sum[0]), valued && h('td', { class: 'value' }), h('td', { class: 'num amount' }, comma(sum[1])), h('td', { class: 'calc-way' }))))
  return [
    h('header', {}, h('div', {}, s.company && h('p', {}, s.company), h('h3', {}, s.heading)), !s.closed && h('strong', { class: 'draft' }, t('slip_ui.draft'))),
    h('dl', { class: 'facts' }, facts.map(([k, x]) => h('div', {}, h('dt', {}, k), h('dd', {}, x)))),
    h('dl', { class: 'sums' }, ['pay', 'deduct', 'net'].map((k) => h('div', { class: k }, h('dt', {}, t('total.' + k)), h('dd', { class: 'num' }, won(s.totals[k]))))),
    part(t('slip_ui.pays'), s.pay, [t('total.pay'), s.totals.pay], s.pay.some((x) => x.value)),
    part(t('slip_ui.offs'), s.deduct, [t('total.deduct'), s.totals.deduct], false),
    s.word && h('p', { class: 'word' }, s.word)]
}
