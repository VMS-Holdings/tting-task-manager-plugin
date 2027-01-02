// The windows over the sheet. A window that saves keeps a copy of the option and sends only the cells that changed.

// ---------- a copy to write in ----------
/** Puts a value into a copy of the body, making what is missing on the way. */
function place(body, path, value) {
  const keys = path.split('/'), last = keys.pop()
  let o = body
  for (const key of keys) o = Array.isArray(o) ? o.find((x) => x.id === key) : (o[key] ??= {})
  if (Array.isArray(o)) o[o.findIndex((x) => x.id === last)] = value
  else o[last] = value
}
const isLeaf = (x) => x == null || typeof x !== 'object' || 'v' in x
/** The rows of these lists are added and removed by name, not written over. */
const LISTS = [[/^other$/, 'other'], [/^loadable\/limits$/, 'limits'], [/^legs\/([^/]+)\/charge\/items$/, 'charge_items']]
/** What differs between two bodies, as the server takes it. */
function difference(was, now, path = '', out = { sets: [], add: [], remove: [] }) {
  if (JSON.stringify(was ?? null) === JSON.stringify(now ?? null)) return out
  // The steps of a toll only mean something together.
  if (/\/charge\/toll$/.test(path)) { out.sets.push({ path, old: was ?? null, new: now ?? null }); return out }
  if (Array.isArray(now) && Array.isArray(was)) {
    const kind = LISTS.map(([re, list]) => [re.exec(path), list]).find(([m]) => m), at = kind && { list: kind[1], leg: kind[0][1] }
    const gone = was.filter((x) => !now.some((y) => y.id === x.id)).map((x) => x.id)
    if (at && gone.length) out.remove.push({ ...at, ids: gone })
    for (const row of now) { const old = was.find((x) => x.id === row.id); if (old) difference(old, row, `${path}/${row.id}`, out); else if (at) { const { id, ...rest } = row; out.add.push({ ...at, after: null, row: rest }) } }
    return out
  }
  if (isLeaf(was) || isLeaf(now)) { out.sets.push({ path, old: was ?? null, new: now ?? null }); return out }
  for (const key of new Set([...Object.keys(was), ...Object.keys(now)])) difference(was[key], now[key], path ? `${path}/${key}` : key, out)
  return out
}
let fresh = 0
const newId = () => `new-${++fresh}`
/** An amount written before the main currency became another one. */
function inOther(x, from, body) {
  if (Array.isArray(x)) return x.map((y) => inOther(y, from, body))
  if (!x || typeof x !== 'object') return x
  if ('v' in x) return x.cur === body.currency ? { ...x, cur: null } : x.cur == null && body.rates?.[from] ? { ...x, cur: from } : x
  const k = body.rates?.[from]?.rate ?? 1, by = (n) => n == null ? null : n * k
  if ('steps' in x) return { ...x, sdr: by(x.sdr), extra: by(x.extra) }
  return Object.fromEntries(Object.entries(x).map(([key, y]) => [key, inOther(y, from, body)]))
}
/** What was written in a copy, written again into another body. */
function carry(was, now, onto) {
  const d = difference(was, now), next = structuredClone(onto), fit = (x) => was.currency === onto.currency ? x : inOther(x, was.currency, onto)
  const listOf = (a) => a.leg ? `legs/${a.leg}/charge/items` : a.list === 'limits' ? 'loadable/limits' : 'other'
  for (const s of d.sets) if (!s.path.includes('/') || at_(next, s.path.split('/').slice(0, -1).join('/')) != null) place(next, s.path, fit(s.new))
  for (const r of d.remove) { const all = at_(next, listOf(r)); if (all) place(next, listOf(r), all.filter((x) => !r.ids.includes(x.id))) }
  for (const a of d.add) at_(next, listOf(a))?.push({ id: newId(), ...fit(a.row) })
  return next
}

/** The cells of a window that is saved with a button. `kept` goes on with what was written before another window took its place. */
function editing(paint, kept = null) {
  let was = S.data.body, now = kept ? carry(kept.was, kept.now, was) : structuredClone(was)
  if (kept && kept.was !== was && kept.was.currency === was.currency) {
    // What somebody else changed meanwhile is still asked about when this is saved.
    was = structuredClone(was)
    for (const s of difference(kept.was, kept.now).sets) if (!s.path.includes('/') || at_(was, s.path.split('/').slice(0, -1).join('/')) != null) place(was, s.path, s.old)
  }
  const put_ = async (value, path) => { place(now, path, value); paint() }
  /** The two answers under a cell somebody else changed belong to this copy, not only to the sheet behind. */
  const settled = (box, path) => {
    box.addEventListener('click', (e) => { if (e.target.closest('.clash button:not(.main)')) { place(now, path, structuredClone(at_(was, path))); setTimeout(paint) } })
    return box
  }
  const f = {
    get now() { return now },
    get keep() { return { was, now } },
    at: (path) => at_(now, path),
    old: (path) => at_(was, path),
    put: put_,
    cell: (o) => settled(cell({ value: at_(now, o.path), cls: 'boxed', ...o, save: o.save ?? put_ }), o.path),
    money: (o) => settled(money({ value: at_(now, o.path), body: now, ro: false, cls: 'boxed', ...o, save: put_ }), o.path),
    dirty: () => { const d = difference(was, now); return d.sets.length + d.add.length + d.remove.length > 0 },
    async save() {
      const d = difference(was, now)
      if (d.sets.length) {
        const v = await change('doc.set', { sets: d.sets })
        if (v.conflicts) {
          now = carry(was, now, S.data.body)
          was = S.data.body
          paint()
          return false
        }
      }
      for (const r of d.remove) await change('doc.remove', r)
      for (const a of d.add) await change('doc.add', a)
      return true
    },
  }
  return f
}
/** A window whose cells wait for its button. `draw(f, repaint)` gives what is inside. */
function editWindow({ title, w, h: high, body, tools = () => null, kept = null, cls = '' }) {
  let me = null
  const f = editing(() => me?.redraw(body(f, me), foot()), kept)
  const save = () => run(async () => { if (await f.save()) me.close(true) })
  const foot = () => [tools(f, me), h('span', { class: 'gap' }), btn(t('act.cancel'), () => me.close()), btn(t('act.save'), save, 'main', { id: 'win-apply' })]
  me = win({ title, w, h: high, cls, body: body(f, me), foot: foot(), dirty: f.dirty })
  return { me, f }
}
const pair = (label, node) => h('label', {}, h('span', {}, label), node)
const split = (label, items, on, pick, right) => h('div', { class: 'split' }, h('div', { class: 'side', role: 'tablist', 'aria-orientation': 'vertical', 'aria-label': label }, items.map(([key, text, more]) => h('button', { type: 'button', role: 'tab', id: `side-${key}`, 'aria-selected': key === on, onclick: () => pick(key) }, h('span', { class: 'clip' }, text), more != null && h('small', { class: 'num dim' }, more)))), h('div', { class: 'main-side' }, right))

// ---------- analysis ----------
/**
 * A window over `analyze`. `args` is what is asked for and changes with `ask`. Before it is applied it is worked out once more: when the
 * option changed meanwhile, the new answer is shown first.
 */
function study(what, { w, h: high, args, title = t(`wins.${what}`), body, left = () => null, label = () => t('act.apply'), then = () => {} }) {
  const doc = S.data.doc
  let got = null, failed = null, moved = false, turn = 0, me = null
  const paint = () => me?.redraw(inside(), foot())
  const inside = () => [moved && h('div', { class: 'note', role: 'status' }, svg('warn', 15), t('wins.moved')), failed && h('div', { class: 'note poor', role: 'alert' }, h('span', {}, errorText(failed)), h('span', { class: 'gap' }), btn(t('act.retry'), () => ask(), 'small')),
    got ? body(got, ask, args) : !failed && h('div', { class: 'note', role: 'status' }, spin(), t('wins.working'))]
  const foot = () => {
    const why = got && !got.sets && got.why ? t(got.why) : null
    return [got && left(got, args, ask), h('span', { class: 'gap' }), why && h('span', { class: 'poor' }, why), btn(t('act.close'), () => me.close()), !S.data.readonly && btn(got ? label(got, args) : t('act.apply'), apply, 'main', { id: 'win-apply', disabled: !got?.sets || !!failed || args.pick === null })]
  }
  const ask = async (more = {}) => {
    Object.assign(args, more)
    const mine = ++turn
    try { const r = await call('analyze', { doc, what, ...args }); if (mine !== turn) return; got = r; failed = null } catch (e) { if (mine !== turn) return; failed = e }
    paint()
  }
  const apply = () => run(async () => {
    const now = await call('analyze', { doc, what, ...args })
    if (now.seq !== got.seq) { got = now; moved = true; return paint() }
    const v = await change('doc.set', { sets: got.sets })
    if (v.conflicts) { CLASH.clear(); moved = true; redraw(); return ask() }
    me.close(true)
  })
  me = win({ title, w, h: high, body: inside(), foot: foot() })
  ask().then(() => then(got, ask))
  return me
}
/** Zero is in the middle: what is lost goes to the left. */
function midBar(x, most) {
  const part = most ? Math.min(50, Math.abs(x) / most * 50) : 0
  return h('span', { class: 'mid', 'aria-hidden': 'true' }, h('i', { style: `${x < 0 ? 'right' : 'left'}:50%;width:${part}%;background:var(${x < 0 ? '--poor' : '--good'})` }))
}
const mostOf = (rows) => Math.max(...rows.map((r) => Math.abs(r.profit ?? 0)), 0)
const free = (o) => cell({ cls: 'boxed', ...o })

