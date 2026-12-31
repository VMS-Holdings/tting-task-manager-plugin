// The first screen: every calculation in one table, the search and what stands there before the first one.
const ART = '<svg width="220" height="120" viewBox="0 0 220 120" fill="none" stroke-linecap="round" stroke-linejoin="round" aria-hidden="true"><circle cx="150" cy="44" r="30" fill="var(--panel)" stroke="var(--sea)" stroke-width="2.500"/><path d="M150 44V14a30 30 0 0 1 28 40z" fill="var(--dem-soft)" stroke="none"/><path d="M150 26v18l12 8" stroke="var(--sea)" stroke-width="2.500"/><path d="M28 78h118l-14 22H42z" fill="var(--sea)"/><path d="M44 78V60h22v18M74 78V66h14v12M96 78V66h14v12" stroke="var(--sea)" stroke-width="2.500" fill="var(--sea-soft)"/><path d="M52 60V48h8" stroke="var(--sea)" stroke-width="2.500"/><path d="M10 108c8 0 8-5 16-5s8 5 16 5 8-5 16-5 8 5 16 5 8-5 16-5 8 5 16 5 8-5 16-5 8 5 16 5 8-5 16-5 8 5 16 5 8-5 16-5" stroke="var(--pick-line)" stroke-width="2"/></svg>'
const STEP = 100
let findTimer = 0

function drawList() {
  const { rows, total, sample } = S.list
  frame('list', () => [h('div', { id: 'list', class: 'list' }, h('div', { id: 'listhead', class: 'listhead' }), h('div', { id: 'banner' }), h('div', { id: 'calcs' })), h('div', { id: 'start', class: 'none', hidden: true })])
  const blank = !total && !U.q
  byId('list').hidden = blank
  byId('start').hidden = !blank
  // Only one of the two holds anything, as both have the button `#new`.
  for (const id of blank ? ['listhead', 'banner', 'calcs'] : ['start']) if (REGIONS[id]) { delete REGIONS[id]; put(id) }
  if (blank) return region('start', lang, () => [picture(), h('h1', {}, t('empty.title')), h('p', {}, t('empty.body')),
    h('div', { class: 'do' }, btn(t('list.new'), create, 'main', { id: 'new' }), btn(t('sample.load'), loadSample, '', { id: 'sample-load' }))])
  region('listhead', lang, () => {
    const box = h('input', { id: 'find', type: 'search', placeholder: t('list.find'), 'aria-label': t('list.find'), value: U.q, autocomplete: 'off', oninput: () => { clearTimeout(findTimer); findTimer = setTimeout(() => { U.q = box.value.trim(); U.shown = STEP; reload() }, 180) } })
    return [h('h1', {}, t('name')), h('span', { class: 'gap' }), h('label', { class: 'find' }, ic('find', 15), box), btn([ic('plus', 15), t('list.new')], create, 'main', { id: 'new' })]
  })
  region('banner', `${lang}${sample}`, () => sample > 0 && h('div', { class: 'banner' }, h('span', {}, t('sample.on', { n: sample })), link(t('sample.clear'), clearSample, { id: 'sample-clear' })))
  region('calcs', JSON.stringify([lang, rows, U.shown, U.sort, U.desc]), () => rows.length ? table(rows) : h('div', { class: 'none small' }, h('p', {}, t('list.none')), btn(t('list.find_clear'), () => { U.q = ''; byId('find').value = ''; reload() })))
}
const picture = () => { const box = h('span', {}); box.innerHTML = ART; return box }

