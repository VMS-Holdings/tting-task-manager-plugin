// Reads a material and shows what was found in it before anything is saved.

const MATERIAL_TYPES = ['minutes', 'finance', 'service', 'support', 'plan']
const MATERIAL_FILES = '.txt,.md,.csv,.tsv,.xlsx,.docx,.hwpx'
const MATERIAL_MOST = 20_000
/** Fields a statement can fill, as in src/material.rs. */
const MONEY_FIELDS = ['finance.sales', 'finance.public_sales', 'finance.cogs', 'finance.goods_cogs', 'finance.sga', 'finance.staff_cost', 'finance.other_income', 'finance.other_cost', 'finance.tax', 'finance.materials', 'finance.expenses', 'finance.labor', 'profit.prev_net', 'profit.prev_reserve', 'profit.reserve', 'profit.undistributed', 'profit.dividend']
/** Where what was found goes. */
const PART_OF = { meeting: () => 'meetings', money: (i) => (i.field?.startsWith('profit.') ? 'reinvest' : 'finance'), service: () => 'services', support: () => 'support', memo: () => 'plan' }
/**
 * What is in the box. It stays when the box is closed while something is read. `out`: the answer, whose `items` the person changes.
 * `take`: for each field of money, whether the new sum goes in. `turn`: an answer to an earlier one comes too late.
 */
let MAT = null
/** Readings the server is still at, by what was asked: the same one is waited for and not begun again. */
const READS = new Map()

function openMaterials({ type } = {}) {
  if (!MAT || MAT.id !== U.id) MAT = { id: U.id, book: R, type: type ?? 'auto', text: '', name: '', out: null, take: {}, busy: false, ai: true, turn: 0, bad: '', saveBad: '', part: null, saving: false, editing: true }
  else if (type && !MAT.busy && !MAT.out) MAT.type = type
  openBox({ title: t('materials.open'), big: true, live: true, body: materialBody, foot: materialFoot, dirty: () => !!MAT && !MAT.busy && (!!MAT.out?.items.length || (!!MAT.text.trim() && MAT.text !== bookOf(MAT).sample_minutes)),
    onclose: () => { if (MAT?.busy) say(t('mat.behind'), { act: [t('mat.back'), () => openMaterials()] }); else MAT = null } })
}
const materialOpen = () => !!BOX && BOX.body === materialBody
const drawMaterial = () => { if (materialOpen()) redrawBox() }

// ---------- reading ----------
async function readMaterial(ai) {
  const my = MAT
  if (my.busy || !my.text.trim()) return
  const turn = ++my.turn
  Object.assign(my, { busy: true, ai, bad: '', saveBad: '', out: null, take: {}, editing: false })
  drawMaterial()
  const args = { id: my.id, text: my.text, type: my.type, ai }
  const key = JSON.stringify(args)
  if (!READS.has(key)) READS.set(key, call('material.read', args).finally(() => READS.delete(key)))
  try {
    const out = await READS.get(key)
    if (MAT !== my || turn !== my.turn) return
    out.items.forEach((i, n) => { i.n = n })
    Object.assign(my, { out, busy: false })
    for (const f of moneyFields(out.items)) my.take[f] = takesFirst(out.items, f)
  } catch (e) {
    if (MAT !== my || turn !== my.turn) return
    Object.assign(my, { busy: false, bad: errorText(e), editing: true })
  }
  if (materialOpen()) { redrawBox(); (byId('box').querySelector('.found input') ?? byId('m-text') ?? byId('m-read'))?.focus({ preventScroll: true }) } else if (U.id === my.id) say(t(my.out ? 'mat.ready' : 'mat.not_ready'), { act: [t('mat.back'), () => openMaterials()] })
}
function stopReading() {
  MAT.turn++
  Object.assign(MAT, { busy: false, editing: true })
  redrawBox()
  byId('m-read')?.focus()
}
async function takeMaterial(file) {
  const my = MAT
  if (!file) return
  if (my.text.trim() && my.text !== bookOf(my).sample_minutes && !my.name && !(await confirmAsk(t('mat.instead.title'), t('mat.instead.body'), t('mat.instead.go'), true))) return
  const turn = ++my.turn
  Object.assign(my, { part: file.name, bad: '', busy: false })
  drawMaterial()
  try {
    const { token } = await sendFile(file)
    const { name, text } = await call('upload.text', { token })
    if (MAT !== my || turn !== my.turn) return
    Object.assign(my, { name, text, out: null, editing: true })
  } catch (e) { if (turn === my.turn) my.bad = errorText(e) }
  if (turn === my.turn) my.part = null
  drawMaterial()
}

