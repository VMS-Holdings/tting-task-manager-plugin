// Options of several estimates side by side, against one of them.
const CMP = { text: '', by: null, writing: false, summary: false }
const MOST_OPTIONS = 8
const comparing = () => S.meta.settings.compare ?? { ids: [], base: null, by: 'cargo' }
/** Keeps what is chosen, so that it is there the next time, and reads the table again. */
async function keepCompare(next) {
  const now = { ...comparing(), ...next }
  if (!now.ids.includes(now.base)) now.base = now.ids[0] ?? null
  await call('compare.keep', now)
  S.meta.settings.compare = now
  CMP.text = ''
  await search()
}
const cmpCurrency = (columns) => { const all = new Set(columns.map((c) => c.currency)); return all.size === 1 ? [...all][0] : '' }

screen('compare', {
  async load() { const { ids, base, by } = comparing(); return ids.length > 1 ? call('compare', { ids, base, by }) : { columns: [], sentence: '', summary: [] } },
  draw(d) {
    const now = comparing(), cols = d.columns
    if (!cols.length) return [nav(), h('div', { class: 'scroll' }, h('div', { class: 'empty' }, comparePicture(), h('h2', {}, t('compare.empty')), h('div', { class: 'bar' }, btn(t('compare.pick'), () => pickOptions(), 'main', { id: 'pick-options' }))))]
    const base = cols.find((c) => c.id === now.base) ?? cols[0], solid = cmpCurrency(cols)
    const write = async () => {
      CMP.writing = true
      redraw()
      const table = () => { const { ids, base: b, by } = comparing(); return JSON.stringify([ids, b, by, S.at === 'compare' && S.data ? S.data.columns : cols]) }, asked = table()
      try {
        const got = await call('compare.write', { ids: now.ids, base: base.id, by: now.by })
        if (table() === asked) Object.assign(CMP, got)
        else say(t('compare.moved_on'))
      } catch (e) { sayError(e) } finally { CMP.writing = false; if (S.at === 'compare') redraw() }
    }
    const paper = () => run(async () => { const v = await call('options.get', { id: base.id }); await openPaper(now.ids, cols, `estimates/${v.estimate.id}/${base.id}/paper`) })
    const move = (id, to) => run(() => { const ids = now.ids.filter((x) => x !== id); ids.splice(to, 0, id); return keepCompare({ ids }) })
    const head = h('tr', {}, h('th', {}, h('span', {}, `${t('pnl.profit')} ${solid}`)), cols.map((c, n) => h('th', { class: c.id === base.id ? 'base' : '', 'data-id': c.id }, h('div', { class: 'who' },
      cols.length > 1 && h('span', { class: 'grip', 'aria-hidden': 'true', title: t('compare.drag') }, svg('grip', 14)), svg(KIND_ICON[c.kind], 15), h('b', { title: c.name }, c.name), h('span', { class: 'gap' }),
      icoBtn('more', `${c.name}, ${t('compare.menu')}`, (e) => menu(e.currentTarget, [[t('compare.make_base'), () => run(() => keepCompare({ base: c.id })), { off: c.id === base.id, icon: 'check' }], [t('compare.left'), () => move(c.id, n - 1), { off: !n, icon: 'back' }], [t('compare.right'), () => move(c.id, n + 1), { off: n === cols.length - 1, icon: 'right' }], null,
        [t('compare.open'), () => openEstimateOf(c.id), { icon: 'file' }], [t('compare.start'), () => openStart(c.id), { icon: 'ship' }], [t('compare.drop'), () => run(() => keepCompare({ ids: now.ids.filter((x) => x !== c.id) })), { icon: 'x' }]]), { 'aria-haspopup': 'menu' })),
      h('small', { class: 'dim' }, c.estimate),
      h('div', { class: 'earned' }, h('span', { class: `num ${c.profit < 0 ? 'poor' : ''}` }, num(c.profit), !solid && ` ${c.currency}`), c.gaps?.profit != null && h('small', { class: `num ${tone(c.gaps.profit)}` }, signed(c.gaps.profit))),
      h('div', { class: 'marks-line' }, c.id === base.id && h('span', { class: 'tag mode' }, t('compare.base')), c.best && h('span', { class: 'tag good' }, t('compare.best'))))))
    const row = (label, show, { key = null, less = false, right = true, d: digits = S.digits, last = false } = {}) => h('tr', { class: last ? 'last' : '' }, h('td', {}, label), cols.map((c) => { const gap = key && c.gaps?.[key]; return h('td', { class: `${c.id === base.id ? 'base' : ''} ${right ? 'r num' : ''}` }, show(c) ?? '—', gap != null && Math.abs(gap) >= 0.005 && h('small', { class: less ? tone(-gap) : tone(gap) }, signed(gap, digits))) }))
    const group = (key) => h('tr', { class: 'grp' }, h('td', { colspan: cols.length + 1 }, t(`compare.${key}`)))
    const table = h('table', { class: 'cmp' }, h('thead', {}, head), h('tbody', {},
      group('ship'), row(t('tab.vessels'), (c) => c.vessel || null, { right: false }), row(t('compare.speed'), (c) => c.speed || null, { right: false }),
      group('cargo_route'), row(t('voyages.cargo'), (c) => freightOf(c) || null, { right: false }), row(t('compare.rate'), (c) => c.rate == null ? null : num(c.rate)), row(t('voyages.ports'), (c) => c.ports || null, { right: false }),
      group('days'), row(t('pnl.days'), (c) => num(c.days, 2), { key: 'days', less: true, d: 2 }), row(t('compare.sea_port'), (c) => c.sea == null ? null : `${num(c.sea, 2)} / ${num(c.port, 2)}`),
      group('money'), row(t('pnl.bunker'), (c) => num(c.bunker), { key: 'bunker', less: true }), row(t('pnl.opex'), (c) => num(c.opex), { key: 'opex', less: true }), row(t('compare.total_hire'), (c) => num(c.hire)), row(t('pnl.daily'), (c) => num(c.daily), { key: 'daily' }),
      row(t(now.by === 'vessel' ? 'compare.reach_rate' : 'compare.reach_hire', { name: base.name }), (c) => c.id === base.id ? null : c.reach_note ? h('small', { class: 'dim' }, t(c.reach_note)) : num(c.reach), { last: true })))
    sortable(head, 'th[data-id]', '.grip', (id, to) => move(Number(id), to))
    return [nav(), h('div', { class: 'scroll' }, h('div', { class: 'bar wrap' }, tabbar([['cargo', t('compare.by_cargo')], ['vessel', t('compare.by_vessel')]], now.by, (by) => run(() => keepCompare({ by }))), h('span', { class: 'gap' }),
      btn([CMP.writing && spin(), t(CMP.writing ? 'why.writing' : 'compare.write')], write, 'quiet', { id: 'write-compare', disabled: CMP.writing }), btn(t('paper.open'), paper, 'quiet', { id: 'open-paper' }), btn(t('compare.pick'), () => pickOptions(), '', { id: 'pick-options' })),
    CMP.text ? h('section', { class: 'sec told' }, h('header', {}, h('h2', {}, t('compare.words')), h('span', { class: 'dim' }, t(CMP.by === 'ai' ? 'compare.by_ai' : 'compare.by_rule')), h('span', { class: 'gap' }), btn(t('act.copy'), () => copyText(CMP.text), 'small', { id: 'copy-words' }), icoBtn('x', t('act.close'), () => { CMP.text = ''; redraw() })),
      h('textarea', { class: 'field long', rows: 4, 'aria-label': t('compare.words'), value: CMP.text, oninput: (e) => { CMP.text = e.target.value } }))
      : d.sentence && h('p', { class: 'headline num' }, d.sentence),
    d.currency_mixed && h('div', { class: 'note' }, svg('warn', 16), t('compare.mixed')),
    h('div', { class: 'cmpbox' }, h('div', { class: 'sheet' }, table), cols.length < MOST_OPTIONS && h('button', { type: 'button', class: 'plus', id: 'add-column', onclick: () => pickOptions() }, svg('plus', 18), t('compare.add'))),
    h('section', { class: 'sec' }, h('header', {}, h('button', { class: 'fold-row', type: 'button', id: 'compare-summary', 'aria-expanded': CMP.summary, onclick: () => { CMP.summary = !CMP.summary; redraw() } }, svg(CMP.summary ? 'down' : 'right', 14), h('h2', {}, t('compare.summary')))),
      CMP.summary && h('div', { class: 'sums' }, d.summary.map((s) => h('div', { class: 'card' }, h('div', { class: 'bar' }, svg(KIND_ICON[s.kind], 16), h('h2', {}, t(`kind.${s.kind}`)), h('span', { class: 'dim' }, t('compare.n', { n: s.n }), s.left_out > 0 && ` · ${t('compare.left_out', { n: s.left_out })}`)),
        h('dl', {}, [['days', num(s.days, 2)], ['revenue', num(s.revenue)], ['cost', num(s.cost)], ['profit', h('b', { class: tone(s.profit) }, `${num(s.profit)} ${s.currency}`)]].map(([k, x]) => h('div', {}, h('dt', {}, t(`pnl.${k}`)), h('dd', { class: 'num' }, x)))), s.shares?.length > 0 && shareBar(s.shares))))))]
  },
})
async function copyText(text) {
  try { await navigator.clipboard.writeText(text) } catch { const f = byId('app').querySelector('textarea'); f?.select(); document.execCommand('copy') }
  say(t('compare.copied'))
}
function comparePicture() {
  const col = (x, tall, on) => [draw('rect', { x, y: 10, width: 46, height: 76, rx: 6, fill: 'var(--panel)', stroke: on ? 'var(--mode)' : 'var(--mode-line)', 'stroke-width': 2.5 }), draw('rect', { x: x + 11, y: 76 - tall, width: 24, height: tall, rx: 3, fill: on ? 'var(--mode)' : 'var(--mode-line)' })]
  return draw('svg', { width: 200, height: 96, viewBox: '0 0 200 96', fill: 'none', 'aria-hidden': 'true' }, col(18, 30), col(77, 52, true), col(136, 22))
}