function table(rows) {
  const head = (key, label, cls = '') => {
    const on = key && U.sort === key
    return h('span', { class: cls, role: 'columnheader', ...(on && { 'aria-sort': U.desc ? 'descending' : 'ascending' }) }, key
      ? h('button', { type: 'button', 'data-key': key, title: t('list.sort', { name: label }), onclick: () => { U.desc = on ? !U.desc : key === 'amount' || key === 'ended'; U.sort = key; reload() } }, label, on && ic(U.desc ? 'down' : 'up', 12)) : label)
  }
  const box = h('div', { class: 'calcs', role: 'table', 'aria-label': t('name') },
    h('div', { class: 'hd', role: 'row' }, head('name', t('list.name')), head('party', t('list.party')), head(null, t('list.ports'), 'x'), head('ended', t('list.ended'), 'x'), head(null, t('list.allowed'), 'x r'), head(null, t('list.used'), 'x r'), head('amount', t('list.amount'), 'r'), h('span')),
    rows.slice(0, U.shown).map(line1))
  if (rows.length > U.shown) {
    const end = h('div', { class: 'calc' })
    box.append(end)
    new IntersectionObserver((seen, watch) => { if (seen[0].isIntersecting) { watch.disconnect(); U.shown += STEP; drawList() } }, { rootMargin: '400px' }).observe(end)
  }
  return box
}
function line1(c) {
  const under = [c.vessel, c.voyage].filter(Boolean).join(' · ')
  const { ports } = c
  const cell = (cls, ...x) => h('span', { class: cls, role: 'cell' }, ...x)
  return h('div', { class: 'calc', role: 'row', 'data-calc': c.id },
    h('button', { type: 'button', class: 'open', 'aria-label': t('list.open', { name: c.title }), onclick: () => go(c.id) }),
    cell('who', h('b', { class: 'cut', title: c.title }, c.title || t('list.untitled')), h('span', { class: 'sub cut' }, c.sample && badge(t('list.sample')), under)),
    cell('party', c.party),
    cell('x route', ports.slice(0, 2).map((p, n) => h('span', { class: 'leg' }, n > 0 && h('span', { class: 'sub' }, '→'), h('span', { class: 'pin', title: t(`calc.${p.kind}`) }, ic(p.kind, 15)), h('span', { class: 'cut' }, p.name || t('port.new')))), ports.length > 2 && h('span', { class: 'sub num' }, `+${comma(ports.length - 2)}`)),
    cell('x sub', c.running ? t('list.running') : c.ended ? dateText(c.ended) : '—'),
    cell('x r num', span(c.allowed, c.show)), cell('x r num', span(c.used, c.show)),
    cell('r', amountOf(c)),
    icon('dots', `${t('do.more')} · ${c.title}`, (e) => menu(e.currentTarget, [[t('do.copy'), () => copy(c.id)], [t('do.delete'), () => remove(c.id, c.title), true]]), { class: 'icon menu menu-of' }))
}
function amountOf(c) {
  if (c.running) return c.forecast ? [h('b', { class: 'num soon' }, shortAt(c.forecast)), h('span', { class: 'kind sub' }, t('sum.forecast'))] : c.dem_at ? [h('b', { class: 'num soon dem' }, shortAt(c.dem_at)), h('span', { class: 'kind dem' }, t('widget.on'))] : h('span', { class: 'sub' }, t('list.running'))
  if (c.amount == null) return h('span', { class: 'sub' }, c.problem ? t(`problem.${c.problem}`) : '—')
  if (c.kind === 'even') return h('span', { class: 'sub' }, t('sum.even'))
  const cls = c.kind === 'demurrage' ? 'dem' : 'des'
  return [h('span', { class: `money num ${cls}` }, money(c.amount, c.digits)), h('span', { class: `kind ${cls}` }, `${c.currency} ${t(`sum.${cls}`)}`)]
}

// ---------- what can be done here ----------
let making = false
async function once(work) {
  if (making) return
  making = true
  try { await work() } catch (e) { sayError(e) } finally { making = false }
}
const create = () => once(async () => { const v = await call('create', {}); opened(v) })
const copy = (id) => once(async () => { const v = await call('copy', { id }); opened(v); say(t('list.copied')) })
const loadSample = () => once(async () => { await call('sample.load'); await reload() })
const clearSample = () => once(async () => {
  if (!await confirmAsk(t('sample.ask'), t('sample.ask_body'), t('sample.clear'), true)) return
  await call('sample.clear')
  await reload()
})
const remove = (id, name) => once(async () => {
  if (!await confirmAsk(t('list.delete'), t('list.delete_body', { name }), t('do.delete'), true)) return
  await call('delete', { ids: [id] })
  if (U.id === id) leave()
  else await reload()
  say(t('list.deleted'))
})
