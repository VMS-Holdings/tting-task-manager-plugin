// The list of estimates: a row is an estimate with the values of its main option, and opens into its options.
const EST = { q: '', days: null, sort: 'updated', desc: true, pages: 1, open: null, turn: 0 }
const PAGE = 100
const DAYS = [null, 7, 30, 90, 365]

async function readEstimates() {
  const args = { q: EST.q, days: EST.days, sort: EST.sort, desc: EST.desc, limit: PAGE }
  const pages = await Promise.all(Array.from({ length: EST.pages }, (_, n) => call('estimates.list', { ...args, offset: n * PAGE })))
  return { ...pages.at(-1), rows: pages.flatMap((p) => p.rows) }
}
/** Reads the list again without touching the field the person is typing in. */
async function findEstimates(more = {}) {
  Object.assign(EST, { pages: 1 }, more)
  const mine = ++EST.turn
  try {
    const got = await readEstimates()
    if (mine !== EST.turn || !byId('est-body')) return
    S.data = got
    drawAround(() => put('est-body', estimatesBody(got)))
  } catch (e) { sayError(e) }
}

const openEstimate = (row, option = row.main) => go(`estimates/${row.id}/${option.id}`)
async function addEstimate(kind) {
  const { id, option_id: option } = await call('estimates.add', { name: t('est.new_name'), kind })
  go(`estimates/${id}/${option}`)
}
const kindItems = (pick) => ['voyage', 'relet', 'tc'].map((k) => [t(`kind.${k}`), () => run(() => pick(k)), { icon: KIND_ICON[k], id: `new-${k}` }])
const loadSample = () => run(async () => { const s = await call('sample.load'); go(`estimates/${s.estimate_id}/${s.option_id}`) })
const clearSample = () => run(async () => {
  const { changed } = await call('sample.clear', { force: false })
  if (changed) {
    if (!await confirmAsk(t('est.sample_title'), t('est.sample_changed', { n: changed }), t('est.clear_sample'), true)) return
    await call('sample.clear', { force: true })
  }
  await refresh()
  say(t('est.sample_gone'))
})
function removeEstimate(row) {
  return run(async () => {
    await call('estimates.delete', { id: row.id })
    if (S.at) go('')
    else await refresh()
    sayGone(t('est.gone', { name: row.name }), () => run(async () => { await call('estimates.restore', { id: row.id }); await refresh() }))
  })
}
const renameEstimate = (row) => askText({ title: t('act.rename'), label: t('est.name'), value: row.name, most: 80, ok: t('act.save'), save: async (name) => { await call('estimates.rename', { id: row.id, name, old: row.name }); await refresh() } })
const copyEstimate = (row) => askText({ title: t('est.save_as'), label: t('est.name'), value: t('est.copy_of', { name: row.name }), most: 80, ok: t('act.copy'), save: async (name) => { const c = await call('estimates.copy', { id: row.id, name }); go(`estimates/${c.id}/${c.option_id}`) } })
const estimateMenu = (row) => [
  [t('act.rename'), () => renameEstimate(row), { icon: 'pencil' }],
  [t('est.save_as'), () => copyEstimate(row), { icon: 'file' }],
  [t('sheet.start'), () => openStart(row.main.id), { icon: 'ship' }],
  null,
  [t('act.delete'), () => removeEstimate(row), { icon: 'trash', danger: true }],
]

