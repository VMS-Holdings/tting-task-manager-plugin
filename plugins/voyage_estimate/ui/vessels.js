// The ships a person keeps, with what they burn at each speed.
const SHIPS = { q: '', shown: null }
const MOST_SETS = 5
const pairOf = (a, b) => a == null && b == null ? null : `${plain(a) || '—'} / ${plain(b) || '—'}`
const newSet = (name) => ({ id: `s${Date.now().toString(36)}`, name, ballast: null, laden: null, main: { fuel: 'VLSFO', ballast: null, laden: null, idle: null, work: null }, main_zone: { fuel: null, ballast: null, laden: null, idle: null, work: null }, aux: { fuel: 'MGO', sea: null, idle: null, work: null }, aux_zone: { fuel: null, sea: null, idle: null, work: null } })
const newVessel = () => ({ id: null, name: '', dwt: null, draft: null, tpc: null, built: null, type: '', grain: null, bale: null, gt: null, suez: null, panama: null, sets: [newSet(t('sample.full'))] })

screen('vessels', {
  load: () => call('vessels.list', { q: SHIPS.q }),
  draw({ rows }, [id]) {
    if (id && SHIPS.shown !== id) { SHIPS.shown = id; const r = rows.find((x) => String(x.id) === id); queueMicrotask(() => id === 'new' ? openVessel(null) : r ? openVessel(r) : go('vessels', { instead: true })) }
    const read = () => openReader({ kind: 'vessel', done: (got) => openVessel(null, got?.vessel ?? got) })
    const tools = [btn([svg('mail'), t('vessels.read')], read, '', { id: 'read-vessel' }), btn([svg('plus'), t('vessels.add')], () => go('vessels/new'), 'main', { id: 'new-vessel' })]
    if (!rows.length && !SHIPS.q) return [nav(), h('div', { class: 'scroll' }, h('div', { class: 'empty' }, shipPicture(), h('h2', {}, t('vessels.empty')), h('div', { class: 'bar' }, tools)))]
    return [nav(), h('div', { class: 'scroll' }, h('div', { class: 'bar wrap' }, finder(t('vessels.find'), SHIPS.q, (q) => { SHIPS.q = q; search() }), h('span', { class: 'gap' }), tools),
      !rows.length ? h('div', { class: 'empty short' }, h('p', { class: 'dim' }, t('vessels.none'))) : h('div', { class: 'sheet' }, h('table', { class: 'list' }, h('thead', {}, h('tr', {}, h('th', {}, t('vessels.name')), h('th', { class: 'wide' }, t('vessels.type')), h('th', { class: 'r' }, 'DWT'), h('th', { class: 'r wide' }, t('vessels.built')), h('th', { class: 'r' }, t('vessels.speed')), h('th', { class: 'r' }, t('vessels.burn')), h('th', { class: 'r wide' }, t('vessels.used')), h('th', { style: 'width:36px' }))),
        h('tbody', {}, rows.map((r) => { const s = r.sets?.[0]; return h('tr', { 'data-id': r.id, onclick: () => go(`vessels/${r.id}`) }, h('td', { class: 'v' }, h('button', { class: 'link', type: 'button', onclick: (e) => { e.stopPropagation(); go(`vessels/${r.id}`) } }, r.name), ' ', r.sample ? h('span', { class: 'tag' }, t('widget.sample')) : null), h('td', { class: 'v wide' }, r.type || '—'), h('td', { class: 'v r num' }, num(r.dwt, 0)), h('td', { class: 'v r num wide' }, r.built ?? '—'),
          h('td', { class: 'v r num' }, pairOf(s?.ballast, s?.laden) ?? '—'), h('td', { class: 'v r num' }, pairOf(s?.main?.ballast, s?.main?.laden) ?? '—', s?.main?.fuel && h('span', { class: 'dim wide' }, ` ${s.main.fuel}`)), h('td', { class: 'v r num dim wide' }, t('vessels.options', { n: r.used ?? 0 })),
          h('td', {}, icoBtn('trash', `${r.name}, ${t('act.delete')}`, (e) => { e.stopPropagation(); run(async () => { await call('vessels.delete', { id: r.id }); await refresh(); sayGone(t('vessels.gone', { name: r.name }), () => run(async () => { await call('vessels.restore', { id: r.id }); await refresh() })) }) }))) })))))]
  },
})
function shipPicture() {
  return draw('svg', { width: 220, height: 96, viewBox: '0 0 220 96', fill: 'none', 'aria-hidden': 'true' }, draw('path', { d: 'M10 82q12-8 24 0t24 0 24 0 24 0 24 0 24 0 24 0 24 0', stroke: 'var(--mode-line)', 'stroke-width': 3, 'stroke-linecap': 'round' }),
    draw('path', { d: 'M34 50h146l-15 25H49z', fill: 'var(--mode)' }), draw('path', { d: 'M52 50V38h22v12M80 50V38h22v12M108 50V38h22v12', fill: 'var(--mode-soft)', stroke: 'var(--mode)', 'stroke-width': 2.5 }), draw('path', { d: 'M146 50V22h20v28M152 22V12h7v10', fill: 'var(--panel)', stroke: 'var(--mode)', 'stroke-width': 2.5 }))
}

