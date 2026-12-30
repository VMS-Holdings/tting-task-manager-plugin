// Jobs every ship shares: a tree of parts at the left and the definitions under each part at the right. And every definition in one table.
SCREENS.fleet = () => (U.at.sub === 'defs' ? allDefs() : fleetParts())
const fleetSwitch = () => tabs('switch', SUBS.fleet.map((k) => [k, t(`sub.fleet_${k}`)]), U.at.sub, (k) => go('fleet', { sub: k, part: U.at.part }))
const sheetBtn = () => btn([svg('book', 14), t('sheet.title')], () => openWindow({ kind: 'sheet', to: 'fleet' }), 'small', { id: 'open-sheet' })

function fleetParts() {
  const at = U.at, tree = ask('parts.tree', { fleet: true })
  if (!tree) return loading()
  const add = (parent) => openWindow({ kind: 'part', vessel: null, parent })
  openOf('fleet', tree.rows)
  if (!tree.rows.length) return h('div', { class: 'page' }, h('div', { class: 'card wide' }, h('div', { class: 'bar' }, fleetSwitch()), h('div', { class: 'welcome' }, svg('wrench', 40), h('h2', {}, t('fleet.none')), h('p', {}, t('fleet.none_hint')), h('div', { class: 'acts' }, btn(t('fleet.add_part'), () => add(null), 'accent', { id: 'first-fleet' }), sheetBtn()))))
  // It opens at the first part that has jobs of its own: `defs` also counts what is below.
  const own = (r) => r.defs - tree.rows.reduce((n, x) => n + (x.parent === r.id ? x.defs : 0), 0)
  const picked = tree.rows.find((r) => r.id === at.part), on = picked ?? treeRows(tree.rows, new Set(tree.rows.map((r) => r.id))).find((r) => own(r) > 0) ?? tree.rows[0]
  if (!picked) U.opens = on.id
  U.tree = { key: 'fleet', vessel: null, rows: tree.rows, on: on.id, tall: true, find: at.find, label: t('nav.fleet'), clear: () => { at.find = ''; draw() }, pick: (id) => { at.part = id; draw(); keepView() },
    menu: (r, el) => openMenu(el, [['pen', t('act.edit'), () => openWindow({ kind: 'part', id: r.id })], ['wrench', t('fleet.add_job'), () => openWindow({ kind: 'def', component: r.id })], ['trash', t('act.delete'), () => dropPart(r), true]], document.querySelector(`[data-part="${r.id}"]`)),
    end: (r) => r.defs > 0 && h('span', { class: 'note nowrap' }, t('fleet.n_jobs', { n: r.defs })) }
  const r = askPages('fleet', 'defs.list', { fleet: true, component: on.id }), folds = (U.folds ??= {})
  for (const id of Object.keys(folds)) if (!tree.rows.some((x) => x.id === Number(id))) delete folds[id]
  const groups = [on, ...tree.rows.filter((x) => x.parent === on.id).sort((a, b) => a.ord - b.ord)].map((g) => { const mine = g === on ? new Set([on.id]) : below(tree.rows, g.id); return { part: g, defs: r?.rows.filter((d) => mine.has(d.component)) ?? [] } })
  const first = groups.filter((g) => g.defs.length).slice(0, 2)
  return h('div', { class: 'split' },
    h('aside', { class: 'tree', style: `--w:${treeWidth()}px` }, h('div', { class: 'tree-bar' }, searchBox(at.find, (v) => { at.find = v; draw() }, t('part.search'), 'part-q')),
      h('div', { class: 'tree-head links' }, link(t('act.add'), () => add(on.id), { id: 'add-part', title: t('fleet.add_part') }), link(t('act.edit'), () => openWindow({ kind: 'part', id: on.id }), { id: 'edit-part', title: t('fleet.edit_part') }), link(t('act.delete'), () => dropPart(on), { id: 'delete-part', title: t('fleet.delete_part') }), h('span', { class: 'gap' }), foldAll('fleet', tree.rows)),
      partTree(U.tree)),
    grip(),
    h('div', { class: 'beside' }, h('div', { class: 'card wide' }, h('div', { class: 'bar wrap' }, fleetSwitch(), h('span', { class: 'gap' }), sheetBtn(), btn([svg('plus', 14), t('fleet.add_job')], () => openWindow({ kind: 'def', component: on.id }), 'small accent', { id: 'add-def' })),
      !r ? loading() : h('div', { class: 'fill', key: on.id }, groups.map((g) => {
        const { part, defs } = g, open = folds[part.id] ?? (first.includes(g) || groups.length === 1)
        return h('section', { key: part.id }, h('div', { class: 'fold-row' }, h('button', { class: 'fold big', type: 'button', 'aria-expanded': String(open), title: part.name, onclick: () => { folds[part.id] = !open; draw() } }, h('span', { class: 'tri' }), h('span', { class: 'line' }, part.name), h('span', { class: 'note nowrap' }, t('fleet.n_jobs', { n: defs.length }))), icoBtn('plus', `${part.name}: ${t('fleet.add_job')}`, () => openWindow({ kind: 'def', component: part.id }), { size: 15 })),
          open && (defs.length ? defs.map((d) => defCard(d, d.component !== part.id)) : h('p', { class: 'note none' }, t('fleet.no_defs'))))
      }), moreRows(r)))),
    menuBox())
}
const marksOf = (list) => h('span', { class: 'marks' }, list.map(([icon, n, label]) => h('span', { title: `${label} ${comma(n)}`, 'aria-label': `${label} ${comma(n)}` }, svg(icon, 13), comma(n))))
/** `named`: the job is of a part further below, so its name is there too. */
const defCard = (d, named) => h('article', { class: 'def', key: d.id, 'data-def': d.id, onclick: () => openWindow({ kind: 'def', id: d.id }) }, rankDot(d.rank, 'big'), h('div', { class: 'main' },
  h('div', { class: 'two' }, h('button', { class: 'name', type: 'button' }, d.name), flagRow(d.flags)), h('p', { class: 'note' }, [rankOf(d.rank)?.name, named && d.component_name].filter(Boolean).join(' · ')), d.description.trim() && h('p', { class: 'text' }, d.description),
  h('div', { class: 'two' }, h('div', { class: 'pills' }, intervalPills(d.intervals), timePill(d.minutes)), h('span', { class: 'def-end' }, link(t('fleet.apply'), (e) => { e.stopPropagation(); openWindow({ kind: 'def', id: d.id, tab: 'apply' }) }, { class: 'link apply' }), marksOf([['ship', d.vessels, t('col.vessel')], ['clip', d.files, t('files.title')], ['list', d.checklist.length, t('def.checklist')]])))))