/** The ship over the water with its coins: only for the empty list. */
function emptyPicture() {
  const wave = (d, w, extra = {}) => draw('path', { d, stroke: 'var(--est-line)', 'stroke-width': w, 'stroke-linecap': 'round', ...extra })
  return draw('svg', { width: 220, height: 110, viewBox: '0 0 220 110', fill: 'none', 'aria-hidden': 'true' },
    wave('M10 88q12-8 24 0t24 0 24 0 24 0 24 0 24 0 24 0 24 0', 3), wave('M34 99q12-7 24 0t24 0 24 0 24 0 24 0 24 0', 2.5, { opacity: 0.6 }),
    draw('path', { d: 'M42 60h128l-13 23H56z', fill: 'var(--est)' }),
    draw('path', { d: 'M56 60V47h22v13M84 60V47h22v13M112 60V47h22v13', fill: 'var(--est-soft)', stroke: 'var(--est)', 'stroke-width': 2.5 }),
    draw('path', { d: 'M142 60V32h18v28M147 32V22h7v10', fill: 'var(--panel)', stroke: 'var(--est)', 'stroke-width': 2.5 }),
    [[67, 34], [95, 24], [123, 34]].map(([cx, cy]) => draw('circle', { cx, cy, r: 9, stroke: 'var(--port-day)', 'stroke-width': 2.5, fill: 'var(--panel)' })),
    draw('path', { d: 'M67 30v8M95 20v8M123 30v8', stroke: 'var(--port-day)', 'stroke-width': 2.5, 'stroke-linecap': 'round' }))
}

const EST_COLS = [['name', ''], ['vessel', 'less2'], ['account', 'less1'], ['cargo', 'less2'], ['qty', 'r less2'], ['load', 'less1'], ['discharge', 'less1'], ['daily', 'r'], ['hire', 'r less1'], ['profit', 'r'], ['updated', 'r less2']]
function estimatesTable(rows) {
  const head = h('tr', {}, EST_COLS.map(([key, cls]) => {
    const on = EST.sort === key
    return h('th', { class: cls, scope: 'col', 'aria-sort': on ? (EST.desc ? 'descending' : 'ascending') : null },
      h('button', { class: 'sorter', type: 'button', id: `sort-${key}`, onclick: () => findEstimates({ sort: key, desc: on ? !EST.desc : ['daily', 'hire', 'profit', 'updated', 'qty'].includes(key) }) }, t(`est.${key}`), on && svg(EST.desc ? 'down' : 'up', 12)))
  }), h('th', { 'aria-label': t('act.more') }))
  const line = (row, b, option) => {
    const go_ = () => openEstimate(row, b), open = EST.open.has(row.id), route = b.load || b.discharge ? `${b.load || '—'} → ${b.discharge || '—'}` : ''
    const goods = [b.cargo, b.qty != null && `${plain(b.qty)} ${b.unit}`].filter(Boolean).join(' ')
    return h('tr', { class: option ? 'opt' : '', 'data-id': option ? `o${b.id}` : row.id, onclick: (e) => { if (!e.target.closest('button')) go_() } },
      h('td', { class: 'v name' }, h('div', { class: 'owner' },
        option ? svg(KIND_ICON[b.kind], 14) : row.options.length > 1 ? h('button', { class: 'icon tight', type: 'button', 'aria-expanded': open, 'aria-label': t('est.options_of', { name: row.name }), onclick: () => { EST.open[open ? 'delete' : 'add'](row.id); drawAround(() => put('est-body', estimatesBody(S.data))) } }, svg(open ? 'down' : 'right', 14)) : h('span', { class: 'icon tight' }),
        h('button', { class: 'open', type: 'button', onclick: go_, title: option ? b.name : row.name }, option ? b.name : h('b', {}, row.name)),
        !option && row.sample && h('span', { class: 'tag' }, t('widget.sample'))),
      !option && h('small', { class: 'below' }, h('span', { class: 'u2' }, [b.vessel, goods].filter(Boolean).join(' · ')), h('span', {}, [b.account, route].filter(Boolean).join(' · ')))),
      h('td', { class: 'v less2' }, b.vessel), h('td', { class: 'v less1' }, option ? '' : b.account), h('td', { class: 'v less2' }, option ? '' : b.cargo),
      h('td', { class: 'v r num less2' }, option || b.qty == null ? '' : plain(b.qty)), h('td', { class: 'v less1' }, option ? '' : b.load), h('td', { class: 'v less1' }, option ? '' : b.discharge),
      h('td', { class: 'v r num' }, num(b.daily)), h('td', { class: 'v r num less1' }, b.kind === 'relet' ? '—' : plain(b.hire) || '—'),
      h('td', { class: 'v r num' }, h('b', { class: tone(b.profit) }, num(b.profit)), b.currency !== S.meta.settings.currency && h('small', { class: 'dim' }, ` ${b.currency}`)),
      h('td', { class: 'v r dim less2' }, option ? '' : ago(row.updated_at)),
      h('td', { class: 'act' }, !option && icoBtn('more', t('est.menu_of', { name: row.name }), (e) => menu(e.currentTarget, estimateMenu(row)), { 'aria-haspopup': 'menu' })))
  }
  return h('div', { class: 'sheet', id: 'est-sheet' }, h('table', { class: 'list ests', 'aria-label': t('tab.estimates') }, h('thead', {}, head),
    h('tbody', {}, rows.map((row) => [line(row, row.main), EST.open.has(row.id) && row.options.map((o) => line(row, o, true))]))))
}
let nearEnd = null
function estimatesBody(d) {
  EST.open ??= new Set(d.rows.length === 1 ? [d.rows[0].id] : [])
  if (!d.rows.length) return h('div', { class: 'empty low' }, h('p', { class: 'dim' }, t('est.none_found')), btn(t('est.find_all'), () => { byId('find').value = ''; findEstimates({ q: '', days: null }); redraw() }))
  const more = () => { nearEnd?.disconnect(); findEstimates({ pages: EST.pages + 1 }) }
  const end = d.more && btn(t('est.more'), more, 'quiet', { id: 'more-rows' })
  nearEnd?.disconnect()
  if (end) { nearEnd = new IntersectionObserver((seen) => { if (seen[0].isIntersecting) more() }, { root: null, rootMargin: '200px' }); nearEnd.observe(end) }
  return [estimatesTable(d.rows), end && h('div', { class: 'bar center' }, end)]
}