// ---------- the box ----------
const materialBody = () => (MAT ? [h('div', { class: 'pair mat' }, h('div', { class: 'mat-from' }, materialFrom()), h('div', { class: 'mat-found', id: 'm-found' }, materialFound()))] : [])
function materialFrom() {
  const m = MAT
  const { sample_minutes: sample } = bookOf(m)
  const type = selectOf(['auto', ...MATERIAL_TYPES].map((k) => [k, t(`mat.type.${k}`)]), m.type, (v) => {
    m.type = v
    // Another kind is read again, the same way as before.
    if (m.out || m.busy) { m.busy = false; readMaterial(m.ai) } else redrawBox()
  }, { id: 'm-type', 'aria-label': t('mat.kind') })
  const long = [...m.text].length
  const read = m.busy || !m.text.trim() || long > MATERIAL_MOST || !!m.part
  return dropOn(h('div', { class: 'stack' },
    h('div', { class: 'row wrap' }, h('span', { class: 'kind' }, type), fileButton('m-file', t('mat.file'), MATERIAL_FILES, takeMaterial, { id: 'm-pick' }), sample && !m.text && btn(t('mat.sample'), () => { Object.assign(m, { text: sample, name: '', bad: '', editing: true }); redrawBox(); byId('m-read').focus() }, 'edge', { id: 'm-sample' })),
    m.part ? h('div', { class: 'wait' }, spin(), h('p', { role: 'status' }, t('roster.reading', { name: m.part })))
      : m.editing ? h('textarea', { id: 'm-text', rows: 12, 'aria-label': t('mat.text'), placeholder: t('mat.paste'), value: m.text, oninput: (e) => { m.text = e.target.value; if (!m.text) m.name = ''; tellLength() } })
        : h('div', { class: 'source', id: 'm-source', tabindex: '0', 'aria-label': t('mat.text') }, markedText()),
    h('p', { class: 'wrong', id: 'm-long', role: 'alert' }, m.bad || (long > MATERIAL_MOST ? t('mat.long', { n: long }) : '')),
    h('p', { class: 'hint' }, t('mat.sent')),
    h('div', { class: 'row wrap' }, btn([icon('spark'), m.out ? t('mat.again') : t('mat.read')], () => readMaterial(true), m.out ? 'edge' : 'go', { id: 'm-read', disabled: read }), btn(t('mat.rules'), () => readMaterial(false), 'quiet', { id: 'm-rules', disabled: read }),
      !m.editing && !m.busy && btn(t('mat.edit'), () => { m.editing = true; redrawBox(); byId('m-text').focus() }, 'quiet', { id: 'm-edit' }))), (files) => takeMaterial(files[0]))
}
/** While the person types, only what depends on the length changes. */
function tellLength() {
  const long = [...MAT.text].length
  MAT.bad = ''
  byId('m-long').textContent = long > MATERIAL_MOST ? t('mat.long', { n: long }) : ''
  for (const id of ['m-read', 'm-rules']) byId(id).disabled = !MAT.text.trim() || long > MATERIAL_MOST
  if (byId('m-sample')) byId('m-sample').hidden = !!MAT.text
}
/** The text that was read, with the words each line came from. Two lines may share some of them. */
function markedText() {
  const text = MAT.out?.text ?? MAT.text
  const spans = (MAT.out?.items ?? []).map((i) => { const at = i.quote ? text.indexOf(i.quote) : -1; return at < 0 ? null : [at, at + i.quote.length, i.n] }).filter(Boolean)
  const cuts = [...new Set([0, text.length, ...spans.flatMap(([a, z]) => [a, z])])].sort((a, b) => a - b)
  return cuts.slice(1).map((z, k) => { const a = cuts[k]; const of = spans.filter(([x, y]) => x <= a && z <= y).map((s) => s[2]); const words = text.slice(a, z); return of.length ? h('mark', { 'data-of': ` ${of.join(' ')} ` }, words) : words })
}
/** Shows in the source where a line comes from. */
function lightUp(n) {
  const source = byId('m-source')
  if (!source) return
  let first = null
  for (const m of source.querySelectorAll('mark')) { const on = n != null && m.dataset.of.includes(` ${n} `); m.classList.toggle('on', on); if (on) first ??= m }
  if (first) source.scrollTop = Math.max(0, first.offsetTop - source.offsetTop - 40)
}
const lit = (n) => ({ onpointerenter: () => lightUp(n), onfocusin: () => lightUp(n), 'data-id': `i${n}` })

