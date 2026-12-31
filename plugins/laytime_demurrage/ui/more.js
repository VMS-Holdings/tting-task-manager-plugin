// The result that stays at the bottom, and what opens above it: every port, how it is counted, tiers, the agreed amount and the notes.
const kindClass = (kind) => (kind === 'demurrage' ? 'dem' : kind === 'despatch' ? 'des' : '')
const before = {}

function drawResult() {
  const { total, calc } = S.view
  region('sumbox', JSON.stringify([lang, total, calc.currency, calc.show, calc.tiers.length, U.more]), drawSum)
  region('more', JSON.stringify([lang, U.sel, U.more, U.more && Object.entries({ ...S.view.ports, ...S.view.pools }).map(([id, s]) => [id, s.allowed, s.used, s.left, s.amount, s.kind, s.problem]), U.more && calc.ports.map((p) => [p.id, p.name, p.pool]), calc.pools.map((g) => g.name), calc.show, tiersNow(), total.gap, total.agreed, U.noting]), () => U.more && drawMore())
  // What an edit changed shows once, at the amount and at the line where demurrage begins.
  const now = JSON.stringify([total.amount, total.dem_at, sumOf().dem_at])
  if (before.id === calc.id && before.now !== now) for (const el of [document.querySelector('#sum .big'), document.querySelector('#time tr.start')]) { el?.classList.remove('lit'); void el?.offsetWidth; el?.classList.add('lit') }
  Object.assign(before, { id: calc.id, now })
}
function drawSum() {
  const { total: s, calc } = S.view
  const cell = (label, value, cls = '') => h('div', {}, h('dt', {}, label), h('dd', { class: cls }, value))
  const over = s.left != null && s.left < 0
  const left = s.left == null ? null : t(over ? 'sum.over' : 'sum.under', { time: span(Math.abs(s.left)) })
  let how = null
  if (s.running) how = s.upto && t('sum.upto', { at: atText(s.upto) })
  else if (s.dem && s.des) how = `${t('sum.dem')} ${money(s.dem, digits())} − ${t('sum.des')} ${money(s.des, digits())}`
  else if (s.days && calc.tiers.length) how = t('sum.tiers', { days: dayCount(s.days) })
  else if (s.days && s.rate) how = t('sum.days', { days: decimals(6).format(Number(s.days)), rate: numText(s.rate, digits()) })
  const shown = s.running && s.forecast ? [h('strong', { class: 'num when' }, atText(s.forecast)), h('span', {}, t('sum.forecast'))]
    : s.running && s.dem_at ? [h('strong', { class: 'num when' }, atText(s.dem_at)), h('span', {}, t('widget.on'))]
      : s.amount == null ? h('span', { class: 'why-not' }, t(s.problem ? `problem.${s.problem}` : 'problem.running'))
        : s.kind === 'even' ? h('strong', { class: 'when' }, t('sum.even'))
          : [h('strong', { class: 'num' }, s.capped && s.uncapped != null && h('s', { title: t('sum.capped', { amount: money(s.uncapped, digits()) }) }, money(s.uncapped, digits())), money(s.amount, digits()), ' ', h('small', {}, calc.currency)), h('span', {}, t(s.kind === 'demurrage' ? 'sum.dem_to_owner' : 'sum.des_to_charterer'))]
  return h('button', { type: 'button', class: 'sum', id: 'sum', 'aria-expanded': !!U.more, 'aria-controls': 'more', title: t('sum.more'), onclick: () => { U.more = !U.more; draw() } },
    h('dl', { class: 'num' }, cell(t('sum.allowed'), span(s.allowed)), cell(t('sum.used'), span(s.used)), cell(t('sum.left'), span(s.left), over ? 'dem' : '')),
    h('span', { class: 'mid num' }, left && !s.running && h('b', {}, left), how, s.capped && s.uncapped != null && h('span', {}, ` · ${t('sum.capped', { amount: money(s.uncapped, digits()) })}`)),
    h('span', { class: `big ${s.running ? (s.dem_at && !s.forecast ? 'dem' : '') : kindClass(s.kind)}`, 'aria-live': 'polite' }, shown), ic(U.more ? 'down' : 'up', 18))
}

