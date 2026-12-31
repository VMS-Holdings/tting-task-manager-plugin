// One calculation: the line on top, the ports on the left, and what the contract and the port log say about the chosen port.
const port = (id = U.sel) => S.view.calc.ports.find((p) => p.id === id)
const pool = (id = U.sel) => S.view.calc.pools.find((p) => p.id === id)
const sumOf = (id = U.sel) => S.view.ports[id] ?? S.view.pools[id] ?? {}
const portName = (id) => port(id)?.name || t('port.new')
const poolName = (g) => g.name || t('pool.auto', { way: t(`pool.${g.way}`), n: S.view.calc.pools.indexOf(g) + 1 })
/** The ports a view of `U.sel` is about: one, or all of a pool. */
const portsOf = () => (pool() ? S.view.calc.ports.filter((p) => p.pool === U.sel) : [port()])
const at = (field, id = U.sel) => `port/${id}/${field}`
const digits = () => S.view.digits

function drawCalc() {
  const { calc } = S.view
  if (!port() && !pool()) U.sel = calc.pools[0]?.id ?? calc.ports[0].id
  frame('calc', () => [h('header', { id: 'top', class: 'top' }), h('div', { class: 'body' }, h('nav', { id: 'ports', class: 'ports', 'aria-label': t('port.list') }),
    h('div', { class: 'work' }, h('div', { id: 'sheet', class: 'sheet' }, h('div', { id: 'form' }), h('div', { id: 'tools' }), h('div', { id: 'rec' }), h('div', { id: 'bar' }), h('div', { id: 'tablebox' }), h('div', { id: 'est' })), h('div', { id: 'more' }), h('div', { id: 'sumbox' })))])
  if (byId('app').dataset.tab !== U.tab) for (const id of ['form', 'tools', 'rec', 'bar', 'tablebox', 'more', 'sumbox', 'est']) { delete REGIONS[id]; put(id) }
  Object.assign(byId('app').dataset, { tab: U.tab, basis: calc.basis })
  drawTop()
  region('ports', JSON.stringify([lang, calc.ports.map((p) => [p.id, p.kind, p.name, p.tz, p.pool]), calc.pools, calc.show, U.sel, [...U.folded], Object.entries(S.view.ports).map(([id, s]) => [id, s.left, s.running, s.problem])]), drawPorts)
  const actual = U.tab === 'actual'
  for (const id of ['form', 'tools', 'rec', 'bar', 'tablebox', 'more', 'sumbox']) byId(id).hidden = !actual
  byId('est').hidden = actual
  if (!actual) return drawEstimate()
  // The holding pattern of the form changes with the chosen port only. Its values are bound, so a field in use is never replaced.
  region('form', JSON.stringify([lang, U.sel, port()?.pool, pool() && portsOf().map((p) => p.id)]), () => (pool() ? poolForm() : [h('div', { class: 'top2' }, contract(), times()), allowance()]))
  drawTime()
  drawResult()
}

// ---------- the line on top ----------
function drawTop() {
  region('top', JSON.stringify([lang, U.view, U.tab, U.id]), () => {
    const title = field('name', { id: 'title', label: t('calc.title'), maxlength: 120 })
    live(title, (n) => { n.placeholder = S.view.title || t('list.untitled'); n.style.width = `${Math.min(300, Math.max(90, widthOf(n.value || n.placeholder) + 20))}px` })
    const shown = U.view === 'paper' ? 'paper' : U.tab
    return [icon('back', t('do.back'), back, { id: 'back' }), title,
      U.view === 'calc' && seg(t('name'), [['actual', t('calc.actual'), { id: 'tab-actual' }], ['estimate', t('calc.estimate'), { id: 'tab-estimate' }]], shown, (tab) => { U.tab = tab; U.edit = null; draw() }, true),
      h('span', { id: 'saved', class: 'saved' }), h('span', { class: 'gap' }),
      live(icon('undo', t('do.undo'), () => step('undo'), { id: 'undo' }), (n) => { n.disabled = !S.view.undo }),
      live(icon('redo', t('do.redo'), () => step('redo'), { id: 'redo' }), (n) => { n.disabled = !S.view.redo }),
      U.view === 'calc' && btn([ic('paper', 15), h('span', {}, t('calc.paper'))], () => { U.view = 'paper'; S.paper = null; reload(); draw() }, '', { id: 'paper' }),
      icon('dots', t('do.more'), (e) => menu(e.currentTarget, [[t('do.copy'), () => copy(U.id)], [t('do.delete'), () => remove(U.id, S.view.title), true]]), { id: 'menu', 'aria-haspopup': 'menu' })]
  })
  drawSaved()
}
let pen = null
function widthOf(text) { pen ??= document.createElement('canvas').getContext('2d'); pen.font = `650 14px ${getComputedStyle(document.body).fontFamily}`; return pen.measureText(text).width }
function drawSaved() {
  if (!byId('saved')) return
  const bad = [...DRAFTS].some(([k, e]) => e.error && k.startsWith(`${U.id}|`))
  const now = inLine ? 'saving' : bad ? 'unsaved' : 'saved'
  if (byId('saved').dataset.now === now + lang) return
  byId('saved').dataset.now = now + lang
  put('saved', inLine ? spin() : !bad && ic('ok', 13), h('span', { class: bad && !inLine ? 'dem' : '' }, t(`do.${now}`)))
}
const step = async (way) => { U.edit = null; if (await change(way) && way) U.more && draw() }