function materialFound() {
  const m = MAT
  if (m.busy) return h('div', { class: 'wait' }, spin(), h('p', { role: 'status' }, t(`mat.wait.${m.type}`)), btn(t('mat.stop'), stopReading, '', { id: 'm-stop' }), h('p', { class: 'hint' }, t('mat.wait_note')))
  if (!m.out) return [h('div', { class: 'mat-first' }, h('h3', {}, t('mat.goes')), h('dl', {}, MATERIAL_TYPES.map((k) => [h('dt', {}, t(`mat.type.${k}`)), h('dd', {}, t(`mat.to.${k}`))]))), materialList()]
  const { out } = m
  const groups = new Map()
  for (const i of out.items) { const part = PART_OF[i.what](i); groups.set(part, [...(groups.get(part) ?? []), i]) }
  const by = h('span', { class: 'hint' }, t(out.by === 'model' ? 'mat.by_model' : 'mat.by_rules'))
  return [
    out.why && h('div', { class: 'note', role: 'status' }, h('span', {}, t(`mat.why_${out.why}`))),
    m.type === 'auto' && h('p', { class: 'hint read-as' }, t('mat.read_as', { type: t(`mat.type.${out.type}`) })),
    !out.items.length && h('div', { class: 'none' }, t('mat.nothing')),
    [...groups].map(([part, items], n) => h('section', { class: 'found-part' }, h('div', { class: 'row' }, h('h3', {}, t(`sections.${part}`)), h('span', { class: 'gap' }), n === 0 && by), items[0].what === 'money' ? moneyFound(items) : items.map((i) => FOUND[i.what](i)))),
    out.items.length > 0 && out.type === 'support' && btn([icon('plus'), t('mat.add_line')], () => addFound({ what: 'support', data: { kind: null, what: '', amount: null }, both: false, partner: null }), 'quiet'),
    out.type === 'service' && btn([icon('plus'), t('mat.add_line')], () => addFound({ what: 'service', data: { name: '', types: [], from: null, to: null, by: 'times', times: null, value: null, excluded: null, confirmed: false, targets: [] } }), 'quiet'),
  ]
}
function addFound(item) {
  MAT.out.items.push({ quote: '', flags: [], on: true, there: false, ...item, n: MAT.out.items.length })
  redrawBox()
}
function materialList() {
  const { materials } = bookOf(MAT)
  if (!materials.length) return null
  return h('div', { class: 'mat-list' }, h('h3', {}, t('mat.had')), h('ul', {}, materials.map((x) => h('li', { class: 'row', 'data-id': `x${x.id}` }, h('div', { class: 'cut' }, h('b', {}, x.name), h('div', { class: 'hint' }, [t(`mat.type.${x.type}`), dayText(new Date(x.at).toLocaleDateString('sv')), t('mat.used', { n: x.used })].join(' · '))), h('span', { class: 'gap' }), icoBtn('trash', `${x.name} ${t('mat.delete')}`, async () => {
    if (await confirmAsk(t('mat.gone.title'), t('mat.gone.body', { name: x.name }), t('mat.delete'), true)) change(() => call('material.delete', { material: x.id })).catch(() => {})
  })))))
}

// ---------- one line that was found ----------
/** Why a person should look at it. An open role goes away when it is chosen. */
const flagsOf = (i) => (i.what === 'meeting' ? [...i.flags.filter((f) => f !== 'role'), ...(i.people.some((p) => p.role === 'ask') ? ['role'] : [])] : i.what === 'support' ? i.flags.filter((f) => f !== 'field' || !i.data.kind) : i.flags)
const flagLine = (i) => { const all = flagsOf(i); return all.length > 0 && h('p', { class: 'look-at' }, state('look'), h('span', {}, all.map((f) => t(`mat.flag.${f}`)).join(' · '))) }
function foundLine(i, name, head, ...rest) {
  return h('div', { class: `found${i.on ? '' : ' away'}`, ...lit(i.n) },
    h('div', { class: 'row wrap' }, h('input', { type: 'checkbox', class: 'take', checked: i.on, 'aria-label': t('mat.take', { name }), onchange: (e) => { i.on = e.target.checked; redrawBox() } }), head, i.there && pill(t('mat.there'))),
    flagLine(i), rest, i.quote && h('p', { class: 'quote' }, i.quote))
}
/** What the lines and their parts are called in `data-hold`: their places change when one is dropped. */
const NAMES = new WeakMap()
let named = 0
const nameOf = (of) => NAMES.get(of) ?? (NAMES.set(of, ++named), named)
/** What is there already in the report the box was opened in. */
const had = (field) => bookOf(MAT).fields[field]?.v ?? null
/** A field of a line: what is chosen shows at once. */
const foundField = (kind, of, key, name, { redraw = false, then, ...attrs } = {}) => inputFor(kind, of[key], (v) => { of[key] = v; then?.(v); if (redraw) redrawBox(); else drawFoot() }, { hold: `box/${nameOf(of)}/${key}`, 'aria-label': name, title: name, ...attrs })
const drawFoot = () => { MAT.saveBad = ''; byId('box').querySelector('footer').replaceChildren(...materialFoot().filter(Boolean)) }