function openTarget() {
  const v = S.data, args = { total: v.calc.profit == null ? 0 : Number(v.calc.profit.toFixed(2)), fixed: v.body.cargo.filter((c) => c.fixed).map((c) => c.id), share: 'same' }
  study('target', { w: 820, h: 460, args,
    body: (g, ask) => [
      h('div', { class: 'aims' }, h('span', {}), h('span', { class: 'dim r' }, t('wins.per_day')), h('span', { class: 'dim r' }, t('wins.whole')),
        h('b', {}, t('wins.now')), h('span', { class: 'calc r num' }, num(g.now.daily)), h('span', { class: 'calc r num' }, num(g.now.profit)),
        h('b', {}, t('wins.aim')), free({ path: 'win-daily', value: g.target.daily, digits: 2, min: null, label: `${t('wins.aim')} ${t('wins.per_day')}`, save: (x) => { delete args.total; return ask({ daily: x ?? 0 }) } }),
        free({ path: 'win-total', value: g.target.total, digits: 2, min: null, label: `${t('wins.aim')} ${t('wins.whole')}`, save: (x) => { delete args.daily; return ask({ total: x ?? 0 }) } })),
      h('div', { class: 'sheet' }, h('table', { 'aria-label': t('sheet.cargo') }, h('thead', {}, h('tr', {}, [['sheet.cargo'], ['wins.fixed'], ['sheet.qty', 'r'], ['wins.rate_now', 'r'], ['wins.rate_new', 'r'], ['pnl.revenue', 'r']].map(([key, c]) => h('th', { class: c, scope: 'col' }, t(key))))),
        h('tbody', {}, g.rows.map((r) => { const c = v.body.cargo.find((x) => x.id === r.id) ?? {}; return h('tr', { 'data-id': `win-${r.id}` }, h('td', { class: 'v' }, cargoName(c)), h('td', { class: 'v' }, h('label', { class: 'check' }, h('input', { type: 'checkbox', checked: r.fixed, 'aria-label': `${cargoName(c)} ${t('wins.fixed')}`, onchange: (e) => ask({ fixed: e.target.checked ? [...args.fixed, r.id] : args.fixed.filter((x) => x !== r.id) }) }))),
          h('td', { class: 'v r num' }, plain(r.qty)), h('td', { class: 'v r num dim' }, num(r.rate, decimals(r.rate ?? 0, 2))), h('td', { class: 'c v r num' }, h('b', { class: r.new_rate < 0 ? 'poor' : '' }, num(r.new_rate, 4))), h('td', { class: 'c v r num' }, num(r.revenue))) }))))],
    left: (g, a, ask) => h('span', { class: 'bar flat' }, h('span', { class: 'dim' }, t('wins.share')), tabbar([['same', t('wins.share_same')], ['miles', t('wins.share_miles')]], a.share, (share) => ask({ share }))) })
}

function openSensitivity() {
  const v = S.data, fuels = v.calc.fuels.map((f) => f.fuel), kinds = v.kind === 'tc' ? ['hire', 'fuel'] : v.kind === 'relet' ? ['rate', 'qty'] : ['rate', 'hire', 'qty', 'fuel']
  const args = { of: kinds[0], fuel: fuels[0] ?? null, step: null, pick: null }
  const digits = (x) => args.of === 'rate' ? Math.max(2, decimals(x, 2)) : decimals(x, 0)
  const cols = { rate: 'sheet.rate', hire: 'sheet.hire_day', qty: 'sheet.qty', fuel: 'sheet.price' }
  study('sensitivity', { w: 1100, h: 660, args,
    body: (g, ask) => {
      const most = mostOf(g.rows), shown = ['qty', 'hire'].filter((c) => c !== args.of && !(c === 'hire' && v.kind === 'relet') && !(c === 'qty' && v.kind === 'tc'))
      return [h('div', { class: 'bar' }, tabbar(kinds.map((x) => [x, t(`wins.of_${x}`), { id: `of-${x}` }]), args.of, (of) => ask({ of, step: null, pick: null })),
        args.of === 'fuel' && h('select', { class: 'field', 'aria-label': t('sheet.fuel'), id: 'of-which', onchange: (e) => ask({ fuel: e.target.value, step: null, pick: null }) }, fuels.map((x) => h('option', { value: x, selected: x === args.fuel }, x))),
        h('span', { class: 'gap' }), h('span', { class: 'dim' }, t('wins.step')), h('div', { class: 'narrow' }, free({ path: 'win-step', value: g.step, label: t('wins.step'), save: (x) => ask({ step: x || null, pick: null }) }))),
      h('div', { class: 'sheet' }, h('table', { class: 'sens', 'aria-label': t('wins.sensitivity') }, h('thead', {}, h('tr', {}, [cols[args.of], ...shown.map((c) => cols[c]), 'pnl.revenue', 'pnl.opex', 'pnl.daily', 'pnl.profit'].map((key) => h('th', { class: 'r', scope: 'col' }, t(key))), h('th', { class: 'bar-col', 'aria-hidden': 'true' }))),
        h('tbody', {}, g.rows.map((r) => { const on = args.pick === r.value; return h('tr', { class: `${r.now ? 'now' : ''} ${r.zero ? 'zero' : ''}`, 'data-id': `win-${r.value}`, 'aria-selected': on, onclick: () => ask({ pick: on ? null : r.value }) },
          h('td', { class: 'v r num' }, h('button', { class: 'pick', type: 'button', 'aria-pressed': on, onclick: (e) => { e.stopPropagation(); ask({ pick: on ? null : r.value }) } }, r.zero ? h('span', { class: 'tag' }, t('wins.zero')) : r.now && h('span', { class: 'tag mode' }, t('wins.now')), h('b', {}, num(r.value, r.zero ? 2 : digits(r.value))))),
          shown.map((c) => h('td', { class: 'v r num dim' }, plain(r[c], 2))), h('td', { class: 'v r num' }, num(r.revenue)), h('td', { class: 'v r num' }, num(r.opex)), h('td', { class: 'v r num' }, num(r.daily)), h('td', { class: `v r num ${r.profit < -0.005 ? 'poor' : ''}` }, h('b', {}, num(r.profit))), h('td', { class: 'v bar-col' }, midBar(r.profit, most))) }))))]
    },
    left: (g) => h('span', { class: 'dim' }, g.zero == null ? t('wins.no_zero') : [t('wins.zero_at', { name: t(cols[args.of]) }), ' ', h('b', { class: 'num ink' }, num(g.zero))]),
    label: () => args.pick == null ? t('wins.pick_row') : t('wins.apply_value', { value: num(args.pick, digits(args.pick)) }) })
}

