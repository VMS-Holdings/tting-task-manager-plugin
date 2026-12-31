// The fourth step: what the cooperative planned and did, and the share of its main business against the 40% of the law.
const TYPES = ['local', 'service', 'jobs', 'entrusted', 'benefit']
const BASES = { local: ['cost', 'people', 'hours', 'times'], benefit: ['cost', 'people', 'hours', 'times'], service: ['people', 'hours', 'times'], jobs: ['wages', 'heads'], entrusted: ['cost'] }
const isPair = (type) => type === 'service' || type === 'jobs'

function stepFour() {
  const social = F.kind === 'social'
  const texts = !social && [longText('plan'), longText('result')]
  const records = !isGeneral() && [
    recordRow('community', 1000, Infinity, 2), recordRow('oversight', 1000, Infinity, 2),
  ]
  if (records && !F.locked) records[0].value = recordTable('community', 1000, Infinity, 2, btn([svg('spark', 15), t('ui.draft.write')], () => openDraft('community'), 'small', { id: 'draft-community' }))
  const microloan = F.texts.microloan?.value ?? ''
  return [
    (texts || records) && form([...(texts || []), ...(records || [])]),
    social && [
      h('div', { class: 'words kinds', role: 'group', 'aria-label': t('ui.biz.types') }, TYPES.map((type) => { const table = F.tables.find((x) => x.type === type); return check(`type-${type}`, t(`type.${type}`), table?.live ?? false, (on) => act(`type ${type}`, () => store('table.set', (ver) => ({ id: F.id, type, on, ver }), { ver: table?.ver ?? 0, now: () => t(`type.${type}`) })), { disabled: F.locked }) })),
      F.tables.filter((x) => x.live).map(businessTable),
      F.ratio?.many && h('p', { class: `strip ${F.ratio.done.ok === false ? 'warn' : ''}` }, svg(F.ratio.done.ok ? 'check' : 'ask', 16), h('span', {}, t('ui.biz.many', { plan: ratioWord(F.ratio.plan), done: ratioWord(F.ratio.done) }))),
      form([
        textRow('unmet', { area: 3, max: 3000, count: true, needed: F.unmet_needed, says: F.unmet_needed ? t(F.ratio?.done.none ? 'ui.biz.unmet_none' : 'ui.biz.unmet_needed') : F.ratio?.done.ok ? t('ui.biz.unmet_free') : null }),
        { key: 'microloan', label: t('text.microloan'), need: true, long: true, fixed: isFixed('text.microloan'), value: h('div', { class: 'fv-line' }, F.locked ? h('span', { class: 'fixed-text' }, microloan ? t(`text.${microloan}`) : t('ui.empty_value')) : select({ id: 't-microloan', value: microloan, label: t('text.microloan'), cls: 'short', options: [['', t('ui.pick')], ['yes', t('text.yes')], ['no', t('text.no')]], onchange: (v) => setText('microloan', v) }), microloan && copyBtn(t(`text.${microloan}`), t('text.microloan'))) },
      ]),
    ],
  ]
}
function longText(key) {
  const row = textRow(key, { area: 5, max: 5000, count: true, needed: true })
  if (!F.locked) row.value.push(btn([svg('spark', 15), t('ui.draft.write')], () => openDraft(key), 'small', { id: `draft-${key}` }))
  return row
}
const ratioWord = (r) => t(r.none ? 'ui.biz.none' : r.ok == null ? 'ui.biz.unknown' : r.ok ? 'ui.biz.met' : 'ui.biz.unmet')