const FOUND = {
  meeting(i) {
    const roles = codeList('role')
    const person = (p, n) => h('tr', {}, h('td', {}, foundField('text', p, 'name', label('meeting.person'), { placeholder: t('mat.no_name') })),
      h('td', { class: 'role' }, foundField('code:role', p, 'role', `${p.name || t('mat.no_name')} ${label('meeting.role')}`, { options: roles, redraw: true, then: (v) => { p.role = v ?? 'ask'; p.why = '' } })), h('td', { class: 'pad hint why' }, p.why && t(`mat.role.${p.why}`)),
      h('td', { class: 'end' }, icoBtn('x', `${p.name} ${t('mat.drop')}`, () => { i.people.splice(n, 1); redrawBox() })))
    return foundLine(i, t('mat.a_meeting'), [h('span', { class: 'w-date' }, foundField('date', i, 'date', label('meeting.date'), { redraw: true, then: () => { i.flags = i.flags.filter((f) => f !== 'year' && f !== 'number') } })), h('span', { class: 'w-body' }, foundField('code:body', i.body, 'kind', label('meeting.body'), { redraw: true, then: (v) => { i.body.kind = v ?? 'board' } })), i.body.kind === 'other' && h('span', { class: 'w-name' }, foundField('text', i.body, 'name', label('body.name'), { placeholder: label('body.name') }))],
      h('table', { class: 'edit attend' }, h('tbody', {}, i.people.map(person))), h('div', { class: 'row' }, btn([icon('plus'), t('mat.add_person')], () => { i.people.push({ name: '', role: 'ask', why: '' }); redrawBox() }, 'quiet'), h('span', { class: 'gap' }), h('span', { class: 'hint' }, t('mat.counted', { n: i.people.filter((p) => !['skip', 'ask'].includes(p.role)).length }))))
  },
  service(i) {
    const d = i.data
    const line = (x, n) => {
      const sum = x.n != null && d.times != null ? x.n * d.times : null
      return h('tr', {}, h('td', {}, foundField('code:group', x, 'who', label('service.who'), { redraw: true }), x.who === 'else' && foundField('text', x, 'text', label('service.text'), { placeholder: label('service.text') })), h('td', { class: 'w-n' }, foundField('int', x, 'n', label('service.n'), { redraw: true })),
        h('td', { class: 'pad hint num' }, sum != null && d.by !== 'people' && t('mat.product', { n: x.n, times: d.times, unit: t(`mat.unit.${d.by}`), sum })), h('td', { class: 'end' }, icoBtn('x', `${code('group', x.who)} ${t('mat.drop')}`, () => { d.targets.splice(n, 1); redrawBox() })))
    }
    return foundLine(i, d.name || t('mat.a_service'), h('span', { class: 'w-grow' }, foundField('text', d, 'name', label('service.name'), { placeholder: label('service.name') })),
      h('div', { class: 'kinds', role: 'group', 'aria-label': label('service.types') }, codeList('service_type').map(([k, name]) => h('button', { type: 'button', class: 'chip', 'aria-pressed': d.types.includes(k), onclick: () => { d.types = d.types.includes(k) ? d.types.filter((x) => x !== k) : [...d.types, k]; redrawBox() } }, name))),
      h('div', { class: 'row wrap' }, h('span', { class: 'w-date' }, foundField('date', d, 'from', label('service.from'))), '–', h('span', { class: 'w-date' }, foundField('date', d, 'to', label('service.to'))), h('span', { class: 'w-body' }, foundField('code:by', d, 'by', label('service.by'), { redraw: true, then: (v) => { d.by = v ?? 'times'; if (d.by === 'people') d.times = 1 } })), d.by !== 'people' && h('span', { class: 'w-n' }, foundField('int', d, 'times', label('service.times'), { redraw: true, placeholder: label('service.times') }))),
      h('table', { class: 'edit attend' }, h('tbody', {}, d.targets.map(line))), btn([icon('plus'), t('mat.add_target')], () => { d.targets.push({ who: 'none', text: null, n: null, local: null }); redrawBox() }, 'quiet'))
  },
  support(i) {
    const d = i.data
    const both = (on) => { i.both = on; if (on) i.partner ??= { kind: 'company', name: d.what, col: 'finance' }; redrawBox() }
    const cols = ['finance', 'buying', 'outsourcing', 'management', 'other1', 'other2'].map((k) => [k, label(`partner.${k}`)])
    return foundLine(i, d.what || t('mat.a_support'), [h('span', { class: 'w-kind' }, foundField('code:support', d, 'kind', label('support.kind'), { redraw: true, then: (v) => { if (v) i.on = true } })), h('span', { class: 'w-grow' }, foundField('text', d, 'what', label('support.what'), { placeholder: label('support.what') })), h('span', { class: 'w-money' }, foundField('money', d, 'amount', label('support.amount')))],
      h('div', { class: 'row wrap' }, h('label', { class: 'tick' }, h('input', { type: 'checkbox', checked: i.both, onchange: (e) => both(e.target.checked) }), t('mat.both')),
        i.both && [h('span', { class: 'w-kind' }, foundField('code:partner', i.partner, 'kind', label('partner.kind'), { then: (v) => { i.partner.kind = v ?? 'company' } })), h('span', { class: 'w-grow' }, foundField('text', i.partner, 'name', label('partner.name'))), h('span', { class: 'w-kind' }, foundField('code', i.partner, 'col', t('mat.col'), { options: cols, then: (v) => { i.partner.col = v ?? 'finance' } }))]))
  },
  memo: (i) => foundLine(i, t('mat.a_memo'), h('span', { class: 'w-grow' }, foundField('long', i, 'text', t('mat.a_memo'), { rows: 2 }))),
}