function openSolve() {
  const v = S.data, c = v.calc, keys = ['qty', 'profit', 'hire', 'rate']
  const args = { find: 'rate', qty: c.qty, profit: c.profit == null ? 0 : Number(c.profit.toFixed(2)), hire: v.body.hire ?? 0, rate: c.avg_rate, prices: { ...v.body.prices } }
  const name = { qty: t('sheet.qty'), profit: t('pnl.profit'), hire: t('sheet.hire_day'), rate: t('sheet.rate') }
  study('solve', { w: 820, h: 460, args,
    body: (g, ask) => h('div', { class: 'halves even' },
      h('div', { role: 'radiogroup', 'aria-label': t('wins.solve') }, h('p', { class: 'dim tip' }, t('wins.solve_hint')), h('div', { class: 'solve' }, keys.map((key) => { const on = args.find === key, x = g.result[key]; return [
        h('label', { class: 'check' }, h('input', { type: 'radio', name: 'find', id: `find-${key}`, checked: on, onchange: () => ask({ ...Object.fromEntries(keys.map((q) => [q, g.result[q] ?? args[q]])), find: key }) }), name[key]),
        on ? h('span', { class: 'calc r num solved', 'data-id': `win-${key}` }, num(x, decimals(x ?? 0, 2))) : free({ path: `win-${key}`, value: x ?? args[key], digits: decimals(x ?? args[key] ?? 0, key === 'qty' ? 0 : 2), min: key === 'profit' ? null : 0, label: name[key], save: (y) => ask({ [key]: y ?? 0 }) })] })),
        g.over_loadable && h('p', { class: 'poor tip' }, t('wins.over_loadable'))),
      h('div', {}, h('p', { class: 'dim tip' }, t('sheet.fuel_price')), h('div', { class: 'solve' }, Object.keys(args.prices).map((x) => [h('span', {}, x), free({ path: `win-price-${x}`, value: args.prices[x], label: `${x} ${t('sheet.price')}`, save: (y) => ask({ prices: { ...args.prices, [x]: y } }) })]),
        h('span', { class: 'dim' }, t('pnl.days')), h('span', { class: 'calc r num' }, num(g.days, 2)), h('span', { class: 'dim' }, t('pnl.daily')), h('span', { class: 'calc r num' }, num(g.daily))))) })
}

function openSpeed() {
  const args = { pick: null }, same = (r) => args.pick?.[0] === r.ballast && args.pick?.[1] === r.laden
  study('speed', { w: 880, h: 460, args,
    then: (g, ask) => { const best = g?.rows.find((r) => r.best); if (best && !g.one_set) ask({ pick: [best.ballast, best.laden] }) },
    body: (g, ask) => {
      const most = mostOf(g.rows)
      return [g.one_set && h('div', { class: 'note' }, t('wins.one_set')), h('div', { class: 'sheet' }, h('table', { class: 'speeds', 'aria-label': t('wins.speed') }, h('thead', {}, h('tr', {}, ['sheet.ballast', 'sheet.laden'].map((x) => h('th', { scope: 'col' }, t(x))), ['pnl.days', 'pnl.bunker', 'pnl.daily', 'pnl.profit'].map((x) => h('th', { class: 'r', scope: 'col' }, t(x))), h('th', { class: 'bar-col', 'aria-hidden': 'true' }))),
        h('tbody', {}, g.rows.map((r) => { const pick = () => ask({ pick: [r.ballast, r.laden] }); return h('tr', { 'data-id': `win-${r.ballast}-${r.laden}`, 'aria-selected': same(r), onclick: pick },
          h('td', { class: 'v' }, h('button', { class: 'pick', type: 'button', 'aria-pressed': same(r), onclick: (e) => { e.stopPropagation(); pick() } }, h('b', {}, r.ballast_name))), h('td', { class: 'v' }, h('b', {}, r.laden_name), ' ', r.best && h('span', { class: 'tag good' }, t('wins.best'))),
          h('td', { class: 'v r num' }, num(r.days, 2)), h('td', { class: 'v r num' }, num(r.bunker)), h('td', { class: 'v r num' }, num(r.daily)), h('td', { class: 'v r num' }, h('b', { class: tone(r.profit) }, num(r.profit))), h('td', { class: 'v bar-col' }, midBar(r.profit, most))) }))))]
    } })
}

const FEET = [['m', 'm'], ['ft', 'ft']]
function openLoadable() {
  const v = S.data, legs = v.body.legs.filter(portWork), ship = v.body.vessel
  let got = null, failed = null, turn = 0
  const row = (key) => got?.rows.filter((r) => r.key === key) ?? []
  const ask = async () => { const mine = ++turn; try { const r = await call('analyze', { doc: v.doc, what: 'loadable', loadable: f.now.loadable }); if (mine === turn) { got = r; failed = null } } catch (e) { if (mine === turn) failed = e } if (mine === turn) paint() }
  const save = async (x, path) => { place(f.now, path, x); paint(); ask() }
  const c = (key, label, o = {}) => pair(label, f.cell({ path: `loadable/${key}`, label, save, ...o }))
  const tons = (r, name) => h('div', { class: `answer${got && r && got.by === r.key && got.tons === r.tons ? ' stops' : ''}` }, h('span', {}, name), h('span', { class: 'num' }, r?.unused || !r ? t('wins.unused') : t('wins.tons', { n: num(r.tons, 0) })), got && r && got.by === r.key && got.tons === r.tons && h('span', { class: 'tag poor' }, t('wins.stops')))
  const body = () => {
    const limits = f.now.loadable?.limits ?? []
    return [failed && h('div', { class: 'note poor', role: 'alert' }, errorText(failed)), h('div', { class: 'load-three' },
      h('section', {}, h('h3', {}, t('wins.by_space')), h('div', { class: 'form tight' }, c('space', t('wins.space'), { kind: 'select', options: [['grain', `${t('sheet.grain')} ${plain(ship.grain) || '—'}`], ['bale', `${t('sheet.bale')} ${plain(ship.bale) || '—'}`]] }), c('sf', t('wins.sf')), c('sf_unit', t('wins.unit'), { kind: 'select', options: [['m3', t('wins.m3')], ['cbf', t('wins.cbf')]] })), tons(row('space')[0], t('wins.room'))),
      h('section', {}, h('h3', {}, t('wins.by_weight')), h('div', { class: 'form tight' }, h('label', {}, h('span', {}, 'DWT'), h('span', { class: 'calc r num' }, plain(ship.dwt) || '—')), ['fuel', 'water', 'constants', 'other'].map((x) => c(x, t(`wins.less_${x}`), { ph: '0' }))), tons(row('weight')[0], t('wins.room'))),
      h('section', {}, h('header', { class: 'small-head' }, h('h3', {}, t('wins.by_draft')), h('span', { class: 'gap' }), !v.readonly && legs.length > 0 && btn(t('wins.add_limit'), () => { f.now.loadable.limits = [...limits, { id: newId(), leg: legs[0].id, draft: null, unit: 'm' }]; paint() }, 'small', { id: 'add-limit' })),
        limits.map((x) => h('div', { class: 'limit', 'data-id': x.id }, f.cell({ path: `loadable/limits/${x.id}/leg`, kind: 'select', label: t('sheet.port'), save, options: legs.map((l) => [l.id, rowName(l)]) }), f.cell({ path: `loadable/limits/${x.id}/draft`, label: t('wins.limit'), ph: t('wins.limit'), save }), f.cell({ path: `loadable/limits/${x.id}/unit`, kind: 'select', label: t('wins.unit'), save, options: FEET }), icoBtn('x', t('wins.drop_limit'), () => { f.now.loadable.limits = limits.filter((y) => y !== x); paint(); ask() }))),
        !limits.length && h('p', { class: 'dim' }, t('wins.no_limit')), row('draft').map((r) => tons(r, rowName(legs.find((l) => l.id === r.leg) ?? {})))))]
  }
  const foot = () => [h('span', {}, t('wins.can_load'), ' ', h('b', { class: 'num big-num' }, got ? t('wins.tons', { n: num(got.tons, 0) }) : '—')), h('span', { class: 'gap' }), btn(t('act.cancel'), () => me.close()), !v.readonly && btn(t('act.save'), () => run(async () => { if (await f.save()) me.close(true) }), '', { id: 'win-save' }),
    !v.readonly && btn(t('wins.to_qty'), () => run(async () => { const sets = got.sets; if (await f.save()) { await change('doc.set', { sets }); me.close(true) } }), 'main', { id: 'win-apply', disabled: !got?.sets, title: got && !got.sets && got.why ? t(got.why) : null })]
  let me = null
  const paint = () => me?.redraw(body(), foot())
  const f = editing(paint)
  f.now.loadable ??= { sf: null, sf_unit: 'm3', space: 'grain', fuel: null, water: null, constants: null, other: null, limits: [] }
  me = win({ title: t('wins.loadable'), w: 900, h: 480, body: body(), foot: foot(), dirty: f.dirty })
  ask()
}

