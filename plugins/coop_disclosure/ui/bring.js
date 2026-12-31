// Bringing in a paper: which one it is, its text, what was found in it, and only then what is saved.
const PAPERS = ['approved', 'book', 'result', 'roster', 'minutes', 'papers']
const MEMBERS = ['producer', 'consumer', 'staff', 'volunteer', 'backer']
const AI_WAIT = 60_000
let B = null

function bring(side = null) {
  if (B) return
  B = { id: F.id, side: side ?? 'approved', text: '', doc: '', named: false, stage: 'text', by: null, busy: false, turn: 0, out: null, roster: null, columns: null, kinds: {}, hand: {}, skipped: null, timer: null }
  B.box = modal('bring-box', {
    title: t('ui.bring.open'), wide: true,
    guard: async () => (!B.out && !B.roster && !Object.values(B.hand).some(Boolean) && !B.text.trim()) || confirmAsk(t('ui.bring.leave_ask'), t('ui.bring.leave_body'), t('ui.bring.leave'), true),
    onclose: () => { clearTimeout(B.timer); B = null },
  })
  B.box.el.querySelector('.sheet-head .icon').id = 'bring-close'
  drawBring()
  byId('bring-text')?.focus()
}
function drawBring() {
  if (!B) return
  const { body, foot, el } = B.box
  el.dataset.stage = B.stage
  // The window is drawn by itself, so what is typed in it is put back by its own values.
  const at = document.activeElement?.id, top = body.scrollTop
  const [main, actions] = B.stage === 'text' ? textStage() : B.stage === 'found' ? foundStage() : B.stage === 'roster' ? rosterStage() : B.stage === 'hand' ? handStage() : skippedStage()
  body.replaceChildren(...[main].flat().filter(Boolean))
  foot.replaceChildren(...actions.flat().filter(Boolean))
  body.scrollTop = top
  if (at && byId(at) && el.contains(byId(at))) byId(at).focus({ preventScroll: true })
}