// ---------- accounts ----------
const moneyFields = (items) => [...new Set(items.filter((i) => i.what === 'money' && i.field).map((i) => i.field))]
const sumOf = (rows) => { const put = rows.filter((i) => i.put); return put.length && put.every((i) => i.amount != null) ? put.reduce((s, i) => s + i.amount, 0) : null }
/** What is there already is not replaced before the person says so. */
function takesFirst(items, field) {
  const rows = items.filter((i) => i.field === field)
  return sumOf(rows) != null && had(field) == null && rows.filter((i) => i.put).every((i) => i.on)
}
/** An account in one field, put in or left out. The sum is made of what is put in. */
function moneyFound(items) {
  const row = (i) => h('tr', { ...lit(i.n), class: i.put ? '' : 'left' }, h('td', { class: 'pad' }, h('input', { type: 'checkbox', checked: i.put, disabled: !i.field, 'aria-label': t('mat.put', { name: i.account }), onchange: (e) => { i.put = e.target.checked; redrawBox() } })),
    h('td', { class: 'pad' }, i.account, (i.why || i.flags.some((f) => f !== 'field')) && h('div', { class: 'hint' }, [i.why && !i.put && t(`mat.why.${i.why}`), ...i.flags.filter((f) => f !== 'field').map((f) => t(`mat.flag.${f}`))].filter(Boolean).join(' · '))),
    h('td', { class: 'w-money' }, foundField('money', i, 'amount', `${i.account} ${label('support.amount')}`, { redraw: true })),
    h('td', { class: 'w-field' }, foundField('code', i, 'field', `${i.account} ${t('mat.col')}`, { options: MONEY_FIELDS.map((f) => [f, label(f)]), redraw: true, then: (f) => { i.why = ''; i.put = !!f; if (f) MAT.take[f] = MAT.take[f] || had(f) == null } })))
  const heads = () => h('thead', { class: 'sr' }, h('tr', {}, h('th', {}, t('mat.put_in')), h('th', {}, t('mat.account')), h('th', {}, label('support.amount')), h('th', {}, t('mat.col'))))
  const block = (f) => {
    const rows = items.filter((i) => i.field === f)
    const [now, sum] = [had(f), sumOf(rows)]
    const take = !!MAT.take[f] && sum != null && sum !== now
    const choose = (on) => () => { MAT.take[f] = on; redrawBox() }
    const side = (on, name, n) => h('button', { type: 'button', class: 'side-value', 'aria-pressed': take === on, onclick: choose(on) }, h('span', { class: 'hint' }, name), ' ', h('b', { class: 'num' }, n == null ? t('empty') : won(n)))
    return h('div', { class: `found money-found${take ? '' : ' away'}`, 'data-id': `f${f}`, 'data-key': f },
      h('div', { class: 'row wrap' }, now == null ? h('label', { class: 'tick' }, h('input', { type: 'checkbox', class: 'take', checked: take, disabled: sum == null, onchange: (e) => choose(e.target.checked)() }), h('b', {}, label(f))) : h('b', {}, label(f)), h('span', { class: 'gap' }),
        now == null ? h('b', { class: 'num' }, sum == null ? NONE : won(sum)) : sum === now ? h('span', { class: 'hint' }, t('mat.same', { n: won(now) })) : h('div', { class: 'sides' }, side(false, t('mat.now'), now), sum != null && side(true, t('mat.new'), sum))),
      h('table', { class: 'edit accounts' }, heads(), h('tbody', {}, rows.map(row))))
  }
  const open = items.filter((i) => !i.field)
  const old = moneyFields(items).filter((f) => { const s = sumOf(items.filter((i) => i.field === f)); return had(f) != null && s != null && s !== had(f) })
  return [old.length > 1 && h('div', { class: 'row wrap note' }, h('span', {}, t('mat.differ', { n: old.length })), btn(t('mat.all_new'), () => { old.forEach((f) => { MAT.take[f] = true }); redrawBox() })),
    moneyFields(items).map(block), open.length > 0 && h('div', { class: 'found' }, h('p', { class: 'look-at' }, state('look'), h('span', {}, t('mat.flag.field'))), h('table', { class: 'edit accounts' }, heads(), h('tbody', {}, open.map(row))))]
}