/** Chooses up to eight options from all the estimates. What is chosen stays while the person looks for others. */
async function pickOptions() {
  const picked = new Set(comparing().ids)
  let rows = [], q = '', turn = 0
  const paint = () => me.redraw([h('div', { class: 'bar' }, finder(t('compare.find'), q, (x) => { q = x; read() }), h('span', { class: 'gap' }), h('span', { class: 'dim num', role: 'status' }, t('compare.count', { n: picked.size, most: MOST_OPTIONS }))),
    h('div', { class: 'picks' }, rows.length ? rows.map((e) => h('section', {}, h('h3', {}, e.name, e.sample ? h('span', { class: 'tag' }, t('widget.sample')) : null), h('div', { class: 'lines' }, e.options.map((o) => h('label', {}, h('input', { type: 'checkbox', checked: picked.has(o.id), disabled: !picked.has(o.id) && picked.size >= MOST_OPTIONS, onchange: (x) => { x.target.checked ? picked.add(o.id) : picked.delete(o.id); paint() } }), svg(KIND_ICON[o.kind], 15), h('span', { class: 'nm' }, h('b', {}, o.name), ' ', h('small', { class: 'dim' }, [o.vessel, freightOf(o), way(o)].filter(Boolean).join(' · '))), h('span', { class: `num ${tone(o.profit)}` }, num(o.profit), ' ', h('small', { class: 'dim' }, o.currency))))))) : h('p', { class: 'dim' }, t('compare.no_match')))],
  [h('span', { class: 'gap' }), btn(t('act.cancel'), () => me.close()), btn(t('act.apply'), () => run(async () => { const old = comparing().ids.filter((x) => picked.has(x)); await keepCompare({ ids: [...old, ...[...picked].filter((x) => !old.includes(x))] }); me.close(true) }), 'main', { id: 'win-apply', disabled: picked.size < 2 })])
  const read = async () => { const mine = ++turn; try { const got = await call('estimates.list', { q, sort: 'updated', desc: true, offset: 0, limit: 100 }); if (mine === turn && W.open === me) { rows = got.rows; paint() } } catch (e) { sayError(e) } }
  const me = win({ title: t('compare.pick'), w: 680, h: 520, body: [] })
  await read()
}