// ---------- the text ----------
function textStage() {
  const roster = B.side === 'roster'
  const text = h('textarea', { id: 'bring-text', class: 'field', maxlength: 200000, readOnly: B.busy, placeholder: t('ui.bring.paste'), 'aria-label': t('ui.bring.paste'), oninput: (e) => { B.text = e.target.value; size.textContent = t('ui.bring.size', { n: B.text.length }); size.className = B.text.length > 60000 && !roster ? 'sub warnish' : 'sub' } })
  text.value = B.text
  const size = h('span', { class: 'sub num' }, t('ui.bring.size', { n: B.text.length }))
  const pickFile = h('input', { type: 'file', id: 'bring-file', class: 'away', tabindex: '-1', accept: '.txt,.csv,.tsv,.xlsx,.xls,.pdf,.hwpx,.hwp', 'aria-label': t('ui.bring.file'), onchange: (e) => { const [f] = e.target.files; e.target.value = ''; if (f) openFile(f) } })
  const doc = h('input', { id: 'bring-doc', class: 'field', maxlength: 80, value: B.doc, placeholder: t('ui.bring.doc'), 'aria-label': t('ui.bring.doc'), oninput: (e) => { B.doc = e.target.value; B.named = true } })
  const drop = h('div', { class: 'drop', ondragover: (e) => { e.preventDefault(); drop.dataset.over = 'yes' }, ondragleave: () => { delete drop.dataset.over }, ondrop: (e) => { e.preventDefault(); delete drop.dataset.over; const [f] = e.dataTransfer.files; if (f) openFile(f); else { const s = e.dataTransfer.getData('text'); if (s) { B.text = s; drawBring() } } } }, text,
    h('div', { class: 'drop-foot' }, btn([svg('file', 15), t('ui.bring.file')], () => pickFile.click(), 'small', { id: 'bring-pick' }), btn(t('ui.bring.example'), example, 'small quiet', { id: 'bring-example' }), h('span', { class: 'gap' }), size), pickFile)
  const main = h('div', { class: 'bring-cols' },
    h('div', { class: 'bring-sides', role: 'group', 'aria-label': t('ui.bring.which') }, PAPERS.map((s) => h('button', { type: 'button', id: `bring-side-${s}`, class: 'bring-side', 'aria-pressed': B.side === s, disabled: B.busy, onclick: () => { B.side = s; drawBring() } }, h('b', {}, t(`side.${s}`)), h('small', {}, t(`ui.papers_long.${s}`))))),
    h('div', { class: 'bring-text' }, doc, drop))
  if (B.busy) return [main, [h('span', { class: 'sub', role: 'status' }, t(B.busy === 'file' ? 'ui.bring.opening' : 'ui.bring.reading')), h('span', { class: 'gap' }), btn([spin(), t('ui.stop')], () => stopRead(), '', { id: 'bring-stop' })]]
  const hand = B.side !== 'minutes' && B.side !== 'papers' && btn(t('ui.bring.hand'), () => { B.stage = 'hand'; drawBring() }, 'quiet', { id: 'bring-hand' })
  return [main, roster
    ? [h('span', { class: 'sub' }, t('ui.bring.roster_stays')), h('span', { class: 'gap' }), hand, btn(t('ui.bring.count'), () => { countRoster() }, 'fill', { id: 'roster-count' })]
    : [h('span', { class: 'sub' }, t('ui.bring.sent')), h('span', { class: 'gap' }), hand, btn(t('ui.bring.rules'), () => { readText(false) }, '', { id: 'bring-rules' }), btn([svg('spark', 15), t('ui.bring.ai')], () => { readText(true) }, 'fill', { id: 'bring-ai' })]]
}
async function example() {
  const mine = B
  try { const { text } = await call('sample.text', { side: B.side }); if (B !== mine) return; B.text = text; if (!B.doc) B.doc = t(`side.${B.side}`); drawBring() } catch (e) { sayError(e) }
}
async function openFile(file) {
  if (B.busy) return
  if (file.size > 10 * 1024 * 1024) return say(t('error.file_big'), { error: true, ms: 7000 })
  const mine = ++B.turn, box = B
  B.busy = 'file'
  drawBring()
  try {
    const data = await new Promise((resolve, reject) => { const r = new FileReader(); r.onload = () => resolve(String(r.result).split(',')[1] ?? ''); r.onerror = () => reject(new Error('error.file_unread')); r.readAsDataURL(file) })
    const { text, name } = await call('file.text', { name: file.name, data })
    if (B !== box || mine !== B.turn) return
    B.text = text
    if (!B.named || !B.doc) B.doc = (name || file.name).slice(0, 80)
  } catch (e) { if (B !== box || mine !== B.turn) return; say(errorText(e), { error: true, ms: 8000 }) }
  B.busy = false
  drawBring()
}
/** The answer that was waited for no longer counts. After the model the rules read the same text at once. */
function stopRead(late = false) {
  const was = B.busy
  B.turn++
  B.busy = false
  clearTimeout(B.timer)
  if (was === 'ai') readText(false, late)
  else drawBring()
}
async function readText(ai, failed = ai) {
  if (!B.text.trim()) { say(t('error.nothing'), { error: true }); return byId('bring-text')?.focus() }
  if (B.busy) return
  const mine = ++B.turn, box = B
  B.busy = ai ? 'ai' : 'rules'
  B.failed = failed
  if (ai) B.timer = setTimeout(() => { if (B === box && mine === B.turn) stopRead(true) }, AI_WAIT)
  drawBring()
  try {
    const r = await call('read', { id: B.id, side: B.side, doc: B.doc.trim() || t(`side.${B.side}`), text: B.text, ai })
    if (B !== box || mine !== B.turn) return
    B.out = { ...r, rows: r.rows.map(found), texts: r.texts.map(found), officers: r.officers.map(found), records: r.records.map(found), meetings: r.meetings.map(found), businesses: r.businesses.map(found) }
    B.stage = 'found'
  } catch (e) { if (B !== box || mine !== B.turn) return; sayError(e) }
  clearTimeout(B.timer)
  B.busy = false
  drawBring()
}