// ---------- a table of one type ----------
function businessTable(table) {
  const { type, money, rows } = table, pair = isPair(type)
  const side = U.side[type] ?? 'result'
  const total = (part, sum) => h('span', { class: 'num bt-num' }, table[part][sum] == null ? '' : amount(table[part][sum]))
  const line = (cls, name, sum) => h('div', { class: `bt-line ${cls}` }, h('span', { class: 'bt-name' }, name), total('plan', sum), total('done', sum))
  const names = (main) => t(main ? 'ui.biz.main' : 'ui.biz.other')
  const add = (main) => !F.locked && btn([svg('plus', 14), t('ui.add')], () => act(`biz ${type} ${main}`, async () => { const { id } = await call('business.put', { id: F.id, row: { type, main, name: '' } }); U.focus = `biz-${id}-name` }), 'small', { id: `biz-add-${type}-${main ? 'main' : 'other'}` })
  const part = (main) => pair ? rows.filter((r) => r.main === main).map((r) => businessLine(table, r, side)) : [
    line('sub-total', [h('b', {}, names(main)), h('span', { class: 'sub' }, t('ui.biz.subtotal')), add(main)], main ? 'main' : 'other'),
    rows.filter((r) => r.main === main).map((r) => businessLine(table, r, side))]
  const rebase = async (basis) => {
    const filled = rows.filter((r) => ['plan', 'done'].some((p) => Object.values(F.items[`biz.${r.id}.${p}`]?.sides ?? {}).some((x) => x.ver != null))).length
    if (filled && !await confirmAsk(t('ui.biz.rebase_ask', { name: t(`type.${type}`) }), t('ui.biz.rebase_body', { n: filled }), t('ui.biz.rebase'), true)) return redraw()
    return act(`basis ${type}`, () => store('table.set', (ver) => ({ id: F.id, type, basis, ver }), { ver: table.ver, now: (x) => (x.basis ? t(`basis.${x.basis}`) : '') }))
  }
  return h('section', { class: 'bt', id: `table-${type}` },
    h('div', { class: 'bt-side' }, h('h2', {}, t(`type.${type}`)), F.fixed.includes(`biz.${type}`) && tag(t('ui.fixed')),
      F.locked || BASES[type].length === 1 ? h('span', { class: 'sub' }, t(`basis.${table.basis}`)) : select({ id: `basis-${type}`, value: table.basis, label: t('ui.biz.basis'), options: BASES[type].map((b) => [b, t(`basis.${b}`)]), onchange: rebase }),
      !F.locked && h('div', { class: 'bt-edit' }, h('span', { class: 'sub' }, t('ui.items.edit_side')), segments(t('ui.items.edit_side'), ['approved', 'result'].map((s) => [s, t(`side.${s}`)]), side, (s) => { U.side[type] = s; redraw() }))),
    h('div', { class: 'bt-main' },
      h('div', { class: 'bt-line bt-head' }, h('span', { class: 'bt-name' }, t('ui.biz.what')), h('span', { class: 'bt-num' }, t(money ? 'ui.biz.budget' : 'ui.biz.plan')), h('span', { class: 'bt-num' }, t(money ? 'ui.biz.closing' : 'ui.biz.done'))),
      line('total', h('b', {}, t('ui.biz.total')), 'total'), part(true), part(false),
      h('div', { class: 'bt-line ratio' }, h('span', { class: 'bt-name' }, h('b', {}, t('ui.biz.ratio'))), ratioBar(table.plan, 'plan', table), ratioBar(table.done, 'done', table))))
}
function businessLine(table, row, side) {
  const cell = (part) => {
    const key = `biz.${row.id}.${part}`, it = F.items[key]
    if (!it) return h('span', {})
    const at = it.allowed.includes(side) ? side : 'result', x = it.sides[at]
    return h('div', { class: 'bt-cell' }, h('div', { class: 'fv-line' }, F.locked ? h('span', { class: 'num bt-num' }, it.use == null ? '' : amount(it.use)) : valueField(key, at), it.use != null && copyBtn(String(it.use), itemName(key))),
      isUndecided(it) ? btn([svg('diff', 14), t('ui.items.to_decide')], () => goTo(`compare/${key}`), 'link orange') : x && it.use != null && x.value !== it.use ? h('span', { class: 'sub num' }, t('ui.biz.uses', { n: amount(it.use) })) : null)
  }
  const pair = isPair(table.type), name = bizName(row, table.type)
  return h('div', { class: 'bt-line', 'data-id': `biz-${row.id}` },
    h('div', { class: 'bt-name' }, pair || F.locked ? h('span', {}, name) : [field({ id: `biz-${row.id}-name`, label: t('ui.biz.name'), ph: t('ui.biz.name'), value: row.name, ver: row.ver, max: 100, save: (v, ver) => store('business.put', (n, anew) => ({ id: F.id, row: { id: anew ? null : row.id, type: table.type, main: row.main, name: v, ver: n } }), { ver, mine: v, now: (x) => x.name ?? '' }) }), icoBtn('trash', t('ui.delete_what', { what: name }), () => removeRow('business', row.id, name))]),
    cell('plan'), cell('done'))
}
/** The share, cut after its first decimal, with a mark where 40% is. */
function ratioBar(sum, part, table) {
  if (sum.blank.length) return h('div', { class: 'ratio-cell' }, h('span', { class: 'sub' }, t('ui.biz.blank', { what: sum.blank.map((id) => { const r = table.rows.find((x) => x.id === id); return r ? bizName(r, table.type) : t('item.unnamed') }).slice(0, 2).join(', ') })))
  if (sum.total === 0 || sum.tenths == null) return h('div', { class: 'ratio-cell' }, h('b', {}, t('ui.biz.none')), part === 'done' && h('span', { class: 'sub' }, t('ui.biz.none_says')))
  const shown = new Intl.NumberFormat(lang, { minimumFractionDigits: 1, maximumFractionDigits: 1 }).format(sum.tenths / 10)
  // With several types the shares are added up, and one alone does not have to reach it.
  const alone = !F.ratio?.many
  return h('div', { class: `ratio-cell ${alone && sum.ok === false ? 'unmet' : 'met'}` },
    h('div', { class: 'ratio-line' }, svg(sum.ok || !alone ? 'check' : 'diff', 15), h('b', { class: 'num' }, `${shown}%`), alone && h('span', { class: 'sub' }, sum.ok ? t('ui.biz.met') : t(part === 'plan' ? 'ui.biz.law' : 'ui.biz.why'))),
    h('div', { class: 'ratio-bar', 'aria-hidden': 'true' }, h('i', { style: `width:${Math.min(100, sum.tenths / 10)}%` }), h('u', {}, h('span', {}, '40%'))))
}