// ---------- the ports on the left ----------
function drawPorts() {
  const { calc } = S.view
  const out = []
  const seen = new Set()
  for (const p of calc.ports) {
    const g = p.pool && calc.pools.find((x) => x.id === p.pool)
    if (!g) { out.push(portLine(p)); continue }
    if (seen.has(g.id)) continue
    seen.add(g.id)
    const inside = calc.ports.filter((x) => x.pool === g.id), open = !U.folded.has(g.id)
    out.push(h('div', { class: 'port group', 'data-pool': g.id, 'aria-current': U.sel === g.id, ...dropped(() => ({ to: calc.ports.indexOf(inside.at(-1)) + 1, pool: g.id })) },
      h('button', { type: 'button', class: 'fold', 'aria-expanded': open, 'aria-label': `${t('pool.title')} ${poolName(g)}`, onclick: () => { U.folded[open ? 'add' : 'delete'](g.id); draw() } }, ic(open ? 'down' : 'up', 12)),
      h('button', { type: 'button', class: 'choose', onclick: () => choose(g.id) }, h('span', { class: 'name cut' }, poolName(g)))))
    if (open) out.push(inside.map((x) => portLine(x, true)))
  }
  return [out, h('hr'), h('button', { type: 'button', class: 'add', id: 'port-add', onclick: addPort }, ic('plus', 14), h('span', {}, t('port.add'))),
    calc.ports.length > 1 && h('button', { type: 'button', class: 'add', id: 'pool-add', onclick: poolWin }, ic('group', 14), h('span', {}, t('port.pool_add')))]
}
function portLine(p, inside = false) {
  const { calc } = S.view, s = sumOf(p.id)
  const n = calc.ports.indexOf(p)
  const under = s.running ? t('list.running') : s.left == null ? '' : s.left < 0 ? t('port.over', { time: span(-s.left) }) : t('port.saved', { time: span(s.left) })
  const move = (to, into) => change('port.move', { port: p.id, to, pool: into })
  const items = () => [n > 0 && [t('do.up'), () => move(n - 1, p.pool)], n < calc.ports.length - 1 && [t('do.down'), () => move(n + 1, p.pool)],
    p.pool && [t('port.out'), () => move(n, null)], ...calc.pools.filter((g) => g.id !== p.pool).map((g) => [t('port.into', { name: poolName(g) }), () => move(n, g.id)]),
    calc.ports.length > 1 && [t('do.delete'), () => dropPort(p), true]]
  return h('div', { class: `port ${inside ? 'inside' : ''}`, 'data-port': p.id, 'aria-current': U.sel === p.id, draggable: 'true', ondragstart: (e) => { U.drag = p.id; e.dataTransfer.effectAllowed = 'move'; e.dataTransfer.setData('text/plain', p.id) }, ondragend: () => { U.drag = null }, ...dropped(() => ({ to: n, pool: p.pool ?? null })) },
    h('button', { type: 'button', class: 'choose', onclick: () => choose(p.id) },
      h('span', { class: 'pin', title: t(`calc.${p.kind}`) }, ic(p.kind, 17)),
      h('span', { class: 'what' }, h('span', { class: 'name' }, h('span', { class: 'cut', title: portName(p.id) }, portName(p.id)), p.tz && h('i', { class: 'num' }, p.tz)), under && h('small', { class: 'num' }, under))),
    calc.ports.length > 1 && icon('dots', t('port.move', { name: portName(p.id) }), (e) => menu(e.currentTarget, items().filter(Boolean)), { class: 'icon menu-of', size: 14, 'aria-haspopup': 'menu' }))
}
/** Takes a port that is dropped here. `where()` gives its new order and pool. */
const dropped = (where) => ({
  ondragover: (e) => { if (U.drag) { e.preventDefault(); e.currentTarget.classList.add('over') } },
  ondragleave: (e) => e.currentTarget.classList.remove('over'),
  ondrop: (e) => { e.preventDefault(); e.currentTarget.classList.remove('over'); const id = U.drag; U.drag = null; if (id && id !== e.currentTarget.dataset.port) change('port.move', { port: id, ...where() }) },
})
function choose(id) {
  if (U.sel === id) return
  Object.assign(U, { sel: id, edit: null, rec: null, pick: null })
  byId('sheet').scrollTop = 0
  draw()
}
async function addPort() {
  const v = await change('port.add', { ...(port()?.pool && { pool: port().pool }), ...(pool() && { pool: U.sel }) })
  if (!v?.added) return
  choose(v.added)
  document.querySelector(`[data-at="${at('name')}"]`)?.select()
}
async function dropPort(p) {
  if (await confirmAsk(t('port.delete'), t('port.delete_body', { name: portName(p.id) }), t('do.delete'), true)) change('port.delete', { port: p.id })
}