// ---------- what was found ----------
/** A sign nobody is sure of has to be chosen, and a row without a value cannot go in. */
const found = (x) => ({ ...x, on: x.on ?? true, sure: !x.notes?.includes('sign') })
const FOUND = ['rows', 'texts', 'officers', 'records', 'meetings', 'businesses']
const chosen = () => FOUND.flatMap((k) => B.out[k].filter((x) => x.on))
/** Why the rows that are chosen cannot go in yet, or ''. */
function takeWhy() {
  const on = chosen()
  if (!on.length) return t('ui.bring.choose')
  if (B.out.rows.some((r) => r.on && !r.sure)) return t('ui.bring.sign_first')
  if (B.out.rows.some((r) => r.on && (r.bad || r.value == null))) return t('error.number')
  if (B.out.businesses.some((b) => b.on && (b.main == null || !b.type))) return t('error.undecided')
  return ''
}
function foundStage() {
  const o = B.out, n = FOUND.reduce((sum, k) => sum + o[k].length, 0)
  const why = h('span', { class: 'sub', id: 'take-why' })
  const go = btn('', takeFound, 'fill', { id: 'bring-take', 'aria-describedby': 'take-why' })
  const sync = () => { why.textContent = takeWhy(); go.disabled = !!takeWhy(); go.textContent = t('ui.bring.take', { n: chosen().length }) }
  B.sync = sync
  sync()
  const back = btn(t('ui.bring.back'), () => { B.stage = 'text'; B.out = null; drawBring() }, 'quiet', { id: 'bring-back' })
  if (!n) return [h('div', { class: 'none-found' }, h('h3', {}, t('ui.bring.nothing')), h('p', { class: 'sub' }, t('ui.bring.nothing_says')), h('p', { class: 'old-text' }, B.text.slice(0, 1200))), [back, h('span', { class: 'gap' }), ['minutes', 'papers'].includes(B.side) ? null : btn(t('ui.bring.hand'), () => { B.stage = 'hand'; drawBring() }, 'fill', { id: 'bring-hand' })]]
  const hidden = ['rrn', 'phone', 'mail'].filter((k) => o.private?.[k] > 0)
  const notes = [
    B.failed && o.by === 'rules' && h('span', {}, t('ui.bring.by_rules')),
    o.dropped > 0 && h('span', {}, t('ui.bring.dropped', { n: o.dropped })), o.cut && h('span', {}, t('ui.bring.cut')),
    o.missing?.length > 0 && h('span', {}, t('ui.bring.missing', { what: o.missing.slice(0, 6).map((k) => (typeof raw(`item.${k}`) === 'string' ? t(`item.${k}`) : t(`text.${k}`))).join(', '), more: Math.max(0, o.missing.length - 6) })),
  ].filter(Boolean)
  const block = (kind, title, lines) => o[kind].length > 0 && h('section', { class: `found f-${kind}` }, h('h3', {}, title, h('span', { class: 'num sub' }, comma(o[kind].length))), lines)
  return [[
    h('div', { class: 'found-top' }, h('p', {}, h('b', {}, t('ui.bring.found', { n })), notes.map((x) => [' · ', x])), hidden.length > 0 && h('p', { class: 'note warn' }, svg('lock', 15), h('span', {}, hidden.map((k) => t(`ui.bring.private_${k}`, { n: o.private[k] })).join(', '), '. ', t('ui.bring.private_says')))),
    block('rows', t('ui.bring.values'), o.rows.map((r, i) => foundRow(r, i, sync))),
    block('texts', t('ui.bring.texts'), o.texts.map((r, i) => foundText(r, i, sync))),
    block('officers', t('ui.items.officers'), o.officers.map((r, i) => foundLine(r, `officer-${i}`, [postName(r.post), r.name].join(' '), [r.career, r.employee && t('ui.items.employee')], sync))),
    block('records', t('record.history'), o.records.map((r, i) => foundLine(r, `record-${i}`, dated(r.day), [r.body], sync))),
    block('meetings', t('ui.group.meetings'), o.meetings.map((r, i) => foundLine(r, `meeting-${i}`, `${t(`meeting.${r.kind}`)} ${r.day ? dated(r.day) : ''}`, [r.place, peopleOf(r), r.decided, r.plan_ok && t('ui.meeting.plan_ok'), r.closing_ok && t('ui.meeting.closing_ok')], sync))),
    block('businesses', t('ui.group.business'), o.businesses.map((r, i) => foundBusiness(r, i, sync))),
  ], [back, h('span', { class: 'gap' }), why, go]]
}
const tickOf = (r, name, sync, extra = {}) => bareBox({ checked: r.on, 'aria-label': t('ui.bring.include', { what: name }), onchange: (e) => { r.on = e.target.checked; sync() }, ...extra })
const whereOf = (r) => h('div', { class: 'where' }, r.spot && h('span', { class: 'sub' }, r.spot), r.around && h('span', { class: 'around' }, r.value != null && typeof r.value === 'number' ? marked(r.around, r.value, r.unit) : r.around))
function foundRow(r, i, sync) {
  const name = itemName(r.item)
  const bad = h('span', { class: 'bad', role: 'alert' })
  const input = h('input', { class: 'field num right', id: `found-${i}`, value: r.value == null ? '' : amount(r.value), 'aria-label': name, autocomplete: 'off', oninput: (e) => { const x = readNumber(e.target.value); r.bad = !!x.error; r.value = x.n ?? null; r.by = 'person'; bad.textContent = x.error ?? ''; sync() } })
  // A loss with a minus can be read both ways, so the person says which one it is.
  const sign = r.notes?.includes('sign') && h('span', { class: 'segments' }, [[1, 'sheet.profit'], [-1, 'sheet.loss']].map(([s, key]) => h('button', { type: 'button', 'aria-pressed': r.sure && Math.sign(r.value) === s, onclick: () => { r.value = s * Math.abs(r.value); r.sure = true; drawBring() } }, t(key))))
  const other = r.now != null && r.now !== r.value
  return h('div', { class: 'found-row', 'data-id': `found-${r.item}-${r.side}` }, tickOf(r, name, sync),
    h('div', { class: 'found-name' }, h('b', {}, name), h('span', { class: 'sub' }, t(`side.${r.side}`))),
    h('div', { class: 'found-value' }, other && h('span', { class: 'now num' }, t('ui.bring.now', { n: amount(r.now) }), svg('arrow', 13)), input, bad, sign, r.notes?.filter((k) => k !== 'sign' || !r.sure).map((k) => tag(t(`ui.bring.note_${k}`), 'orange'))),
    whereOf(r))
}
function foundText(r, i, sync) {
  const name = t(`text.${r.key}`)
  return h('div', { class: 'found-row', 'data-id': `found-${r.key}` }, tickOf(r, name, sync), h('div', { class: 'found-name' }, h('b', {}, name)),
    h('div', { class: 'found-value' }, r.now && r.now !== r.value && h('span', { class: 'now' }, t('ui.bring.now', { n: r.now }), svg('arrow', 13)), h('input', { class: 'field', id: `found-text-${i}`, value: r.value, maxlength: 1000, 'aria-label': name, oninput: (e) => { r.value = e.target.value } })), whereOf(r))
}
const foundLine = (r, id, name, parts, sync) => h('div', { class: 'found-row', 'data-id': `found-${id}` }, tickOf(r, name, sync), h('div', { class: 'found-name' }, h('b', {}, name)), h('div', { class: 'found-value wide' }, parts.filter(Boolean).join(' · ')), whereOf(r))
function foundBusiness(r, i, sync) {
  const live = F.tables.filter((x) => x.live && !isPair(x.type)).map((x) => x.type)
  r.type ??= live[0] ?? 'local'
  const types = [...new Set([...live, r.type])]
  return h('div', { class: 'found-row biz', 'data-id': `found-biz-${i}` }, tickOf(r, r.name, sync), h('div', { class: 'found-name' }, h('b', {}, r.name), r.why && h('span', { class: 'sub' }, r.why)),
    h('div', { class: 'found-value' }, h('span', { class: 'num' }, [r.plan != null && `${t('ui.biz.budget')} ${amount(r.plan)}`, r.done != null && `${t('ui.biz.closing')} ${amount(r.done)}`].filter(Boolean).join(' · ')),
      segments(t('ui.bring.main_or_not', { what: r.name }), [['main', t('ui.biz.main')], ['other', t('ui.biz.other')], ['none', t('ui.bring.undecided')]], r.main === true ? 'main' : r.main === false ? 'other' : 'none', (v) => { r.main = v === 'main' ? true : v === 'other' ? false : null; drawBring() }),
      types.length > 1 && select({ id: `found-type-${i}`, value: r.type, label: t('ui.biz.types'), options: types.map((x) => [x, t(`type.${x}`)]), onchange: (v) => { r.type = v } })), whereOf(r))
}
async function takeFound() {
  if (takeWhy()) return
  const box = B, clean = (list) => list.filter((x) => x.on).map(({ on, sure, bad, ...x }) => x)
  await act('take', async () => {
    const r = await call('take', { id: box.id, side: box.side, doc: box.doc.trim() || t(`side.${box.side}`), ...Object.fromEntries(FOUND.map((k) => [k, clean(box.out[k])])) })
    landed(box.out.rows.filter((x) => x.on).map((x) => x.item), r, box)
  })
}
/** Where the person sees what they put in: the comparison, or the first step after the papers of the cooperative. */
function landed(items, { n, skipped = [] }, box) {
  U.fresh = new Set(items)
  setTimeout(() => { U.fresh.clear(); for (const el of document.querySelectorAll('.fresh')) el.classList.remove('fresh') }, 5000)
  if (B === box && skipped.length) { Object.assign(B, { stage: 'skipped', skipped, out: null, text: '' }); drawBring(); return }
  box.box.close()
  openPlace(box.side === 'papers' ? 'items/1' : 'compare')
  if (U.tab === 'compare') U.filter = 'all'
  say(t('ui.bring.taken', { n }))
}
function skippedStage() {
  const again_ = (x, i) => btn(t('ui.conflict.replace'), async () => { const { id, doc, side } = B; await act(`skipped ${i}`, () => store('value.put', (ver) => ({ id, rows: [{ item: x.item, side: x.side, value: x.mine, doc: doc.trim() || t(`side.${side}`), by: 'person', ver }] }), { ver: x.ver, mine: amount(x.mine), now: (y) => amount(y.value) })); if (!B) return; B.skipped = B.skipped.filter((y) => y !== x); if (B.skipped.length) drawBring(); else B.box.close() }, 'small')
  return [[h('p', {}, t('ui.bring.skipped')), h('div', { class: 'skipped' }, B.skipped.map((x, i) => h('div', { 'data-id': `skipped-${i}` }, h('b', {}, typeof raw(`text.${x.item}`) === 'string' ? t(`text.${x.item}`) : itemName(x.item)), h('span', { class: 'num' }, t('ui.bring.now', { n: typeof x.now === 'number' ? amount(x.now) : x.now })), h('span', { class: 'num' }, t('ui.bring.mine', { n: typeof x.mine === 'number' ? amount(x.mine) : x.mine })), typeof x.mine === 'number' ? again_(x, i) : null)))],
    [h('span', { class: 'gap' }), btn(t('ui.conflict.keep'), () => { B.box.close(); goTo('compare') }, 'fill', { id: 'skipped-keep' })]]
}