// ---------- what opens above it ----------
const row2 = (label, ...nodes) => h('div', { class: 'f' }, h('span', { class: 'lb', title: label }, label), h('div', {}, nodes))
function drawMore() {
  return h('div', { class: 'more' }, byPort(), howCounted(), agreed(), notes())
}
function byPort() {
  const { calc } = S.view
  const line = (id, name, bold) => {
    const s = sumOf(id)
    const b = (x) => (bold ? h('b', {}, x) : x)
    return h('tr', { 'data-key': `sum-${id}` }, h('td', {}, link(name, () => choose(id), { class: 'link cut' })), h('td', { class: 'r' }, b(span(s.allowed))), h('td', { class: 'r' }, b(span(s.used))), h('td', { class: `r ${s.left < 0 ? 'dem' : ''}` }, b(span(s.left))),
      h('td', { class: `r ${port(id)?.pool ? '' : kindClass(s.kind)}`, title: s.problem ? t(`problem.${s.problem}`) : null }, b(port(id)?.pool || s.amount == null ? '—' : money(s.amount, digits()))))
  }
  return h('section', {}, h('h3', {}, t('sum.by_port')), h('table', { class: 'gt num' }, h('thead', {}, h('tr', {}, h('th', {}, h('span', { class: 'hide' }, t('port.list'))), ['sum.allowed', 'sum.used', 'sum.left', 'list.amount'].map((k) => h('th', { class: 'r', scope: 'col' }, t(k))))),
    h('tbody', {}, calc.ports.filter((p) => !p.pool).map((p) => line(p.id, portName(p.id))), calc.pools.map((g) => [calc.ports.filter((p) => p.pool === g.id).map((p) => line(p.id, portName(p.id))), line(g.id, poolName(g), true)]))))
}
function wayNow() {
  const { ports, pools } = S.view.calc
  if (!pools.length) return 'port'
  return pools.length === 1 && ports.every((p) => p.pool === pools[0].id) ? pools[0].way : ''
}
function howCounted() {
  const ways = [['port', 'pool.per_port'], ['average', 'pool.average'], ['reversible', 'pool.reversible']]
  const way = live(h('select', { class: 'sel', id: 'way', 'aria-label': t('sum.way'), onchange: (e) => change('way', { way: e.target.value }) }, h('option', { value: '', disabled: true, hidden: true }, '—'), ways.map(([v, k]) => h('option', { value: v }, t(k)))), (n) => { n.value = wayNow(); n.disabled = S.view.calc.ports.length < 2 && !S.view.calc.pools.length })
  const some = (k, all) => choice(k, { label: t(`sum.${k}`), list: () => all.map((v) => [v, t(`sum.${k}_${v}`)]) })
  return h('section', {}, h('h3', {}, t('sum.how')), row2(t('sum.way'), way), row2(t('sum.round'), some('round', ['none', 'up', 'down'])), row2(t('sum.minute'), some('minute', ['up', 'half', 'down'])), row2(t('sum.show'), some('show', ['dhm', 'days'])),
    row2(t('sum.cap'), numField('cap', { label: t('sum.cap'), places: digits })), wrong('cap'), tick('once', t('sum.once')), tierTable())
}