// ---------- the contract ----------
const F = (label, ats, ...nodes) => [h('div', { class: 'f' }, typeof label === 'string' ? h('span', { class: 'lb', title: label }, label) : label, h('div', {}, nodes)), wrong(...ats)]
const list = (id, all) => live(h('datalist', { id }), (n) => { const v = all(); if (n.childElementCount !== v.length) n.replaceChildren(...v.map((x) => h('option', { value: x }))) })
const CURRENCIES = ['USD', 'EUR', 'GBP', 'JPY', 'KRW', 'CNY', 'SGD', 'HKD', 'TWD', 'INR', 'AED', 'AUD', 'CAD', 'BRL', 'NOK', 'DKK', 'SEK', 'CHF', 'TRY', 'ZAR']
const per = () => part(HOURLY, () => h('span', { class: 'unit' }, t(HOURLY() ? 'calc.per_hour' : 'calc.per_day')))
const basisSeg = () => part(() => S.view.calc.basis, () => seg(t('calc.basis'), [['day', t('calc.day')], ['hour', t('calc.hour')]].map(([v, x]) => [v, x, { 'data-key': `basis-${v}` }]), S.view.calc.basis, (v) => save('basis', v)))
const TERMS = ['shinc', 'sun', 'sat12', 'sat12_mon8', 'satsun', 'fri17', 'satsun_mon8', 'fri17_mon8', 'fri', 'wed17_sat8', 'fri15_sat2230', 'cqd']
const termName = (v) => (v?.key === 'own' || v?.term ? v.name || U.terms.find((x) => x.id === v.term)?.name || t('term.own') : v?.key ? t(`term.${v.key}`) : t('clause.blank'))
/** The listed terms, the person's own, and the one this port took a copy of when that is none of them any more. */
function termList(saved) {
  const mine = U.terms.map((x) => [`own:${x.id}`, x.name])
  return [...TERMS.map((k) => [k, t(`term.${k}`)]), ...mine, ...(saved?.key === 'own' && !ownId(saved) ? [['kept', termName(saved)]] : [])]
}
const ownId = (v) => U.terms.find((x) => x.name === v?.name && same(x.windows, v.windows))?.id
const termValue = (v) => (v?.term ? `own:${v.term}` : v?.key === 'own' ? (ownId(v) ? `own:${ownId(v)}` : 'kept') : v?.key ?? '')
const termSent = (v) => (v.startsWith('own:') ? { term: U.terms.find((x) => String(x.id) === v.slice(4)).id } : { key: v })
const termField = () => choice(at('term'), { label: t('calc.term'), list: () => termList(valueAt(at('term'))), of: termValue, to: termSent, send: (v) => v.key !== 'kept' && save(at('term'), v) })
const halfField = (path) => rateField(`${path}/des`, { label: t('calc.des'), places: digits, auto: (n) => (n.readOnly = !!valueAt(`${path}/half`)), shown: () => { const v = valueAt(`${path}/half`) ? halved(valueAt(`${path}/dem`)) : valueAt(`${path}/des`); return numText(HOURLY() ? perHour(v) : v, digits()) } })
const halved = (v) => (v == null ? null : String(Number(v) / 2))