// ---------- saving ----------
/** A service that nothing was written in yet. */
const isBare = (i) => i.what === 'service' && !i.data.name && !i.data.targets.length
/** What goes to the server: chosen lines, and every account of the fields that are taken, so that the left ones are noted. */
function chosen() {
  const items = MAT?.out?.items ?? []
  const takes = moneyFields(items).filter((f) => { const s = sumOf(items.filter((i) => i.field === f)); return MAT.take[f] && s != null && s !== had(f) })
  const list = items.filter((i) => (i.what === 'money' ? takes.includes(i.field) : i.on && !isBare(i)))
  return { list, n: list.filter((i) => i.what !== 'money').length + takes.length }
}
function materialFoot() {
  if (!MAT) return []
  const { list, n } = chosen()
  const part = list[0] && PART_OF[list[0].what](list[0])
  return [MAT.saveBad ? h('span', { class: 'wrong', role: 'alert' }, MAT.saveBad) : h('span', { class: 'hint' }, part ? t('mat.goes_to', { part: t(`sections.${part}`) }) : ''), h('span', { class: 'gap' }), btn([MAT.saving && spin(), n ? t('mat.save', { n }) : t('list.save')], saveMaterial, 'go', { id: 'm-save', disabled: !n || MAT.busy || MAT.saving })]
}
async function saveMaterial() {
  const my = MAT
  // What was typed last and cannot be read must not be saved as what was read first.
  const wrong = byId('box').querySelector('.found:not(.away) [aria-invalid="true"]')
  if (wrong) { wrong.scrollIntoView({ block: 'nearest' }); return wrong.focus() }
  const { list, n } = chosen()
  Object.assign(my, { saving: true, saveBad: '' })
  redrawBox()
  try {
    const items = list.map(({ n: _, ...i }) => i)
    const { section: part, token } = await change(() => call('material.save', { id: my.id, name: my.name, type: my.out.type, text: my.out.text, items }), { quiet: true, id: my.id })
    closeBox(true)
    MAT = null
    await queue
    if (U.id === my.id) await goTo(TAB_OF[part] ?? 'report', { section: part })
    const told = t('mat.saved', { part: t(`sections.${part}`), n })
    if (token) undoable(told, token); else say(told)
  } catch (e) {
    Object.assign(my, { saving: false, saveBad: errorText(e) })
    if (MAT === my) drawMaterial(); else sayError(e)
  }
}