// ---------- stock and supply ----------
/** What is left after each port needs the server, so each cell here is saved as it is written, like the sheet itself. */
function openStock() {
  const paint = () => me?.redraw(body())
  const save = async (x, path, force, old) => { await setCell(x, path, force, old); paint() }
  /** The tons and the price of a lot are one value to the server, but two cells to the person. */
  const saveLot = async (x, path, key, was, force) => {
    const v = await setCell({ qty: null, price: null, ...was, [key]: x }, path, force, was), c = v.conflicts && CLASH.get(path)
    if (c) {
      CLASH.delete(path)
      if ((c.now?.[key] ?? null) === (was?.[key] ?? null)) await setCell({ qty: null, price: null, ...c.now, [key]: x }, path, false, c.now)
      else CLASH.set(`${path}/${key}`, { now: c.now?.[key] ?? null, mine: x })
    }
    paint()
  }
  const live = (o) => { const box = cell({ value: at_(S.data.body, o.path), ro: S.data.readonly, ...o, save: o.save ?? save }); box.addEventListener('click', (e) => { if (e.target.closest('.clash')) setTimeout(paint) }); return box }
  const lot = (path, key, label) => { const now = at_(S.data.body, path); return live({ path: `${path}/${key}`, value: now?.[key] ?? null, label, ph: '—', save: (x, _, force) => saveLot(x, path, key, now, force) }) }
  const body = () => {
    const v = S.data, b = v.body, c = v.calc, fuels = c.fuels.map((f) => f.fuel), left = new Map(c.stock.legs.map((r) => [`${r.leg} ${r.fuel}`, r])), short = new Set(c.stock.short.map((r) => `${r.leg} ${r.fuel}`))
    const rob = (leg, fuel, key) => { const x = left.get(`${leg} ${fuel}`)?.[key]; return h('td', { class: `c v r num ${x < 0 ? 'poor' : ''}` }, num(x, 2)) }
    return [c.stock.short.length > 0 && h('div', { class: 'note poor' }, svg('warn', 15), h('span', {}, c.stock.short.map((r) => t('check.fuel_short', { port: rowName(b.legs.find((l) => l.id === r.leg) ?? {}), fuel: r.fuel, qty: num(r.qty, 2) })).join(' '))),
      h('div', { class: 'stock' }, h('div', { class: 'sheet' }, h('table', { class: 'supply', 'aria-label': t('wins.stock') },
        h('thead', {}, h('tr', { class: 'over' }, h('th', { colspan: 2 }), h('th', { colspan: 3, scope: 'colgroup' }, t('sheet.arrive')), h('th', { colspan: 3, scope: 'colgroup' }, t('sheet.sail'))), h('tr', {}, h('th', {}, t('sheet.port')), h('th', {}, t('sheet.fuel')), [0, 1].map(() => [h('th', { class: 'r' }, t('wins.taken')), h('th', { class: 'r' }, t('sheet.price')), h('th', { class: 'r' }, t('wins.left'))]))),
        h('tbody', {}, b.legs.map((l, n) => fuels.map((f, i) => h('tr', { class: i ? '' : 'port-top', 'data-id': `win-${l.id}-${f}` }, i ? null : h('th', { class: 'rowhead', rowspan: fuels.length, scope: 'rowgroup' }, rowName(l)), h('td', { class: `v ${short.has(`${l.id} ${f}`) ? 'poor' : ''}` }, f),
          n ? [h('td', { class: 'r num' }, lot(`legs/${l.id}/supply_in/${f}`, 'qty', `${rowName(l)} ${t('sheet.arrive')} ${f} ${t('wins.taken')}`)), h('td', { class: 'r num' }, lot(`legs/${l.id}/supply_in/${f}`, 'price', `${rowName(l)} ${t('sheet.arrive')} ${f} ${t('sheet.price')}`)), rob(l.id, f, 'in')] : h('td', { class: 'na', colspan: 3 }),
          h('td', { class: 'r num' }, lot(`legs/${l.id}/supply_out/${f}`, 'qty', `${rowName(l)} ${t('sheet.sail')} ${f} ${t('wins.taken')}`)), h('td', { class: 'r num' }, lot(`legs/${l.id}/supply_out/${f}`, 'price', `${rowName(l)} ${t('sheet.sail')} ${f} ${t('sheet.price')}`)), rob(l.id, f, 'out'))))))),
      h('div', {}, h('h3', {}, t('wins.first_stock')), h('div', { class: 'sheet' }, h('table', { 'aria-label': t('wins.first_stock') }, h('thead', {}, h('tr', {}, h('th', {}, t('sheet.fuel')), h('th', { class: 'r' }, t('wins.tons_short')), h('th', { class: 'r' }, t('sheet.price')), h('th', { class: 'r' }, t('wins.average')))),
        h('tbody', {}, fuels.map((f) => h('tr', { 'data-id': `win-start-${f}` }, h('td', { class: 'v' }, f), h('td', { class: 'r num' }, lot(`stock/start/${f}`, 'qty', `${f} ${t('wins.first_stock')}`)), h('td', { class: 'r num' }, lot(`stock/start/${f}`, 'price', `${f} ${t('sheet.price')}`)), h('td', { class: 'c v r num' }, num(c.stock.price?.[f]))))))),
        h('h3', {}, t('wins.how')), h('div', { class: 'lines', role: 'radiogroup', 'aria-label': t('wins.how') }, ['average', 'fifo', 'supply_first'].map((x) => h('label', {}, h('span', { class: 'check' }, h('input', { type: 'radio', name: 'how', id: `how-${x}`, checked: b.stock.how === x, disabled: v.readonly, onchange: () => save(x, 'stock/how').catch(sayError) }), t(`wins.${x}`)), h('span', { class: 'num' }, num(c.stock.methods?.[x]))))),
        h('label', { class: 'check use' }, h('input', { type: 'checkbox', id: 'use-stock', checked: b.stock.use, disabled: v.readonly, onchange: (e) => save(e.target.checked, 'stock/use').catch(sayError) }), t('wins.use_stock'))))]
  }
  const me = win({ title: t('wins.stock'), w: 1100, h: 660, body: body(), foot: [h('span', { class: 'dim' }, t('wins.saved_as_written')), h('span', { class: 'gap' }), btn(t('act.close'), () => me.close(), 'main')] })
}