/** A group is settled at its own rate, so that is the one shown on its ports. */
const payPath = () => (port().pool ? `pool/${port().pool}` : `port/${U.sel}`)
function contract() {
  const pay = payPath()
  const kind = choice(at('kind'), { label: t('port.list'), cls: 'lb', list: () => [['load', t('calc.load_port')], ['dis', t('calc.dis_port')]] })
  return h('section', { class: 'block' }, h('header', {}, h('h2', {}, t('calc.terms')), h('span', { class: 'gap' }), link(t('clause.title'), clauseWin, { id: 'clause' })),
    list('vessels', () => S.view.known.vessels), list('parties', () => S.view.known.parties), list('zones', () => ZONES),
    h('div', { class: 'pair' },
      h('div', {},
        F(t('calc.vessel'), ['vessel'], field('vessel', { label: t('calc.vessel'), list: 'vessels', maxlength: 120 })),
        F(t('calc.party'), ['party'], field('party', { label: t('calc.party'), list: 'parties', maxlength: 120 }), choice('role', { label: t('calc.role'), cls: 'mid', list: () => [['charterer', t('calc.charterer')], ['owner', t('calc.owner')]] })),
        F(kind, [at('name'), at('tz')], field(at('name'), { label: t('port.list'), maxlength: 120 }), field(at('tz'), { label: t('calc.tz'), list: 'zones', cls: 'num zone', maxlength: 9, placeholder: '+00:00', read: readZone })),
        F(t('calc.cargo'), [at('cargo'), at('qty'), at('unit')], field(at('cargo'), { label: t('calc.cargo'), maxlength: 120 }), numField(at('qty'), { label: t('calc.qty'), cls: 'qty' }), field(at('unit'), { label: t('calc.unit'), cls: 'unit2', maxlength: 12 })),
        F(t('calc.rate'), [at('rate'), at('term')], rateField(at('rate'), { label: t('calc.rate'), cls: 'qty perbox' }), termField(), icon('dots', t('calc.term_more'), termsWin, { id: 'term-more', class: 'icon tight' }))),
      h('div', {},
        F(t('calc.basis'), ['currency'], basisSeg(), choice('currency', { label: t('calc.currency'), cls: 'cur', list: () => [...new Set([S.view.calc.currency, ...CURRENCIES])].map((c) => [c, c]) })),
        F(t('calc.voyage'), ['voyage'], field('voyage', { label: t('calc.voyage'), maxlength: 120 })),
        F(t('calc.cp_date'), ['cp_date'], field('cp_date', { label: t('calc.cp_date'), cls: 'num', maxlength: 12, placeholder: 'YYYY-MM-DD', read: (s) => { if (!s.trim()) return { value: null }; const d = readDate(s); return d ? { value: d } : { error: 'error.date' } } })),
        F(t('calc.dem'), [`${pay}/dem`], rateField(`${pay}/dem`, { label: t('calc.dem'), places: digits }), per()),
        F(t('calc.des'), [`${pay}/des`], halfField(pay), tick(`${pay}/half`, t('calc.half'), { title: t('calc.half_long') })))))
}
const ZONES = Array.from({ length: 27 }, (_, n) => `${n < 12 ? '-' : '+'}${pad(Math.abs(n - 12))}:00`).concat('+03:30', '+04:30', '+05:30', '+05:45', '+06:30', '+09:30').sort()
/** `9`, `+9`, `+0530`, `UTC+9` → "+09:00". */
function readZone(text) {
  const s = text.normalize('NFKC').replace(/−/g, '-').replace(/^(utc|gmt)/i, '').trim()
  if (!s) return { value: '' }
  const m = /^([+-]?)(\d{1,2})(?::?(\d{2}))?$/.exec(s)
  return m && +m[2] <= 14 && +(m[3] ?? 0) < 60 ? { value: `${m[1] || '+'}${pad(+m[2])}:${m[3] ?? '00'}` } : { error: 'error.date' }
}