// ---------- the roster ----------
async function countRoster() {
  if (!B.text.trim()) { say(t('error.nothing'), { error: true }); return byId('bring-text')?.focus() }
  const box = B, mine = ++B.turn
  B.busy = 'rules'
  drawBring()
  try {
    const r = await call('roster', { id: B.id, doc: B.doc.trim() || t('side.roster'), text: B.text, ...(B.columns && { columns: B.columns }), ...(Object.keys(B.kinds).length && { kinds: B.kinds }) })
    if (B !== box || mine !== B.turn) return
    B.roster = r
    B.seen = seenNow('roster')
    B.columns = { ...r.picked }
    B.stage = 'roster'
  } catch (e) { if (B !== box || mine !== B.turn) return; sayError(e) }
  B.busy = false
  drawBring()
}
function rosterStage() {
  const r = B.roster, notes = ['no_join', 'bad_date', 'same_name', 'out', 'merged'].filter((k) => r.notes?.[k] > 0)
  const columns = [['', t('ui.roster.no_column')], ...r.header.map((x, i) => [String(i), x || t('ui.roster.column', { n: i + 1 })])]
  return [[
    h('div', { class: 'roster-columns' }, ['kind', 'capital', 'joined', 'left', 'no'].map((k) => h('label', { for: `roster-${k}` }, h('span', { class: 'sub' }, t(`ui.roster.${k}`)), select({ id: `roster-${k}`, value: r.picked[k] == null ? '' : String(r.picked[k]), label: t(`ui.roster.${k}`), options: columns, onchange: (v) => { B.columns[k] = v === '' ? null : Number(v); countRoster() } })))),
    r.words.length > 0 && h('div', { class: 'roster-words' }, r.words.map((w, i) => h('label', { for: `word-${i}` }, h('span', {}, w.word || t('ui.empty_value'), h('span', { class: 'sub num' }, t('ui.due.people', { n: w.n }))), select({ id: `word-${i}`, value: w.as ?? '', label: w.word, cls: w.as ? '' : 'todo-field', options: [['', t('ui.pick')], ...MEMBERS.map((m) => [m, t(`item.members_${m}`)])], onchange: (v) => { B.kinds[w.word] = v || null; countRoster() } })))),
    h('div', { class: 'roster-counts' }, [...MEMBERS.map((m) => [`item.members_${m}`, r.counts[m]]), ['item.members_total', r.total], ['item.capital', r.capital]].map(([k, n]) => h('div', {}, h('span', {}, t(k)), h('b', { class: 'num' }, n == null ? t('ui.empty_value') : amount(n))))),
    notes.length > 0 && h('ul', { class: 'roster-notes sub' }, notes.map((k) => h('li', {}, t(`ui.roster.note_${k}`, { n: r.notes[k] })))),
  ], [btn(t('ui.bring.back'), () => { B.stage = 'text'; B.roster = null; B.columns = null; B.kinds = {}; drawBring() }, 'quiet', { id: 'bring-back' }), h('span', { class: 'gap' }), !r.ready && h('span', { class: 'sub' }, t('ui.roster.not_ready')), btn(t('ui.roster.take'), takeRoster, 'fill', { id: 'bring-take', disabled: !r.ready })]]
}
/** The number of every value of a source as the person sees it, 0 where there is none. */
const seenNow = (side) => new Map(Object.entries(F.items).map(([k, it]) => [k, it.sides[side]?.ver ?? 0]))
/** Puts in values of one source. For each that changed since `box.seen` the person chooses which one stays. Gives what went in. */
async function putSeen(box, rows) {
  const { id, seen } = box
  while (rows.length) {
    const r = await call('value.put', { id, rows: rows.map((x) => ({ ...x, ver: seen.get(x.item) ?? 0 })) })
    if (r.gone) { const { filing } = await call('state', { id }); for (const x of rows) if (filing?.items[x.item]?.sides[x.side]?.ver == null) seen.set(x.item, 0); continue }
    if (!r.conflict) break
    const { item, value, ver } = r.conflict, mine = rows.find((x) => x.item === item)
    const use = await choose(t('ui.conflict.title', { now: amount(value) }), [h('p', { class: 'mine' }, h('span', { class: 'sub' }, itemName(item)), h('b', {}, amount(mine.value)))], [t('ui.conflict.keep'), t('ui.conflict.replace')])
    if (use) seen.set(item, ver)
    else rows = rows.filter((x) => x !== mine)
  }
  return rows
}
async function takeRoster() {
  const box = B, r = B.roster, doc = B.doc.trim() || t('side.roster')
  const all = [...MEMBERS.map((m) => [`members_${m}`, r.counts[m]]), ['members_total', r.total], ['capital', r.capital]].filter(([k, n]) => n != null && F.items[k]?.allowed.includes('roster'))
  await act('roster.take', async () => {
    const rows = await putSeen(box, all.map(([item, value]) => ({ item, side: 'roster', value, unit: 1, doc, spot: r.day ? t('ui.roster.counted', { date: dated(r.day) }) : '', by: 'rules' })))
    landed(rows.map((x) => x.item), { n: rows.length }, box)
  })
}