// ---------- every definition ----------
const cycleKey = (d) => (d.intervals.length ? intervalText(d.intervals[0]) : t('interval.none'))
const CYCLE_ORDER = { day: 1, week: 7, month: 30, year: 365 }
const GROUPS = {
  part: [(d) => d.component_name, (d) => d.component_name],
  rank: [(d) => rankOf(d.rank)?.name ?? '-', (d) => S.ranks.findIndex((r) => r.id === d.rank)],
  interval: [cycleKey, (d) => { const i = d.intervals[0]; return !i ? 1e9 : i.kind === 'every' ? i.n * CYCLE_ORDER[i.unit] : 1e6 * (1 + CYCLES.indexOf(i.kind)) + (i.n ?? 0) }],
}
const compare = (a, b) => (typeof a === 'number' ? a - b : String(a).localeCompare(String(b), lang, { numeric: true }))
function allDefs() {
  const f = (U.filters.defs ??= {}), set = (k) => (v) => { if (v) f[k] = v; else delete f[k]; draw(); keepView() }
  const picks = { rank: S.ranks.map((x) => [x.id, x.name]), dept: S.depts.map((x) => [x.id, x.name]), kind: [...CYCLES.map((k) => [k, t(`def.cycle_${k}`)]), ['none', t('interval.none')]], flag: FLAG_KEYS.map((k) => [k, t(`flag.${k}`)]), timing: TIMINGS.map((k) => [k, t(`def.when_${k}`)]), scope: ['shared', 'own'].map((k) => [k, t(`defs.${k}`)]) }
  const { group, sort = 'name' } = f, some = f.q?.trim() || Object.keys(picks).some((k) => f[k])
  const args = Object.fromEntries(Object.entries({ q: f.q?.trim(), ...Object.fromEntries(Object.keys(picks).map((k) => [k, f[k] && ['rank', 'dept'].includes(k) ? Number(f[k]) : f[k]])), group, sort }).filter(([, v]) => v))
  const r = askPages('defs', 'defs.list', args), by = GROUPS[group]
  const rows = r && [...r.rows].sort((a, b) => (by && compare(by[1](a), by[1](b))) || (sort === 'code' && (!a.code - !b.code || compare(a.code, b.code))) || compare(a.name, b.name))
  return h('div', { class: 'page' }, h('div', { class: 'card wide' }, h('div', { class: 'bar wrap' }, fleetSwitch(), h('span', { class: 'gap' }), searchBox(f.q, set('q'), t('defs.search'), 'defs-q'),
    select(group, [['', t('defs.group_none')], ...Object.keys(GROUPS).map((k) => [k, t(`defs.group_${k}`)])], set('group'), { id: 'defs-group', 'aria-label': t('defs.group') }), select(sort, ['name', 'code'].map((k) => [k, t(`defs.sort_${k}`)]), set('sort'), { id: 'defs-sort', 'aria-label': t('defs.sort') })),
  h('div', { class: 'bar second filters-row' }, Object.entries(picks).map(([k, list]) => { const name = k === 'kind' ? 'interval' : k; return select(f[k], [['', t(`filter.${name}`)], ...list], set(k), { id: `defs-${k}`, 'aria-label': t(`filter.${name}`), class: f[k] ? 'set' : null }) })),
  !r ? loading() : rows.length ? h('div', { class: 'fill' }, defTable(rows, { group: by }), moreRows(r)) : empty(t('defs.none'), some ? btn(t('filter.clear'), () => { for (const k of ['q', ...Object.keys(picks)]) delete f[k]; draw(); keepView() }) : btn(t('fleet.add_job'), () => openWindow({ kind: 'def' })))))
}
/** `narrow` is next to a tree, of one ship: without the number and whose it is. `group`: [name, order] of a group. */
function defTable(rows, { narrow, group } = {}) {
  const heads = ['rank', 'job', !narrow && 'code', 'part', 'interval', 'flags', 'jobs', !narrow && 'scope'].filter(Boolean)
  let last
  return h('table', { class: 'rows-table defs' }, h('thead', {}, h('tr', {}, heads.map((k) => h('th', { class: `d-${k}` }, t(k === 'scope' ? 'col.vessel' : `col.${k}`))))), h('tbody', {}, rows.map((d) => {
    const name = group?.[0](d), head = group && name !== last && h('tr', { key: `g-${name}`, class: 'group still' }, h('th', { colspan: heads.length, scope: 'colgroup' }, name))
    last = name
    const cycles = d.intervals.map(intervalText).join(', ') || t('interval.none')
    return [head, h('tr', { key: d.id, 'data-def': d.id, onclick: () => openWindow({ kind: 'def', id: d.id }) }, h('td', { class: 'd-rank' }, rankDot(d.rank, 'low')), h('td', {}, nameBtn(d.name)), !narrow && h('td', { class: 'nowrap' }, d.code), h('td', {}, h('span', { class: 'line block', title: d.component_name }, d.component_name)), h('td', {}, h('span', { class: 'line block', title: cycles }, cycles)), h('td', {}, flagRow(d.flags)), h('td', { class: 'num d-jobs' }, comma(d.jobs)), !narrow && h('td', { class: 'd-scope' }, h('span', { class: 'line block', title: d.fleet ? null : vesselOf(d.vessel)?.name }, d.fleet ? t('defs.shared') : vesselOf(d.vessel)?.name ?? t('defs.own'))))]
  })))
}