// ---------- port charges ----------
const CHARGE_ITEMS = ['pilot', 'tug', 'dues', 'agency', 'rest']
const inMain = (m, body) => m == null ? 0 : m.v * (m.cur ? body.rates?.[m.cur]?.rate ?? 0 : 1)
function openCharge(leg = null, kept = null) {
  const list = S.data.body.legs.slice(1)
  if (!list.length) return say(t('wins.no_ports'))
  let on = list.some((l) => l.id === leg) ? leg : list[0].id, toll = null, tollFailed = null, turn = 0
  const at = () => `legs/${on}/charge`
  const total = (c, b) => c.mode === 'items' ? c.items.reduce((a, x) => a + inMain(x.amount, b), 0) : inMain(c.one, b)
  const legNow = (f) => f.now.legs.find((l) => l.id === on)
  const askToll = async (f) => {
    const c = f.at(at()), mine = ++turn
    toll = tollFailed = null
    if (!c.toll) return
    try { const r = await call('analyze', { doc: S.data.doc, what: 'toll', leg: on, toll: c.toll }); if (mine === turn) toll = r } catch (e) { if (mine === turn) tollFailed = e }
    if (mine === turn) f.repaint()
  }
  const setMode = (f, mode) => { const c = f.at(at()); c.mode = mode; if (mode === 'items' && !c.items.length) c.items = CHARGE_ITEMS.map((x) => ({ id: newId(), name: t(`wins.item_${x}`), amount: null })); f.repaint() }
  const setToll = (f, on_) => { const canal = canalKey(legNow(f).port) ?? CANALS.find((x) => (legNow(f).port ?? '').toLowerCase().includes(x)), kept_ = S.meta.settings.tolls?.[canal]; f.at(at()).toll = on_ ? { steps: kept_?.steps ?? [{ to: null, rate: null }], tons: null, sdr: kept_?.sdr ?? null, extra: null } : null; f.repaint(); askToll(f) }
  const tollPart = (f, c) => {
    const x = c.toll, again_ = async () => { f.repaint(); await askToll(f) }, path = `${at()}/toll`
    const one = (key, o = {}) => cell({ path: `win-toll-${key}`, value: x[key], label: t(`wins.toll_${key}`), cls: 'boxed', ...o, save: (y) => { x[key] = y; return again_() } })
    return h('div', { class: 'toll' }, CLASH.has(path) && h('div', { class: 'note wraps', role: 'alert', 'data-id': path }, h('span', {}, t('clash.toll')), h('span', { class: 'gap' }), btn(t('why.theirs'), () => { CLASH.delete(path); f.at(at()).toll = structuredClone(f.old(path)); again_() }, 'small'), btn(t('act.keep_mine'), () => { CLASH.delete(path); f.repaint() }, 'small main')), h('div', { class: 'sheet' }, h('table', { 'aria-label': t('wins.toll') }, h('thead', {}, h('tr', {}, ['toll_to', 'toll_rate', 'tons_short', 'toll_amount'].map((key) => h('th', { class: 'r', scope: 'col' }, t(`wins.${key}`))), h('th', { 'aria-label': t('act.more') }))),
      h('tbody', {}, x.steps.map((s, n) => h('tr', { 'data-id': `win-step-${n}` }, h('td', { class: 'r num' }, n === x.steps.length - 1 ? h('span', { class: 'calc r' }, t('sheet.rest')) : cell({ path: `win-to-${n}`, value: s.to, label: `${t('wins.toll_to')} ${n + 1}`, save: (y) => { s.to = y; return again_() } })), h('td', { class: 'r num' }, cell({ path: `win-rate-${n}`, value: s.rate, label: `${t('wins.toll_rate')} ${n + 1}`, save: (y) => { s.rate = y; return again_() } })),
        h('td', { class: 'c v r num' }, num(toll?.rows[n]?.tons, 0)), h('td', { class: 'c v r num' }, num(toll?.rows[n]?.amount)), h('td', { class: 'act' }, icoBtn('x', t('wins.drop_toll', { n: n + 1 }), () => { x.steps.splice(n, 1); x.steps.at(-1).to = null; again_() }, { disabled: x.steps.length < 2 }))))))),
      btn(t('wins.add_toll'), () => { x.steps.splice(-1, 0, { to: null, rate: null }); f.repaint() }, 'small'),
      h('div', { class: 'form cols3' }, pair(t('wins.toll_tons'), one('tons', { ph: toll ? plain(toll.tons) : '' })), pair(t('wins.toll_sdr'), one('sdr')), pair(t('wins.toll_extra'), one('extra', { ph: '0' }))),
      h('p', { class: tollFailed ? 'poor' : 'dim' }, tollFailed ? errorText(tollFailed) : toll ? t(`wins.tons_from_${toll.tons_from}`) : ''),
      h('div', { class: 'total-line' }, h('span', {}, t('wins.toll')), h('b', { class: 'num' }, num(toll?.total))))
  }
  const right = (f) => {
    const l = legNow(f), c = l.charge, p = at()
    const items = () => h('div', { class: 'sheet' }, h('table', { 'aria-label': t('wins.items') }, h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('wins.item')), h('th', { class: 'r', scope: 'col' }, t('sheet.amount')), h('th', { 'aria-label': t('act.more') }))),
      h('tbody', {}, c.items.map((x) => h('tr', { 'data-id': x.id }, h('td', {}, f.cell({ path: `${p}/items/${x.id}/name`, kind: 'text', label: t('wins.item'), cls: '' })), h('td', { class: 'r num amount' }, f.money({ path: `${p}/items/${x.id}/amount`, label: x.name || t('wins.item'), cls: '' })), h('td', { class: 'act' }, icoBtn('x', t('wins.drop_item', { name: x.name }), () => { c.items = c.items.filter((y) => y !== x); f.repaint() })))))))
    return [h('div', { class: 'bar' }, h('b', {}, rowName(l)), h('span', { class: 'dim' }, t(`leg.${l.type}`)), h('span', { class: 'gap' }), h('button', { class: 'btn small quiet', type: 'button', id: 'past-charges', 'aria-haspopup': 'menu', onclick: (e) => pastCharges(e.currentTarget, l, (m) => { c.mode = 'one'; c.one = m; f.repaint() }) }, t('wins.past')),
      h('button', { class: 'btn small quiet', type: 'button', id: 'read-charge', onclick: () => { const back = f.keep, mine = on; openReader({ kind: 'charge', doc: S.data.doc, leg: on, done: (read) => { if (read) { const to = back.now.legs.find((x) => x.id === mine).charge; Object.assign(to, read, read.items ? { items: read.items.map((x) => ({ ...x, id: newId() })), mode: 'items' } : {}) } openCharge(mine, back) }, back: () => openCharge(mine, back) }) } }, svg('file', 14), t('wins.read_charge'))),
      h('div', { class: 'bar' }, tabbar([['one', t('wins.one_sum'), { id: 'charge-one' }], ['items', t('wins.items'), { id: 'charge-items' }]], c.mode, (mode) => setMode(f, mode)), l.type === 'canal' && h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'use-toll', checked: !!c.toll, onchange: (e) => setToll(f, e.target.checked) }), t('wins.toll')), h('span', { class: 'gap' }), btn(t('sheet.currencies'), () => { const back = f.keep, mine = on; openCurrency(() => openCharge(mine, back)) }, 'small quiet')),
      c.mode === 'one' ? h('div', { class: 'form' }, pair(t('sheet.charge'), f.money({ path: `${p}/one`, label: t('sheet.charge') }))) : [items(), btn(t('wins.add_item'), () => { c.items = [...c.items, { id: newId(), name: '', amount: null }]; f.repaint(); [...document.querySelectorAll('#win .main-side td:first-child .in')].at(-1)?.focus() }, 'small', { id: 'add-item' })],
      c.toll && tollPart(f, c),
      h('div', { class: 'total-line' }, h('span', {}, t('wins.total', { cur: f.now.currency })), h('b', { class: 'num' }, num(total(c, f.now) + (toll?.total ?? 0)))),
      h('div', { class: 'form' }, pair(t('wins.agent'), f.cell({ path: `${p}/agent`, kind: 'text', label: t('wins.agent') })), pair(t('sheet.note'), f.cell({ path: `${p}/note`, kind: 'text', most: 400, label: t('sheet.note') })))]
  }
  const { f, me } = editWindow({ title: t('pnl.charge'), w: 900, h: 620, kept, body: (g) => split(t('sheet.port'), g.now.legs.slice(1).map((l) => [l.id, rowName(l), num(total(l.charge, g.now), 0)]), on, (id) => { on = id; toll = null; g.repaint(); askToll(g) }, right(g)) })
  f.repaint = () => me.redraw([split(t('sheet.port'), f.now.legs.slice(1).map((l) => [l.id, rowName(l), num(total(l.charge, f.now), 0)]), on, (id) => { on = id; toll = null; f.repaint(); askToll(f) }, right(f))])
  askToll(f)
}
async function pastCharges(anchor, leg, take) {
  let rows
  try { rows = (await call('charges.past', { port: leg.port, doc: S.data.doc })).rows } catch (e) { return sayError(e) }
  if (!anchor.isConnected) return
  menu(anchor, rows.length ? rows.map((r) => [h('span', { class: 'past' }, h('b', { class: 'num' }, `${num(r.amount)} ${r.currency}`), h('small', { class: 'dim' }, [day(r.at), r.from || r.vessel, r.dwt && `${plain(r.dwt)} DWT`].filter(Boolean).join(' · ')), r.done && h('span', { class: 'tag good' }, t('status.done'))),
    () => { const cur = r.currency === S.data.body.currency ? null : r.currency; if (cur && !S.data.body.rates?.[cur]) return say(t('bad.no_currency'), { error: true }); take({ v: r.amount, cur }) }]) : [h('p', { class: 'dim pad' }, t('wins.no_past'))])
}