// ---------- the five times ----------
const TIMES = ['arrived', 'nor', 'nor_ok', 'start', 'end']
const BEGINS = ['nor', '6h', '12h', '24h', 'cal7', 'cal8', 'work7', 'work730', 'work8', 'shift7', 'shift8', 'two', 'or_work7', 'or_work8', 'or_work9', 'or_6h', 'or_12h']
const isAuto = () => !valueAt(at('start')) && !draft(at('start'))?.parts
function times() {
  // A time without a date belongs to the day of the one before it.
  const near = (k) => () => { for (const x of TIMES.slice(0, TIMES.indexOf(k)).reverse()) { const v = x === 'start' ? sumOf().start : port()[x]; if (v) return v } return S.view.calc.cp_date }
  const warned = { nor: 'arrived_after_nor', start: 'nor_after_start' }
  return h('section', { class: 'block times' }, h('header', {}, h('h2', {}, t('times.title')), h('span', { class: 'gap' }), btn([ic('spark', 14), t('import.title')], () => importWin(), 'main small', { id: 'import' })),
    TIMES.map((k) => [F(t(`times.${k}`), [at(k)], atField(at(k), { label: t(`times.${k}`), near: near(k), ...(k === 'start' && { shown: () => valueAt(at('start')) ?? sumOf().start_auto, auto: isAuto }) }),
      k === 'start' && part(() => !!valueAt(at('start')), () => valueAt(at('start')) && [h('span', { class: 'dot', title: t('calc.by_hand') }), link(t('do.auto'), () => save(at('start'), null), { id: 'start-auto' })]),
      k === 'start' && live(choice(at('begin'), { label: t('times.begin'), list: () => BEGINS.map((b) => [b, t(`begin.${b}`)]) }), (n) => { n.hidden = !!valueAt(at('start')) })),
      warned[k] && part(() => sumOf().warn?.includes(warned[k]), () => sumOf().warn?.includes(warned[k]) && h('p', { class: 'hint' }, t(`warn.${warned[k]}`)), 'under'),
      k === 'end' && part(() => sumOf().problem, () => sumOf().problem === 'end_before' && h('p', { class: 'bad' }, t('problem.end_before')), 'under')]))
}

// ---------- the time allowed ----------
function allowance() {
  const path = at('allowed')
  const now = () => sumOf().allowed
  const hand = () => valueAt(path) != null
  const box = (k, label, width) => {
    const shown = () => { const cm = now(); return cm == null ? '' : k === 'v' ? decimals(6).format(cm / 144_000) : String(split(cm)[k]) }
    const key = `allowed-${k}`
    const node = h('input', { class: `in num ${width}`, id: key, 'aria-label': `${t('calc.allowed')} ${label}`, inputmode: 'decimal', autocomplete: 'off', ...(k === 'v' && { 'data-at': path }),
      oninput: () => { const e = typing(path); e.parts = { ...(k === 'v' ? {} : e.parts), [k]: node.value }; setAgain() },
      onblur: (e) => { if (!drawing) done(e.relatedTarget) },
      onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); done() } if (e.key === 'Escape' && draft(path)) { e.stopPropagation(); drop(path) } } })
    return live(node, (n) => { const v = draft(path)?.parts?.[k] ?? shown(); if (n.value !== v) n.value = v; n.classList.toggle('auto', !hand()); mark(n, path) })
  }
  function done(to) {
    const e = draft(path)
    if (!e || e.sent || !e.parts || (nodes.includes(to) && to !== nodes[0] && e.parts.v === undefined)) return
    const fail = (error) => { e.error = error; setAgain() }
    const read = (k) => { const r = readNum(e.parts[k] ?? String(now() == null ? 0 : split(now())[k])); return r.error ? NaN : Number(r.value ?? 0) }
    let minutes
    if (e.parts.v !== undefined) {
      if (e.parts.v.trim() === '') return hand() ? save(path, null) : drop(path)
      const r = readNum(e.parts.v)
      minutes = r.error ? NaN : Math.round(Number(r.value) * 1440)
    } else minutes = Math.round(read('d') * 1440 + read('h') * 60 + read('m'))
    if (!Number.isFinite(minutes)) return fail('error.number')
    if (minutes * 100 === now()) return drop(path)
    save(path, minutes)
  }
  const nodes = [box('v', t('calc.d'), 'days'), box('d', t('calc.d'), 's'), box('h', t('calc.h'), 's'), box('m', t('calc.m'), 's')]
  const unit = (k) => h('span', { class: 'unit' }, t(`calc.${k}`))
  const uu = () => { const p = port(); return (p.term?.windows?.length || p.term?.holidays) && p.term.key !== 'shinc' && p.term.key !== 'cqd' }
  return [h('div', { class: 'allow' }, h('h2', {}, t('calc.allowed')), h('span', { class: 'set' }, nodes[0], unit('d'), h('span', { class: 'unit' }, '='), nodes[1], unit('d'), nodes[2], unit('h'), nodes[3], unit('m')),
    part(hand, () => hand() && [h('span', { class: 'dot' }), h('span', { class: 'unit' }, t('calc.by_hand')), link(t('do.auto'), () => save(path, null), { id: 'allowed-auto' })], 'set'),
    h('span', { class: 'gap' }),
    live(h('span', { class: 'set uu' }, h('span', { class: 'unit' }, t('uu.title')), choice(at('uu'), { label: t('uu.title'), list: () => ['none', 'all', 'half', 'own'].map((k) => [k, t(`uu.${k}`)]) }),
      live(h('span', { class: 'set' }, pctField(at('uu_pct'), t('uu.own')), h('span', { class: 'unit' }, '%')), (n) => { n.hidden = port()?.uu !== 'own' })), (n) => { n.hidden = !uu() })), wrong(path, at('uu_pct'))]
}
const readPct = (s) => { const n = s.normalize('NFKC').replace(/[%\s]/g, ''); return /^\d{1,3}$/.test(n) && +n <= 100 ? { value: +n } : { error: 'error.pct' } }
const pctField = (path, label) => field(path, { label, cls: 'num pct', shown: () => String(valueAt(path) ?? 0), read: readPct, inputmode: 'numeric', maxlength: 4 })