// ---------- by hand ----------
function handStage() {
  const side = B.side
  const keys = F.order.flatMap((g) => g.items).filter((k) => F.items[k].allowed.includes(side))
  const why = h('span', { class: 'bad', role: 'alert' })
  B.seen = seenNow(side)
  const go = btn('', () => takeHand(why), 'fill', { id: 'bring-take' })
  const sync = () => { const n = Object.values(B.hand).filter((x) => x.trim()).length; go.disabled = !n; go.textContent = t('ui.bring.take', { n }) }
  sync()
  return [[h('p', {}, h('b', {}, t(`side.${side}`)), ' ', h('span', { class: 'sub' }, t(`ui.papers_long.${side}`))), h('div', { class: 'hand' }, keys.map((k) => { const now = F.items[k].sides[side]; return h('label', { for: `hand-${k}` }, h('span', {}, itemName(k)), h('input', { id: `hand-${k}`, class: 'field num right', value: B.hand[k] ?? '', placeholder: now ? amount(now.value) : '', autocomplete: 'off', oninput: (e) => { B.hand[k] = e.target.value; why.textContent = ''; sync() } })) }))],
    [btn(t('ui.bring.back'), () => { B.stage = B.out ? 'found' : 'text'; drawBring() }, 'quiet', { id: 'bring-back' }), h('span', { class: 'gap' }), why, go]]
}
async function takeHand(why) {
  const box = B, rows = []
  for (const [item, text] of Object.entries(B.hand)) {
    if (!text.trim()) continue
    const r = readNumber(text)
    if (r.error) { why.textContent = `${itemName(item)}: ${r.error}`; return byId(`hand-${item}`)?.focus() }
    rows.push({ item, side: box.side, value: r.n, unit: 1, doc: box.doc.trim() || t('doc.typed'), spot: '', by: 'person' })
  }
  await act('hand', async () => {
    try {
      const kept = await putSeen(box, rows)
      landed(kept.map((x) => x.item), { n: kept.length }, box)
    } catch (e) { why.textContent = errorText(e) }
  })
}