// ---------- the other running costs ----------
function openCosts(key = 'comm') {
  let on = { tax: 'comm', hold: 'other' }[key] ?? key, repaint = () => {}
  const v = S.data, relet = v.kind === 'relet', cargo = v.body.cargo, ports_ = v.body.legs.filter(portWork), e = v.calc.expenses
  const table = (heads, rows) => h('div', { class: 'sheet' }, h('table', {}, h('thead', {}, h('tr', {}, heads.map(([text, c]) => h('th', { class: c, scope: 'col' }, text)))), h('tbody', {}, rows)))
  const rateRow = (f, c, side) => { const p = `cargo/${c.id}${side ? '/out' : ''}`, calc = side ? v.calc.cargo[c.id]?.out : v.calc.cargo[c.id]; return h('tr', { 'data-id': `win-${c.id}${side}` }, h('td', { class: 'v' }, [cargoName(c), side && t('sheet.give')].filter(Boolean).join(' · ')), ['address', 'broker', 'tax'].map((x) => [h('td', { class: 'r num' }, f.cell({ path: `${p}/${x}`, kind: 'pct', ph: '0%', cls: '', label: `${cargoName(c)} ${t(`pnl.${x}`)}` })), h('td', { class: 'c v r num' }, num(calc?.[x]))])) }
  const parts_ = {
    comm: (f) => table([[t('sheet.cargo')], ...['address', 'broker', 'tax'].flatMap((x) => [[t(`pnl.${x}`), 'r'], [t('sheet.amount'), 'r']])], cargo.flatMap((c) => [rateRow(f, c, ''), relet && c.out && rateRow(f, c, 'out')])),
    laytime: (f) => v.kind === 'relet' ? table([[t('sheet.cargo')], [t('pnl.dem'), 'r'], [t('pnl.des'), 'r']], cargo.flatMap((c) => ['', '/out'].map((s) => h('tr', { 'data-id': `win-${c.id}${s}` }, h('td', { class: 'v' }, `${cargoName(c)} · ${t(s ? 'sheet.give' : 'sheet.get')}`), ['dem', 'des'].map((x) => h('td', { class: 'r num' }, f.money({ path: `cargo/${c.id}${s}/${x}`, cls: '', label: t(`pnl.${x}`) }))))))) :
      [h('p', { class: 'dim tip' }, t('wins.laytime_hint')), table([[t('sheet.port')], [t('pnl.dem'), 'r'], [t('pnl.des'), 'r']], ports_.map((l) => h('tr', { 'data-id': `win-${l.id}` }, h('td', { class: 'v' }, rowName(l)), ['dem', 'des'].map((x) => h('td', { class: 'r num' }, f.money({ path: `legs/${l.id}/${x}`, cls: '', label: `${rowName(l)} ${t(`pnl.${x}`)}` }))))))],
    liner: (f) => table([[t('sheet.cargo')], [t('wins.by'), ''], [t('sheet.amount'), 'r'], [t('pnl.liner'), 'r']], cargo.flatMap((c) => ['', ...(relet && c.out ? ['/out'] : [])].map((s) => h('tr', { 'data-id': `win-${c.id}${s}` }, h('td', { class: 'v' }, [cargoName(c), s && t('sheet.give')].filter(Boolean).join(' · ')), h('td', {}, f.cell({ path: `cargo/${c.id}${s}/liner_by`, kind: 'select', cls: '', label: t('wins.by'), options: [['sum', t('wins.one_sum')], ['mt', t('wins.per_ton')]] })), h('td', { class: 'r num' }, f.money({ path: `cargo/${c.id}${s}/liner`, cls: '', label: t('pnl.liner') })), h('td', { class: 'c v r num' }, num(s ? v.calc.cargo[c.id]?.out?.liner : v.calc.cargo[c.id]?.liner)))))),
    comms: (f) => h('div', { class: 'form' }, pair(t('wins.by'), f.cell({ path: 'comms/by', kind: 'select', label: t('wins.by'), options: [['sum', t('wins.one_sum')], ['month', t('wins.per_30')], ['calendar', t('wins.calendar')]] })), pair(t('sheet.amount'), f.money({ path: 'comms/amount', label: t('sheet.amount') })), f.at('comms/by') === 'calendar' && v.body.start == null && h('p', { class: 'poor' }, t('bad.start_first')), h('div', { class: 'total-line' }, h('span', {}, t('wins.saved_now')), h('b', { class: 'num' }, num(e.comms)))),
    other: (f) => {
      const rows = f.now.other ?? []
      return [v.kind !== 'relet' && h('div', { class: 'form cols2' }, ['hold', 'ballast_bonus', 'routing', 'emission'].map((x) => pair(t(`pnl.${x}`), f.money({ path: x, label: t(`pnl.${x}`) })))), h('header', { class: 'small-head' }, h('h3', {}, t('wins.other_rows')), h('span', { class: 'gap' }), btn(t('act.add'), () => { f.now.other = [...rows, { id: newId(), name: '', amount: null, side: 'out' }]; repaint(f); [...document.querySelectorAll('#win .main-side td:first-child .in')].at(-1)?.focus() }, 'small', { id: 'add-other' })),
        rows.length ? table([[t('wins.item')], [t('wins.side')], [t('sheet.amount'), 'r'], ['']], rows.map((x) => h('tr', { 'data-id': x.id }, h('td', {}, f.cell({ path: `other/${x.id}/name`, kind: 'text', cls: '', label: t('wins.item') })), h('td', {}, f.cell({ path: `other/${x.id}/side`, kind: 'select', cls: '', label: t('wins.side'), options: [['out', t('wins.goes_out')], ['in', t('wins.comes_in')]] })), h('td', { class: 'r num amount' }, f.money({ path: `other/${x.id}/amount`, cls: '', label: x.name || t('sheet.amount') })), h('td', { class: 'act' }, icoBtn('x', t('wins.drop_item', { name: x.name }), () => { f.now.other = rows.filter((y) => y !== x); repaint(f) }))))) : h('p', { class: 'dim' }, t('wins.no_other'))]
    },
  }
  const sides = v.kind === 'tc' ? ['comms', 'other'] : v.kind === 'relet' ? ['comm', 'laytime', 'liner', 'other'] : ['comm', 'laytime', 'liner', 'comms', 'other']
  if (!sides.includes(on)) on = sides[0]
  const body = (f) => split(t('pnl.opex'), sides.map((x) => [x, t(`wins.cost_${x}`)]), on, (x) => { on = x; repaint(f) }, parts_[on](f))
  const { me } = editWindow({ title: t('wins.costs'), w: 900, h: 480, body })
  repaint = (f) => me.redraw([body(f)])
}

// ---------- one cargo ----------
function openCargo(id) {
  const c0 = S.data.body.cargo.find((c) => c.id === id), p = `cargo/${id}`, relet = S.data.kind === 'relet'
  const body = (f) => {
    const linked = (type) => [[null, t('wins.no_link')], ...f.now.legs.filter((l) => l.type === type).map((l, n) => [l.id, `${n + 1}. ${rowName(l)}`])], text = (key, label, o = {}) => pair(label, f.cell({ path: `${p}/${key}`, label, kind: 'text', ...o }))
    return h('div', { class: 'form cols2' }, text('account', t('sheet.account')), text('name', t('sheet.cargo')), text('qty', t('sheet.qty'), { kind: 'num' }), text('unit', t('wins.unit'), { most: 10, list: suggest(async () => ['MT', 'CBM', 'LT'], (x) => [x]) }),
      text('leg_load', t('sheet.load'), { kind: 'select', options: linked('load') }), text('leg_discharge', t('sheet.discharge'), { kind: 'select', options: linked('discharge') }), text('terms_text', t('wins.terms_text')),
      ['', ...(relet ? ['/out'] : [])].map((s) => { const side = relet ? ` · ${t(s ? 'sheet.give' : 'sheet.get')}` : ''; return [pair(`${t('pnl.liner')}${side}`, f.money({ path: `${p}${s}/liner`, label: t('pnl.liner') + side })), pair(`${t('wins.by')}${side}`, f.cell({ path: `${p}${s}/liner_by`, kind: 'select', label: t('wins.by') + side, options: [['sum', t('wins.one_sum')], ['mt', t('wins.per_ton')]] })),
        relet && ['dem', 'des'].map((x) => pair(t(`pnl.${x}`) + side, f.money({ path: `${p}${s}/${x}`, label: t(`pnl.${x}`) + side })))] }))
  }
  editWindow({ title: cargoName(c0), w: 720, h: relet ? 480 : 380, body })
}
function openCargoSplit(id) {
  const c = S.data.body.cargo.find((x) => x.id === id)
  const got = { port: '', qty: null }
  const send = () => run(async () => {
    if (!got.port || got.qty == null) return say(t(got.port ? 'bad.empty' : 'bad.name'), { error: true })
    if (!(got.qty > 0 && got.qty < c.qty)) return say(t('bad.range'), { error: true })
    await change('doc.split', { cargo: id, port: got.port, qty: got.qty })
    me.close(true)
  })
  const me = win({ title: t('wins.split'), w: 460, h: 270, cls: 'fits', dirty: () => !!got.port || got.qty != null, body: h('div', { class: 'form' }, h('p', { class: 'dim' }, t('wins.split_hint', { cargo: cargoName(c), qty: plain(c.qty), unit: c.unit ?? 'MT' })), pair(t('wins.new_port'), free({ path: 'win-port', value: '', kind: 'text', label: t('wins.new_port'), list: ports, save: async (x) => { got.port = x } })), pair(t('wins.move_qty'), free({ path: 'win-qty', value: null, label: t('wins.move_qty'), save: async (x) => { got.qty = x } }))),
    foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => me.close()), btn(t('wins.split'), send, 'main', { id: 'win-apply' })] })
}