// ---------- a pool ----------
function poolForm() {
  const g = pool(), path = `pool/${g.id}`
  const poolRate = (k, label) => h('label', { class: 'set' }, h('span', { class: 'unit' }, label), k)
  return h('section', { class: 'block' }, h('header', { class: 'poolhead' },
    live(field(`${path}/name`, { label: t('pool.name'), cls: 'title', maxlength: 120 }), (n) => { n.placeholder = poolName({ ...pool(), name: '' }) }),
    part(() => pool()?.way, () => seg(t('sum.way'), ['average', 'reversible'].map((w) => [w, t(`pool.${w}`), { 'data-key': w }]), pool()?.way, (v) => save(`${path}/way`, v))),
    h('span', { class: 'gap' }), poolRate(rateField(`${path}/dem`, { label: t('calc.dem'), places: digits, cls: 'rate' }), t('calc.dem')), poolRate(halfField(path), t('calc.des')), tick(`${path}/half`, t('calc.half'), { title: t('calc.half_long') }),
    icon('dots', t('do.more'), (e) => menu(e.currentTarget, [[t('pool.ports'), () => poolWin(g)], [t('pool.delete'), () => change('pool.delete', { pool: g.id })]]), { id: 'pool-menu', 'aria-haspopup': 'menu' })),
  wrong(`${path}/dem`, `${path}/des`),
  part(() => sumOf().mixed, () => sumOf().mixed && h('p', { class: 'hint' }, t('pool.mixed'))),
  part(() => [portsOf(), portsOf().map((p) => { const { allowed, used, start } = sumOf(p.id); return [allowed, used, start] }), S.view.calc.show, HOURLY()], () => poolTable(), 'scroll'))
}
function poolTable() {
  const short = (s) => (s ? shortAt(s) : '—')
  return h('table', { class: 'gt num' }, h('thead', {}, h('tr', {}, ['port.list', 'calc.cargo', 'calc.qty', 'calc.rate', 'calc.term', 'times.start', 'times.end', 'sum.allowed', 'sum.used'].map((k, n) => h('th', { class: `${[2, 3, 7, 8].includes(n) ? 'r' : ''} c${n}` }, t(k))))),
    h('tbody', {}, portsOf().map((p) => { const s = sumOf(p.id); return h('tr', { 'data-key': p.id },
      h('td', { class: 'c0' }, h('span', { class: 'route' }, h('span', { class: 'pin', title: t(`calc.${p.kind}`) }, ic(p.kind, 14)), link(portName(p.id), () => choose(p.id), { class: 'link cut' }))), h('td', { class: 'c1' }, p.cargo || '—'), h('td', { class: 'r c2' }, p.qty ? `${numText(p.qty)} ${p.unit}` : '—'),
      h('td', { class: 'r c3' }, p.rate ? numText(HOURLY() ? perHour(p.rate) : p.rate) : '—'), h('td', { class: 'c4', title: termName(p.term) }, termName(p.term)), h('td', { class: 'c5' }, short(s.start)), h('td', { class: 'c6' }, p.end ? short(p.end) : t('list.running')),
      h('td', { class: 'r c7' }, span(s.allowed)), h('td', { class: 'r c8' }, span(s.used))) })))
}
