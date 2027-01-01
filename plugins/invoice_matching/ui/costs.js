// What was expected to be paid without an order, for each ship and voyage, and how much of it has been billed.
const COSTS = { q: '', only: '', data: null, folded: new Set(), open: new Set() }
const COST_FIELDS = ['ship', 'voyage', 'kind', 'first', 'revised', 'before', 'note']
const COST_AMOUNTS = ['first', 'revised', 'before']
const COST_MARK = { left: null, over: ['look', 'cost.over', 'stop'], unbilled: ['none', 'cost.unbilled'] }
const costKinds = () => [...new Set([...KINDS, ...SHARED.kinds.map((k) => k.key)])]
const costText = (k, v) => (k === 'kind' ? kindName(v) : COST_AMOUNTS.includes(k) ? num(v) : v)

function costRow(c) {
  const open = COSTS.open.has(c.id), mark = COST_MARK[c.status]
  const turn = () => { if (!COSTS.open.delete(c.id)) COSTS.open.add(c.id); drawAround(() => SCREENS.costs.draw()) }
  const change = c.revised != null ? minus(c.revised, c.first ?? '0') : null
  return [
    h('tr', { class: `go cost ${c.status}`, 'data-id': c.id, onclick: (e) => { if (!e.target.closest('button')) turn() } },
      h('td', {}, h('span', { class: 'number' }, h('button', { class: 'open-row', type: 'button', 'aria-expanded': open, onclick: turn }, svg(open ? 'caret' : 'right', 14), h('span', { class: 'two' }, kindName(c.kind))),
        mark && h('span', { class: `res ${mark[2] ?? mark[0]} small-res` }, svg(mark[0], 13), t(mark[1])), c.sample && SHARED.has.mine && sampleTag())),
      h('td', { class: 'num' }, num(c.first)), h('td', { class: 'num' }, c.revised == null ? h('span', { class: 'sub' }, '—') : [num(c.revised), !isZero(change) && h('small', { class: 'was' }, num(change, { sign: true }))]),
      h('td', { class: 'num' }, num(minus(c.now, c.left))), h('td', { class: `num strong${isNeg(c.left) ? ' over' : ''}` }, num(c.left)),
      h('td', { class: 'end' }, icoBtn('pen', `${t('act.edit')}: ${kindName(c.kind)}`, () => openCostEdit({ id: c.id })))),
    open && h('tr', { class: `cost-more ${c.status}`, 'data-id': `more-${c.id}` }, h('td', { colspan: 6 }, h('div', { class: 'worked' },
      h('p', {}, t('cost.sum', { revised: num(c.now), before: num(c.before), billed: num(c.billed), left: num(c.left) })), c.note && h('p', { class: 'sub' }, c.note),
      c.invoices.length > 0 && h('ul', { 'aria-label': t('cost.from') }, c.invoices.map((i) => h('li', { 'data-id': i.id }, h('button', { class: 'link cut', type: 'button', onclick: () => goTo(`invoices/${i.id}`) }, i.number || t('list.no_number')), h('span', { class: 'num' }, num(i.amount)), pill(i.state))))))),
  ]
}
function costGroup(g) {
  const key = JSON.stringify([g.ship, g.voyage]), open = !COSTS.folded.has(key)
  const turn = () => { if (!COSTS.folded.delete(key)) COSTS.folded.add(key); drawAround(() => SCREENS.costs.draw()) }
  const total = (v, over) => h('td', { class: `num${over && isNeg(v) ? ' over' : ''}` }, num(v))
  return h('tbody', {}, h('tr', { class: 'go group', 'data-id': key, onclick: (e) => { if (!e.target.closest('button')) turn() } },
    h('th', { scope: 'rowgroup' }, h('button', { class: 'open-row', type: 'button', 'aria-expanded': open, onclick: turn }, svg(open ? 'caret' : 'right', 14), h('span', { class: 'two' }, `${g.ship} · ${g.voyage || t('cost.no_voyage')}`))),
    total(g.first), total(g.now), total(g.billed), total(g.left, true), h('td', {})), open && g.rows.map(costRow))
}
function costPage() {
  const { groups, base } = COSTS.data
  const acts = () => [btn(t('cost.paste'), pasteCosts, '', { id: 'cost-paste' }), btn([svg('plus'), t('cost.add')], () => openCostEdit(), 'main', { id: 'cost-add' })]
  if (!groups.length && !COSTS.q && !COSTS.only) return nothingYet('costs', t('cost.empty_title'), t('cost.empty_body'), acts().reverse())
  const only = (k) => btn(t(`cost.only_${k}`), () => { COSTS.only = COSTS.only === k ? '' : k; reread() }, 'toggle', { id: `only-${k}`, 'aria-pressed': COSTS.only === k })
  return h('div', { class: 'page' }, h('section', { class: 'box', 'aria-label': t('tab.costs') },
    h('header', { class: 'wrap' }, searchField(t('cost.search'), COSTS.q, (q) => { COSTS.q = q }), only('unbilled'), only('over'), h('div', { class: 'bar wrap to-end' }, acts())),
    groups.length ? h('div', { class: 'scroll', id: 'costs-scroll' }, h('table', { class: 'costs', id: 'cost-rows' },
      h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('field.kind'), h('span', { class: 'base-note' }, t('cost.base_note', { base }))), ['field.first', 'field.revised', 'cost.billed', 'cost.left'].map((k) => h('th', { scope: 'col', class: 'num' }, t(k))), h('th', {}))), groups.map(costGroup)))
      : h('div', { class: 'none-here' }, h('p', {}, t('cost.none_found')), btn(t('list.clear'), () => { Object.assign(COSTS, { q: '', only: '' }); byId('search').value = ''; reread() }))))
}
const pasteCosts = () => openPasteTable({ kind: 'cost', done: async (rows) => {
  const { n, skipped } = await call('cost.add_many', { rows })
  say(skipped ? t('cost.added_some', { n, had: skipped }) : t('cost.added', { n }))
  await reread()
} })