// ---------- a draft ----------
/** Writes the summary from what the person pastes in. What is already there stays beside it until the draft is taken. */
function openDraft(what) {
  const d = { text: '', out: null, busy: false, turn: 0, records: [] }
  const isRecords = what === 'community', name = isRecords ? t('record.community') : t(`text.${what}`)
  const id = F.id, before = F.texts[what] ?? null
  const m = modal('draft', { title: t('ui.draft.title', { what: name }), wide: true, guard: () => !d.out || confirmAsk(t('ui.bring.leave_ask'), t('ui.draft.leave_body'), t('ui.bring.leave'), true) })
  const oddLeft = () => (d.out?.odd ?? []).filter((s) => (isRecords ? d.records.some((r) => r.on && r.body.includes(s)) : d.out.text.includes(s)))
  const write = async () => {
    if (!d.text.trim()) return byId('draft-text')?.focus()
    const mine = ++d.turn
    d.busy = true
    draw()
    try {
      const r = await call('draft', { id, what, text: d.text })
      if (mine !== d.turn) return
      if (r.by !== 'ai') say(t('ui.draft.none'), { ms: 7000 })
      else { d.out = r; d.records = r.records.map((x) => ({ ...x, on: true })) }
    } catch (e) { if (mine !== d.turn) return; sayError(e) }
    d.busy = false
    draw()
  }
  const take = async () => {
    if (oddLeft().length) return
    await act('draft.take', async () => {
      if (isRecords) for (const { day, body } of d.records.filter((r) => r.on)) await call('record.put', { id, row: { kind: 'community', day, body } })
      else await store('text.put', (ver) => ({ id, key: what, value: d.out.text, doc: before?.doc ?? '', spot: before?.spot ?? '', ver }), { ver: before?.ver ?? 0, mine: `${d.out.text.slice(0, 80)}…`, now: (x) => `${x.value.slice(0, 80)}…` })
      m.close()
    })
  }
  const says = h('div', { class: 'odd-box' })
  const go = btn(t('ui.draft.take'), take, 'fill', { id: 'draft-take' })
  const sync = () => {
    const left = oddLeft()
    go.disabled = left.length > 0 || !d.out || (isRecords && !d.records.some((r) => r.on))
    says.replaceChildren(...(left.length ? [h('p', { class: 'sub' }, t('ui.odd_left')), h('ul', { class: 'odd' }, left.map((s) => h('li', {}, tag(t('ui.odd'), 'orange'), h('span', {}, s))))] : []))
  }
  const draw = () => {
    const text = h('textarea', { id: 'draft-text', class: 'field', rows: d.out ? 4 : 9, maxlength: 200000, readOnly: d.busy, placeholder: t('ui.draft.paste'), 'aria-label': t('ui.draft.paste'), oninput: (e) => { d.text = e.target.value } })
    text.value = d.text
    const out = d.out && !isRecords && h('textarea', { id: 'draft-out', class: 'field', rows: 11, maxlength: 5000, 'aria-label': t('ui.draft.new'), oninput: (e) => { d.out.text = e.target.value; sync() } })
    if (out) out.value = d.out.text
    m.body.replaceChildren(...[text, d.out && d.out.missing?.length > 0 && what !== 'community' && h('p', { class: 'note warn' }, svg('ask', 15), h('span', {}, t('ui.draft.missing', { what: d.out.missing.map((x) => t(`ui.draft.${x}`)).join(', ') }))),
      out && h('div', { class: 'two-texts' }, before?.value && h('div', {}, h('h3', {}, t('ui.draft.now')), h('p', { class: 'old-text' }, before.value)), h('div', {}, h('h3', {}, t('ui.draft.new')), out)),
      d.out && isRecords && (d.records.length ? h('div', { class: 'draft-records' }, d.records.map((r, i) => h('div', {}, bareBox({ checked: r.on, 'aria-label': t('ui.bring.include', { what: r.body.slice(0, 30) }), onchange: (e) => { r.on = e.target.checked; sync() } }), h('input', { type: 'date', class: 'field', id: `draft-day-${i}`, value: r.day, 'aria-label': t('ui.meeting.day'), oninput: (e) => { r.day = e.target.value } }), h('input', { class: 'field', id: `draft-body-${i}`, value: r.body, maxlength: 1000, 'aria-label': t('ui.items.body'), oninput: (e) => { r.body = e.target.value; sync() } })))) : h('p', { class: 'nothing' }, t('ui.draft.no_records'))),
      says].filter(Boolean))
    m.foot.replaceChildren(h('span', { class: 'sub' }, t('ui.bring.sent')), h('span', { class: 'gap' }), d.busy ? btn([spin(), t('ui.stop')], () => { d.turn++; d.busy = false; draw() }, '', { id: 'draft-stop' }) : btn([svg('spark', 15), t(d.out ? 'ui.draft.again' : 'ui.draft.write')], () => { write() }, d.out ? '' : 'fill', { id: 'draft-go' }), ...(d.out ? [go] : []))
    sync()
  }
  draw()
  byId('draft-text').focus()
}