/** `row`: the ship in the list, or null for a new one. `filled`: values read from a text, still to be looked at. */
function openVessel(row, filled = null) {
  const start = row ?? newVessel(), d = draft(start)
  if (filled) for (const [key, v] of Object.entries(filled)) if (key !== 'id' && v != null && v !== '' && !(Array.isArray(v) && !v.length)) d.put(key, structuredClone(v))
  let on = d.now.sets[0]?.id
  const sets = () => d.now.sets
  const fuels = S.meta.settings.fuels ?? []
  const spec = (path, label, extra) => fieldOf(label, slot(d, { path, label, ...extra }))
  const burn = (path, label) => h('td', {}, slot(d, { path, label, cls: '' }))
  const fuel = (path, label, none) => h('td', {}, slot(d, { path, kind: 'select', label, cls: '', options: [...(none ? [[null, t('vessels.same_fuel')]] : []), ...fuels.map((f) => [f, f])] }))
  const setTable = (s) => { const at = `sets/${s.id}`, names = { ballast: t('vessels.ballast'), laden: t('vessels.laden'), sea: t('vessels.at_sea'), idle: t('vessels.idle'), work: t('vessels.work') }
    const line = (part, keys, zone) => { const name = t(`vessels.${part}`); return h('tr', {}, h('td', { class: 'v' }, name), fuel(`${at}/${part}/fuel`, `${name}, ${t('record.fuel')}`, zone), keys.map((k) => burn(`${at}/${part}/${k}`, `${name}, ${names[k]}`))) }
    const main = ['ballast', 'laden', 'idle', 'work'], aux = ['sea', 'idle', 'work']
    const block = (keys, parts_) => h('table', { class: 'burns' }, h('thead', {}, h('tr', {}, h('th', {}), h('th', {}, t('record.fuel')), keys.map((k) => h('th', { class: 'r' }, names[k])))), h('tbody', {}, line(parts_[0], keys, false), line(parts_[1], keys, true)))
    return [h('div', { class: 'flds three-up' }, spec(`${at}/name`, t('vessels.set_name'), { kind: 'text', most: 20, then: () => me.names() }), spec(`${at}/ballast`, t('vessels.speed_ballast'), {}), spec(`${at}/laden`, t('vessels.speed_laden'), {})),
      h('p', { class: 'dim hint' }, t('vessels.per_day')), h('div', { class: 'sheet' }, block(main, ['main', 'main_zone'])), h('div', { class: 'sheet' }, block(aux, ['aux', 'aux_zone']))] }
  const lists = (next) => { d.put('sets', next); me.again() }
  const tabs = () => h('div', { class: 'bar' }, h('div', { class: 'seg', role: 'tablist', 'aria-label': t('vessels.sets') }, sets().map((s) => h('button', { type: 'button', role: 'tab', 'aria-selected': s.id === on, onclick: () => { on = s.id; me.again() } }, s.name || '—'))),
    sets().length < MOST_SETS && icoBtn('plus', t('vessels.add_set'), () => { const s = newSet(sets().length === 1 ? t('sample.eco') : t('vessels.set_n', { n: sets().length + 1 })); on = s.id; lists([...sets(), s]) }, { id: 'add-set' }), h('span', { class: 'gap' }),
    sets().length > 1 && icoBtn('trash', t('vessels.drop_set'), () => { const left = sets().filter((s) => s.id !== on); on = left[0].id; lists(left) }, { id: 'drop-set' }))
  const values = () => { const { used, sample, ...v } = d.now; return v }
  const me = draftWin({ d, title: row ? row.name : t('vessels.add'), w: 920, h: 560,
    keep: () => call('vessels.save', { id: row?.id ?? null, values: values(), old: row }),
    done: async (got) => { if (got.same) say(t('vessels.same_name')); await refresh() },
    body: () => h('div', { class: 'shipwin' }, h('section', {}, h('h2', {}, t('vessels.spec')), h('div', { class: 'flds two-up' }, h('div', { class: 'all' }, spec('name', t('vessels.name'), { kind: 'text' })), spec('type', t('vessels.type'), { kind: 'text', most: 40 }), spec('built', t('vessels.built'), { kind: 'text', year: true, most: 4 }), spec('dwt', 'DWT', {}), spec('draft', t('vessels.draft'), {}), spec('tpc', 'TPC', {}), spec('gt', 'GT', {}), spec('grain', t('vessels.grain'), {}), spec('bale', t('vessels.bale'), {}), spec('suez', t('vessels.suez'), {}), spec('panama', t('vessels.panama'), {}))),
      h('section', {}, h('h2', {}, t('vessels.sets')), tabs(), sets().filter((s) => s.id === on).map(setTable))),
    foot: [btn([svg('mail'), t('vessels.read')], async () => { const kept = structuredClone(d.now); const back = (got) => openVessel(row, { ...kept, ...(got?.vessel ?? got) }); openReader({ kind: 'vessel', done: back, back }) }, 'quiet', { id: 'read-vessel-here' })] })
  me.fresh = !row
  me.names = () => { const at = sets().findIndex((s) => s.id === on), tab = byId('win')?.querySelectorAll('.shipwin [role="tab"]')[at]; if (tab) tab.textContent = d.now.sets[at].name || '—' }
  leaveVessel(me)
}
/** The window has a place of its own, so closing it goes back to the list. */
function leaveVessel(me) {
  const mine = S.at
  const watch = new MutationObserver(() => { if (W.open) return; watch.disconnect(); SHIPS.shown = null; if (S.at === mine && mine !== 'vessels') go('vessels') })
  watch.observe(byId('window'), { childList: true })
}