/** The window of one expected cost. With `id` that one, else a new one with what is known of it. */
async function openCostEdit({ id = null, ship = '', voyage = '', kind = '' } = {}) {
  let from = null, error = '', exists = null, naming = false, kindText = ''
  const values = (c) => Object.fromEntries(COST_FIELDS.map((k) => [k, c?.[k] ?? '']))
  const find = async (which) => {
    const { groups } = await call('costs', { q: '', only: '' })
    const found = groups.flatMap((g) => g.rows).find((c) => c.id === which)
    if (!found) throw new Error('error.not_there')
    return found
  }
  if (id != null) try { from = await find(id) } catch (e) { return sayError(e) }
  let set = from ? values(from) : { ...values(), ship, voyage, kind }, was = { ...set }
  const changes = () => Object.fromEntries(COST_FIELDS.filter((k) => set[k] !== was[k]).map((k) => [k, set[k]]))
  const isChanged = () => Object.keys(changes()).length > 0
  const mark = () => { const b = byId('cost-save'); if (b) b.disabled = !!from && !isChanged() }
  const write = (k) => ({ value: set[k], 'data-field': k, 'aria-label': t(`field.${k}`), oninput: (e) => { set[k] = e.target.value; mark() } })
  const amount = (k, hint) => labeled(t(`field.${k}`), h('input', { class: 'field num', inputmode: 'decimal', autocomplete: 'off', ...write(k) }), hint)
  const over = (text) => { w.close(true); say(text); return reread() }
  const save = async () => {
    let more = from ? { rev: from.rev } : {}
    try {
      for (;;) {
        const r = await call('cost.save', { id: from?.id ?? null, set: from ? changes() : set, ...more })
        if (r.exists) { exists = r.exists.id; error = ''; return w.redraw() }
        // It is written as a new one the next time, with everything that is in the fields.
        if (r.gone) { from = null; error = t('inv.gone'); return w.redraw() }
        if (!r.conflict) return over(t('act.saved'))
        const picks = await pickConflict(r.conflict, (f) => t(`field.${f}`), costText)
        if (!picks) return
        for (const c of r.conflict) if (picks[c.field] === 'now') set[c.field] = was[c.field] = c.now ?? ''
        more = { rev: r.rev, force: true }
      }
    } catch (e) { error = errorText(e); w.redraw() }
  }
  const remove = async () => {
    if (!(await confirmAsk(t('cost.delete_title'), t('cost.delete_body'), t('act.delete'), true))) return
    try { await call('cost.delete', { id: from.id }) } catch (e) { error = errorText(e); return w.redraw() }
    await over(t('act.deleted'))
  }
  const addKind = async () => {
    if (!kindText.trim()) return byId('kind-name').focus()
    try {
      const { key, name } = await call('kind.add', { name: kindText })
      if (!SHARED.kinds.some((k) => k.key === key)) SHARED.kinds = [...costKinds().map((k) => ({ key: k, name: SHARED.kinds.find((x) => x.key === k)?.name ?? '' })), { key, name }]
      set.kind = key; naming = false; kindText = ''; error = ''
    } catch (e) { error = errorText(e) }
    w.redraw()
    byId('cost-kind').focus()
  }
  const openThat = async () => {
    if (isChanged() && !(await confirmAsk(t('inv.leave_title'), t('inv.leave_body'), t('act.open'), true))) return
    try { from = await find(exists) } catch (e) { error = errorText(e); return w.redraw() }
    set = values(from); was = { ...set }; exists = null; error = ''
    w.redraw()
    say(t('cost.exists'))
  }
  const w = openWindow({ id: 'cost-window', width: 560, keep: isChanged, draw: () => {
    const locked = lockedBy(from?.locked_by)
    return {
      title: t(from ? 'cost.edit' : 'cost.new'),
      body: [h('div', { class: 'form two-wide' }, inputOf(t('field.ship'), SHARED.ships, write('ship')), inputOf(t('field.voyage'), SHARED.voyages, write('voyage')),
        h('div', { class: 'full kind-line' }, labeled(t('field.kind'), h('select', { class: 'field', id: 'cost-kind', onchange: (e) => { set.kind = e.target.value; mark() } }, h('option', { value: '' }, t('act.choose')), costKinds().map((k) => h('option', { value: k, selected: k === set.kind }, kindName(k))))),
          !naming && btn([svg('plus', 14), t('cost.new_kind')], () => { naming = true; w.redraw(); byId('kind-name').focus() }, 'quiet', { id: 'kind-new' })),
        naming && h('div', { class: 'full kind-line' }, labeled(t('cost.kind_name'), h('input', { class: 'field', id: 'kind-name', value: kindText, maxlength: 60, oninput: (e) => { kindText = e.target.value }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) addKind() } })), workBtn(t('act.add'), addKind, '', { id: 'kind-add' })),
        amount('first'), amount('revised'), h('div', { class: 'full' }, amount('before', t('cost.before_hint'))), h('div', { class: 'full' }, labeled(t('field.note'), h('input', { class: 'field', maxlength: 2000, ...write('note') })))),
      h('p', { class: 'sub' }, t('cost.base_note', { base: SHARED.base })), locked && h('p', { class: 'sub' }, t('cost.locked_by', { numbers: locked })),
      exists != null && inView(h('p', { class: 'note look bar wrap', role: 'alert' }, h('span', {}, t('cost.exists_here')), btn(t('act.open'), openThat, 'small', { id: 'cost-exists' }))), badLine(error)],
      foot: [from && btn([svg('bin'), t('act.delete')], remove, 'danger', { id: 'cost-delete', disabled: !!locked }), h('span', { class: 'gap' }), btn(t('act.cancel'), () => w.close()), workBtn(t('act.save'), save, 'main', { id: 'cost-save', disabled: !!from && !isChanged() })],
    }
  } })
}

SCREENS.costs = {
  async read() {
    const data = await call('costs', { q: COSTS.q, only: COSTS.only })
    return () => { COSTS.data = data; this.draw() }
  },
  draw() { put('screen', costPage()) },
}