screen('estimates', {
  load: readEstimates,
  draw(d) {
    const nothing = !d.rows.length && !EST.q && EST.days == null
    const newBtn = (cls) => h('button', { class: `btn ${cls}`, type: 'button', id: 'new-estimate', 'aria-haspopup': 'menu', 'aria-expanded': false, onclick: (e) => menu(e.currentTarget, kindItems(addEstimate)) }, svg('plus'), t('est.new'))
    const readBtn = () => h('button', { class: 'btn', type: 'button', id: 'read-cargo', 'aria-label': t('read.cargo'), onclick: () => openReader({ kind: 'cargo' }) }, svg('mail'), h('span', { class: 'words' }, t('read.cargo')))
    if (nothing) return [nav(), h('div', { class: 'scroll', id: 'list' }, h('div', { class: 'empty' }, emptyPicture(), h('h2', {}, t('est.empty')), h('div', { class: 'bar wraps' }, btn(t('est.load_sample'), loadSample, 'main', { id: 'load-sample' }), newBtn(''), readBtn())))]
    let wait
    const period = EST.days == null ? t('est.period') : t('est.days', { n: EST.days })
    return [nav(), h('div', { class: 'scroll', id: 'list' },
      h('div', { class: 'bar' },
        h('input', { class: 'field find', id: 'find', type: 'search', value: EST.q, placeholder: t('est.find'), 'aria-label': t('est.find'), autocomplete: 'off', spellcheck: 'false', oninput: (e) => { clearTimeout(wait); wait = setTimeout(() => findEstimates({ q: e.target.value.trim() }), 200) } }),
        menuBtn(period, () => DAYS.map((n) => [n == null ? t('est.any_time') : t('est.days', { n }), async () => { await findEstimates({ days: n }); redraw() }, { on: EST.days === n }]), 'quiet', { id: 'find-days' }),
        h('span', { class: 'gap' }), readBtn(), newBtn('main')),
      S.meta.sample?.n > 0 && h('div', { class: 'note' }, h('span', {}, t('est.sample')), h('span', { class: 'gap' }), btn(t('est.clear_sample'), clearSample, 'small quiet', { id: 'clear-sample' })),
      h('div', { id: 'est-body' }, estimatesBody(d)))]
  },
})