// ---------- all options at once ----------
function openSetAll() {
  const v = S.data, b = v.body, e = v.estimate, c = b.cargo[0] ?? {}, on = new Set(), charges = b.legs.slice(1).filter((l) => l.port)
  const vals = { hire: b.hire, hire_comm: b.hire_comm, rate: c.rate, address: c.address, broker: c.broker, comms: b.comms?.amount ?? null, hold: b.hold ?? null }
  for (const f of v.calc.fuels) vals[`prices/${f.fuel}`] = b.prices[f.fuel] ?? null
  for (const l of charges) vals[`charge/${l.port}`] = v.calc.legs[l.id]?.charge ?? null
  let rows = e.options.map((o) => ({ id: o.id, name: o.name, before: o.profit, after: null })), failed = null, turn = 0
  const values = () => { const out = {}; for (const key of on) { const [a, ...rest] = key.split('/'); if (rest.length) (out[a] ??= {})[rest.join('/')] = vals[key]; else out[a] = vals[key] } return out }
  const send = (dry) => call('options.set_all', { estimate_id: e.id, values: values(), dry })
  const ask = async () => { const mine = ++turn; if (!on.size) { rows = rows.map((r) => ({ ...r, after: null })); return paint() } try { const r = await send(true); if (mine === turn) { rows = r.rows; failed = null } } catch (x) { if (mine === turn) failed = x } if (mine === turn) paint() }
  const name = (key) => key.startsWith('prices/') ? key.slice(7) : key.startsWith('charge/') ? key.slice(7) : { hire: t('sheet.hire_day'), hire_comm: t('sheet.hire_comm'), rate: t('sheet.rate') }[key] ?? t(`pnl.${key}`)
  const line = (key) => h('div', { class: 'all-row' }, h('label', { class: 'check' }, h('input', { type: 'checkbox', id: `all-${key}`, checked: on.has(key), onchange: (x) => { on[x.target.checked ? 'add' : 'delete'](key); ask() } }), name(key)), (['comms', 'hold'].includes(key) ? money : cell)({ path: `win-${key}`, value: vals[key], kind: ['hire_comm', 'address', 'broker'].includes(key) ? 'pct' : 'num', label: name(key), cls: 'boxed', save: async (x) => { vals[key] = x; on.add(key); await ask() } }))
  const group = (title, keys) => keys.length > 0 && [h('h3', {}, title), keys.map(line)]
  const body = () => [h('div', { class: 'halves even' }, h('div', { class: 'every' }, group(t('pnl.hire'), ['hire', 'hire_comm']), group(t('pnl.freight'), ['rate', 'address', 'broker']), group(t('sheet.fuel_price'), Object.keys(vals).filter((x) => x.startsWith('prices/'))), group(t('pnl.charge'), Object.keys(vals).filter((x) => x.startsWith('charge/'))), group(t('pnl.other'), ['comms', 'hold'])),
    h('div', { class: 'stay' }, failed && h('div', { class: 'note poor', role: 'alert' }, errorText(failed)), h('div', { class: 'sheet' }, h('table', { 'aria-label': t('wins.profits') }, h('thead', {}, h('tr', {}, h('th', { scope: 'col' }, t('sheet.option')), h('th', { class: 'r', scope: 'col' }, t('wins.before')), h('th', { class: 'r', scope: 'col' }, t('wins.after')))), h('tbody', {}, rows.map((r) => h('tr', {}, h('td', { class: 'v' }, r.name), h('td', { class: 'v r num dim' }, num(r.before)), h('td', { class: 'v r num' }, h('b', { class: tone(r.after) }, num(r.after))))))))))]
  const foot = () => [h('span', { class: 'dim' }, on.size ? '' : t('wins.check_first')), h('span', { class: 'gap' }), btn(t('act.cancel'), () => me.close()), btn(t('wins.set_n', { n: rows.length }), () => run(async () => {
    const r = await send(false)
    me.close(true)
    await refresh()
    say(t('note.saved_all', { n: r.rows.length }), { act: [t('act.undo'), () => run(async () => { await call('options.unset_all', { batch: r.batch }); await refresh() })], ms: 10000 })
  }), 'main', { id: 'win-apply', disabled: !on.size || !!failed })]
  const paint = () => me.redraw(body(), foot())
  const me = win({ title: t('wins.set_all'), w: 820, h: 560, body: body(), foot: foot(), dirty: () => on.size > 0 })
}

// ---------- currencies ----------
const MONEYS = ['USD', 'EUR', 'KRW', 'JPY', 'CNY', 'GBP', 'SGD', 'HKD', 'NOK', 'DKK', 'SEK', 'CHF', 'AUD', 'NZD', 'CAD', 'BRL', 'INR', 'IDR', 'MYR', 'THB', 'PHP', 'TRY', 'ZAR', 'PLN']
function openCurrency(after = null) {
  const back = typeof after === 'function' ? after : null
  let to = null, me = null
  const paint = () => me?.redraw(body(), foot())
  const f = editing(paint)
  const today = (cur, b) => run(async () => { b.prepend(spin()); try { const r = await call('fx', { from: cur, to: f.now.currency }); f.now.rates[cur] = { rate: r.rate, date: r.date, by: 'day' }; if (r.kept) say(t('wins.fx_kept', { date: r.date })) } finally { paint() } })
  const swap = (how) => run(async () => { if (f.dirty() && !await f.save()) return; await change('doc.currency', { to, how }); me.close(true) })
  const body = () => {
    const b = f.now, subs = Object.keys(b.rates ?? {}).filter((x) => b.rates[x]), rest = MONEYS.filter((x) => x !== b.currency && !subs.includes(x))
    return [h('div', { class: 'form' }, pair(t('wins.main_currency'), h('select', { class: 'field', id: 'main-currency', disabled: isMark(S.data), onchange: (e) => { to = e.target.value === b.currency ? null : e.target.value; paint() } }, [...new Set([b.currency, ...MONEYS])].map((x) => h('option', { value: x, selected: x === (to ?? b.currency) }, x))))),
      to && h('div', { class: 'note wraps' }, h('span', {}, t('wins.swap', { to })), h('span', { class: 'gap' }), btn(t('wins.swap_keep'), () => swap('keep'), 'small'), btn(t('wins.swap_convert'), () => swap('convert'), 'small', { disabled: !subs.includes(to), title: subs.includes(to) ? null : t('bad.no_currency') })),
      h('h3', {}, t('wins.sub_currency')),
      subs.map((x) => h('div', { class: 'fx', 'data-id': `win-${x}` }, h('span', { class: 'num' }, `1 ${x} =`), f.cell({ path: `rates/${x}/rate`, label: t('wins.rate_of', { cur: x }), save: async (y, path) => { if (!(y > 0)) throw new Error('bad.rate'); f.now.rates[x] = { rate: y, date: null, by: 'hand' }; paint() } }), h('span', { class: 'num' }, b.currency), btn(t('wins.fx_today'), (e) => today(x, e.currentTarget), 'small', { id: `fx-${x}` }), icoBtn('x', t('wins.drop_item', { name: x }), () => { f.now.rates[x] = null; paint() }), h('small', { class: 'dim' }, b.rates[x].date ? t('wins.fx_date', { date: b.rates[x].date }) : ''))),
      !subs.length && h('p', { class: 'dim' }, t('wins.no_sub')),
      subs.length < 6 && menuBtn(t('wins.add_currency'), () => rest.map((x) => [x, () => { f.now.rates = { ...f.now.rates, [x]: { rate: null, date: null, by: 'hand' } }; paint(); document.querySelector(`#win [data-id="rates/${x}/rate"] .in`)?.focus() }]), 'small gap-top', { id: 'add-currency' })]
  }
  const save = () => run(async () => {
    if (Object.values(f.now.rates ?? {}).some((x) => x && !(x.rate > 0))) return say(t('bad.rate'), { error: true })
    if (await f.save()) me.close(true)
  })
  const foot = () => [h('span', { class: 'gap' }), btn(t('act.cancel'), () => me.close()), btn(t('act.save'), save, 'main', { id: 'win-apply' })]
  me = win({ title: t('sheet.currencies'), w: 480, h: 400, body: body(), foot: foot(), dirty: f.dirty, closed: (gone) => { if (!gone) back?.() } })
}

// ---------- to a voyage ----------
/** Hands an option over as a voyage: what is estimated now stays as its first estimate. */
async function openStart(optionId) {
  const v = S.data?.doc === `option:${optionId}` ? S.data : await call('options.get', { id: optionId }).catch(sayError)
  if (!v?.body) return
  const c = v.body.cargo[0], no = h('input', { class: 'field broad', id: 'voyage-no', maxlength: 40, placeholder: t('wins.no_ph'), 'aria-label': t('wins.no'), autocomplete: 'off' })
  const send = () => run(async () => {
    if (!no.value.trim()) { say(t('wins.no_first'), { error: true }); return no.focus() }
    const got = await call('voyages.start', { option_id: optionId, no: no.value.trim() })
    me.close(true)
    await meta()
    await go(`voyages/${got.voyage.id}/legs`, { data: got })
    if (got.same) say(t('wins.no_same'))
  })
  no.addEventListener('keydown', (e) => { if (e.key === 'Enter' && !e.isComposing) { e.preventDefault(); send() } })
  const row = (label, x, cls = '') => h('div', {}, h('span', { class: 'dim' }, label), h('span', { class: cls }, x))
  const me = win({ title: t('sheet.start'), w: 480, h: 360, cls: 'fits', dirty: () => !!no.value, body: [h('label', { class: 'stack' }, h('span', { class: 'dim' }, t('wins.no')), no),
    h('div', { class: 'lines gap-top' }, row(t('sheet.ship'), v.body.vessel.name || '—'), c && row(t('sheet.cargo'), `${cargoName(c)} ${plain(c.qty)} ${c.unit ?? 'MT'}`), h('div', { class: 'earn' }, h('span', {}, t('wins.first_profit'), ' ', h('span', { class: 'dim' }, v.body.currency)), h('span', { class: `num ${tone(v.calc.profit)}` }, num(v.calc.profit)))),
    h('p', { class: 'dim tip' }, t('wins.start_hint'))], foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => me.close()), btn(t('sheet.start'), send, 'main', { id: 'win-apply' })] })
}