/** The tiers are saved as one list, and only when every one but the last has its days. */
const tiersNow = () => { const e = draft('tiers'); return U.tiers ?? (e?.sent ? e.value : S.view.calc.tiers) }
function tierTable() {
  const rows = tiersNow()
  const put1 = (all) => { U.tiers = all; const whole = all.every((x, n) => n === all.length - 1 || Number(x.days) > 0); if (whole) { U.tiers = null; save('tiers', all.map((x, n) => (n === all.length - 1 ? { ...x, days: null } : x))) } settled().then(draw) }
  const box = (n, k) => {
    const shown = rows[n][k] == null ? '' : numText(rows[n][k], k === 'days' ? 0 : digits())
    const node = h('input', { class: 'in num', id: `tier-${n}-${k}`, value: shown, 'aria-label': `${t(k === 'days' ? 'sum.tier_days' : `calc.${k}`)} ${n + 1}`, inputmode: 'decimal', autocomplete: 'off',
      onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); node.blur() } if (e.key === 'Escape') { e.stopPropagation(); node.value = shown } },
      onblur: () => { if (drawing || node.value === shown) return; const r = readNum(node.value); if (r.error || (k === 'days' && !(Number(r.value) > 0))) { node.setAttribute('aria-invalid', 'true'); return say(t('error.number'), { error: true }) } put1(tiersNow().map((x, i) => (i === n ? { ...x, [k]: r.value } : x))) } })
    return node
  }
  const first = portsOf()[0]
  const add = () => put1(rows.length ? [...rows.slice(0, -1), { ...rows.at(-1), days: null }, rows.at(-1)] : [{ days: null, dem: pool()?.dem ?? first.dem, des: pool()?.des ?? first.des }])
  return h('div', { class: 'tiers' }, h('h3', {}, t('sum.tiers_title'), h('span', { class: 'gap' }), rows.length < 10 && link(t('sum.tier_add'), add, { id: 'tier-add' })),
    rows.length > 0 && h('div', { class: 'tier head' }, ['sum.tier_days', 'calc.dem', 'calc.des'].map((k) => h('span', {}, t(k)))),
    rows.map((x, n) => h('div', { class: 'tier' }, n === rows.length - 1 ? h('span', { class: 'unit' }, t('sum.tier_rest')) : box(n, 'days'), box(n, 'dem'), box(n, 'des'), icon('x', `${t('do.delete')} ${n + 1}`, () => put1(rows.filter((_, i) => i !== n)), { size: 13 }))), wrong('tiers'))
}
function agreed() {
  const { total } = S.view
  const box = (k) => numField(`agreed_${k}`, { label: `${t('sum.agreed')} ${t(`sum.${k}`)}`, places: digits })
  return h('section', {}, h('h3', {}, t('sum.agreed')), row2(t('sum.dem'), box('dem')), wrong('agreed_dem'), row2(t('sum.des'), box('des')), wrong('agreed_des'),
    row2(t('sum.gap'), h('b', { id: 'gap', class: `num ${total.gap < 0 ? 'dem' : ''}` }, total.gap == null ? '—' : `${money(total.gap, digits())}`)),
    field('agreed_note', { tag: 'textarea', rows: 2, label: t('sum.gap_why'), placeholder: t('sum.gap_why'), maxlength: 4000 }), wrong('agreed_note'))
}
function notes() {
  const p = port() ?? portsOf()[0]
  return h('section', {}, h('h3', {}, t('sum.note'), h('span', { class: 'gap' }), U.noting?.busy ? h('span', { class: 'set' }, spin(), link(t('do.stop'), () => { U.noting = null; draw() })) : link(t('sum.note_draft'), noteDraft, { id: 'note-draft' })),
    U.noting?.text != null && h('div', { class: 'draft' }, U.noting.by === 'rules' && h('p', { class: 'hint' }, t('sum.note_rules')), h('textarea', { class: 'in', rows: 4, id: 'note-new', 'aria-label': t('sum.note_draft'), oninput: (e) => { U.noting.text = e.target.value } }, U.noting.text),
      h('div', { class: 'set' }, h('button', { type: 'button', class: 'btn small main', id: 'note-put', onclick: () => { const { text } = U.noting; U.noting = null; draw(); save('note', text) } }, t('sum.note_put')), btn(t('do.cancel'), () => { U.noting = null; draw() }, 'quiet small'))),
    field('note', { tag: 'textarea', rows: 3, label: t('sum.note'), maxlength: 4000 }), wrong('note'), tick('note_on', t('sum.on_paper')),
    h('h3', {}, `${t('port.memo')} · ${portName(p.id)}`), field(at('note', p.id), { tag: 'textarea', rows: 2, label: t('port.memo'), maxlength: 4000 }), wrong(at('note', p.id)), tick(at('note_on', p.id), t('sum.on_paper')))
}
async function noteDraft() {
  const mine = { busy: true }
  U.noting = mine
  draw()
  try {
    const { text, by } = await call('note.draft', { id: U.id })
    if (U.noting !== mine) return
    U.noting = { text, by }
  } catch (e) {
    if (U.noting !== mine) return
    U.noting = null
    sayError(e)
  }
  draw()
  byId('note-new')?.focus()
}