// ---------- reading a text ----------
const base64 = (file) => new Promise((done, no) => { const r = new FileReader(); r.onload = () => done(String(r.result).split(',')[1] ?? ''); r.onerror = () => no(new Error('error.file_kind')); r.readAsDataURL(file) })
/**
 * Reads a pasted text or a file and offers what it found. `kind`: cargo · vessel · charge · record.
 * `done` gets the ship, the charge or the View that came out of it. Without it a cargo opens as a new estimate. `back` runs when it is closed unused.
 */
function openReader({ kind, doc = null, leg = null, done = null, back = null }) {
  let text = '', file = null, got = null, working = false, hot = null, applied = false, dead = false
  const legs = kind === 'record' ? (S.data?.body?.legs ?? []) : []
  const labelOf = (it) => typeof raw(it.label_key) === 'string' ? t(it.label_key) : it.key
  const spot = (it) => { if (!it.quote) return null; if (it.at && got.text.slice(...it.at) === it.quote) return it.at; const n = got.text.indexOf(it.quote); return n < 0 ? null : [n, n + it.quote.length] }
  const pick = async (f) => {
    if (!f) return
    if (f.size > 10 * 1024 * 1024) return say(t('error.too_big'), { error: true })
    if (!/\.(pdf|png|jpe?g|txt|eml|md|csv)$/i.test(f.name) && !/^text\//.test(f.type)) return say(t('error.file_kind'), { error: true })
    file = f
    paint()
  }
  /** Not one of the presses of `run`: the person may close this and go on while it reads. */
  const read = async () => {
    if (working) return
    if (!text.trim() && !file) { say(t('error.nothing'), { error: true }); return }
    if (text.length > 40000) return say(t('error.too_long'), { error: true })
    working = true
    paint()
    try {
      const r = await call('read', { kind, text: text || undefined, file: file ? { name: file.name, data: await base64(file) } : undefined, doc: doc ?? undefined, leg: leg ?? undefined })
      if (dead) return
      got = { ...r, items: r.items.map((x) => ({ ...x })) }
      if (!got.items.length) { say(t('error.nothing_found'), { error: true }); got = null }
    } catch (e) { if (!dead) sayError(e) } finally { working = false; if (!dead) paint() }
  }
  const chosen = () => got.items.filter((x) => x.on), homeless = () => chosen().some((x) => kind === 'record' && !x.leg)
  const apply = () => run(async () => {
    const items = chosen()
    if (homeless()) return say(t('read.pick_port'), { error: true })
    const r = await call('read.apply', { kind, items, ...(kind === 'cargo' ? { estimate_id: null } : {}), ...(doc ? { doc } : {}) })
    applied = true
    me.close(true)
    if (done) return done(kind === 'vessel' ? r.vessel : kind === 'charge' ? r.charge : r)
    if (r.estimate) { await meta(); go(`estimates/${r.estimate.id}/${r.doc.split(':')[1]}`, { data: r }) }
  })
  const marked = () => {
    const spots = got.items.map((it, n) => ({ it, n, at: spot(it) })).filter((x) => x.at).sort((a, b) => a.at[0] - b.at[0]), out = []
    let from = 0
    for (const { it, n, at } of spots) { if (at[0] < from) continue; out.push(got.text.slice(from, at[0]), h('mark', { class: hot === n ? 'hot' : it.on ? '' : 'off', id: `quote-${n}` }, got.text.slice(...at))); from = at[1] }
    return [...out, got.text.slice(from)]
  }
  const warm = (n) => { hot = n; paint(); byId(`quote-${n}`)?.scrollIntoView({ block: 'nearest' }) }
  const itemRow = (it, n) => h('div', { class: `found-row${hot === n ? ' hot' : ''}`, 'data-id': `item-${n}`, onclick: (e) => { if (!e.target.closest('input, select')) warm(n) } },
    h('input', { type: 'checkbox', checked: it.on, 'aria-label': `${labelOf(it)} ${local(it.shown)}`, onchange: (e) => { it.on = e.target.checked; warm(n) }, onfocus: () => { if (hot !== n) warm(n) } }), h('span', { class: 'dim' }, labelOf(it)),
    h('span', { class: 'val' }, h('b', { class: 'num' }, typeof it.value === 'number' ? local(it.shown) : it.shown), it.old != null && it.old !== '' && h('small', { class: 'dim num' }, t('read.was', { old: typeof it.old === 'number' ? plain(it.old) : String(it.old?.v ?? it.old) }))),
    kind === 'record' && !it.leg && h('select', { class: 'field', 'aria-label': t('read.which_port'), onchange: (e) => { it.leg = e.target.value || null; paint() } }, h('option', { value: '' }, t('read.which_port')), legs.map((l) => h('option', { value: l.id }, rowName(l)))))
  const body = () => {
    if (got) return h('div', { class: 'reader' }, h('div', { class: 'source', tabindex: 0, role: 'region', 'aria-label': t('read.source') }, got.text ? marked() : h('p', { class: 'dim' }, file?.name)),
      h('div', { class: 'found' }, got.by === 'rule' && h('div', { class: 'note' }, svg('warn', 15), t('read.by_rule')), got.total && !got.total.same && h('div', { class: 'note poor' }, svg('warn', 15), t('read.total_differs', { sum: num(got.total.sum), written: num(got.total.written) })), (got.groups?.length ? got.groups : [{ id: null }]).map((g) => { const items = got.items.map((x, n) => [x, n]).filter(([x]) => g.id == null || x.group === g.id); return items.length > 0 && h('section', {}, g.name && h('h3', {}, g.name), items.map(([x, n]) => itemRow(x, n))) }), got.missed > 0 && h('p', { class: 'dim tip' }, t('read.missed', { n: got.missed }))))
    const input = h('input', { type: 'file', id: 'read-file', class: 'sr', 'aria-label': t('read.file'), accept: '.pdf,.png,.jpg,.jpeg,.txt,.eml,.md,.csv', onchange: (e) => pick(e.target.files[0]) })
    return h('div', { class: 'writer', ondragover: (e) => e.preventDefault(), ondrop: (e) => { e.preventDefault(); pick(e.dataTransfer.files[0]) } },
      h('textarea', { class: 'field broad', id: 'read-text', value: text, readOnly: working, placeholder: t(`read.ph_${kind}`), 'aria-label': t('read.source'), oninput: (e) => { text = e.target.value } }),
      h('div', { class: 'bar flat' }, input, h('button', { class: 'btn', type: 'button', disabled: working, onclick: () => input.click() }, svg('file', 15), t('read.file')), file && h('span', { class: 'tag' }, h('span', { class: 'clip' }, file.name), icoBtn('x', t('read.drop_file'), () => { file = null; paint() }, { class: 'icon tight' })), h('span', { class: 'dim' }, t('read.sends'))))
  }
  const foot = () => got ? [btn(t('read.again'), () => { got = null; hot = null; paint() }, 'quiet'), h('span', { class: 'gap' }), btn(t('act.cancel'), () => me.close()), btn(t(kind === 'cargo' ? 'read.make' : 'read.put', { n: chosen().length }), apply, 'main', { id: 'win-apply', disabled: !chosen().length })]
    : [h('span', { class: 'gap' }), btn(t('act.cancel'), () => me.close()), h('button', { class: 'btn main', type: 'button', id: 'read-now', disabled: working, onclick: read }, working && spin(), t(working ? 'read.reading' : 'read.now'))]
  let me = null
  const paint = () => me?.redraw(body(), foot())
  me = win({ title: t(`read.${kind}`), w: 1000, h: 640, cls: 'reading', body: body(), foot: foot(), dirty: () => !!text.trim() || !!file, closed: (gone) => { dead = true; if (!applied && !gone) back?.() } })
}
