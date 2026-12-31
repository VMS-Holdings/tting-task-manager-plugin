// A table from a file or the clipboard: which column is what, what each line would do, and then all of it at once.
const COLUMNS = {
  parts: ['name', 'number', 'number_kind', 'spec', 'maker', 'gear', 'model', 'serial', 'unit', 'class', 'weight', 'min', 'max', 'lead_days', 'qty', 'place', 'ship', 'memo'],
  lines: ['name', 'number', 'spec', 'maker', 'gear', 'model', 'serial', 'qty', 'unit', 'memo'],
}
const FATE = { new: 'go', known: 'sea', bad: 'late' }
/** `kind`: 'parts' puts them into the stock, 'lines' gives `done` the lines and saves nothing. */
function importWin({ kind, ship = null, done }) {
  const ships = shownShips()
  let at = ship ?? (ships.length === 1 ? ships[0].id : null)
  let text = '', table = null, as = [], plan = null, busy = false, failed = null, mine = 0
  const read = async (source) => {
    if (busy) return
    const turnOf = ++mine
    busy = true; failed = null; win.draw()
    try {
      const r = await call('import.read', { for: kind, ...(await source()) })
      if (turnOf !== mine) return
      table = r; as = r.columns.map((c) => c.as)
      busy = false
      return check()
    } catch (e) { if (turnOf !== mine) return; failed = errText(e) }
    busy = false; win.draw()
  }
  const check = async () => {
    const turnOf = ++mine
    plan = null; failed = null; win.draw()
    try { const r = await call('import.check', { key: table.key, as, ship: kind === 'parts' ? at : ship }); if (turnOf === mine) plan = r } catch (e) { if (turnOf === mine) failed = errText(e) }
    if (turnOf === mine) win.draw()
  }
  const run = async () => {
    const r = await act(() => call('import.run', { key: table.key, as, ship: kind === 'parts' ? at : ship }))
    if (!r) return
    win.close(true)
    if (kind === 'parts') say([t('importing.added', { added: r.added, changed: r.changed }), r.bad > 0 && t('importing.left_out', { n: r.bad })].filter(Boolean).join(' '), { ms: 7000 })
    done?.(kind === 'lines' ? r.lines : r)
  }
  const back = () => { mine++; table = plan = failed = null; win.draw() }
  const first = () => [
    h('div', { class: 'drop' }, dropZone(t('importing.file'), (file) => read(async () => ({ token: await sendFile(file) })), { accept: '.xlsx,.csv,.tsv,.txt', id: 'import-file' }), h('span', { class: 'sub' }, t('importing.kinds'))),
    field(t('importing.paste'), h('textarea', { id: 'import-text', rows: 8, value: text, placeholder: t(`importing.sample_${kind}`), readOnly: busy, oninput: (e) => { const had = !!text.trim(); text = e.target.value; if (had !== !!text.trim()) win.draw() } })),
    busy && h('div', { class: 'waitbox' }, spin(), t('importing.reading')),
  ]
  const choose = (c, i) => h('th', {}, h('span', { class: 'clip' }, c.head || t('importing.no_head', { n: i + 1 })), pick(as[i] ?? '', [['', t('importing.skip')], ...COLUMNS[kind].map((k) => [k, t('importing.as.' + k)])], (v) => { as = as.map((x, j) => (j === i ? v || null : v && x === v ? null : x)); check() }, { class: as[i] ? 'set' : null, 'aria-label': t('importing.what_is', { head: c.head || i + 1 }) }))
  const shown = () => [...new Set(as.filter(Boolean))]
  const second = () => [
    kind === 'parts' && !as.includes('ship') && as.some((x) => ['qty', 'place'].includes(x)) && h('div', { class: 'ask' }, field(t('importing.ship'), pick(at ?? '', [['', t('importing.no_ship')], ...ships.map((s) => [s.id, s.name])], (v) => { at = v ? Number(v) : null; check() }))),
    h('div', { class: 'bar' }, h('h2', {}, t('importing.columns')), h('span', { class: 'sub' }, t('importing.n_rows', { n: table.n }))),
    h('div', { class: 'table columns' }, h('table', {}, h('thead', {}, h('tr', {}, table.columns.map(choose))), h('tbody', {}, table.rows.slice(0, 4).map((r) => h('tr', {}, table.columns.map((c, i) => h('td', { class: as[i] ? null : 'off' }, h('span', { class: 'name' }, r[i])))))))),
    h('div', { class: 'bar' }, h('h2', {}, t('importing.result')), plan ? ['new', 'known', 'bad'].filter((k) => plan[k] > 0).map((k) => state(t(`importing.n_${kind === 'lines' && k !== 'bad' ? 'ok' : k}`, { n: plan[k] }), FATE[k])) : !failed && spin()),
    plan && h('div', { class: 'table' }, h('table', {}, h('thead', {}, h('tr', {}, h('th', { class: 'num' }, t('importing.row')), h('th', {}, t('importing.fate')), shown().map((k) => h('th', {}, t('importing.as.' + k))))),
      h('tbody', {}, plan.rows.map((r) => h('tr', { 'data-id': r.row }, h('td', { class: 'num sub' }, r.row), h('td', {}, r.status === 'bad' ? h('span', { class: 'late' }, errText({ message: r.why })) : state(t(`importing.${kind === 'lines' ? 'ok' : r.status}`), FATE[r.status])), shown().map((k) => h('td', {}, h('span', { class: 'name plain' }, r.values[k])))))))),
  ]
  const good = () => (plan ? plan.new + plan.known : 0)
  const win = openWin({
    title: () => t(kind === 'parts' ? 'importing.parts' : 'importing.lines'), w: 820, dirty: () => !!table || !!text.trim(),
    body: () => [failed && h('div', { class: 'trouble' }, h('span', {}, failed), table && [h('span', { class: 'gap' }), btn(t('error.retry'), check)]), table ? second() : first()],
    foot: () => (table ? [btn(t('importing.other'), back, 'quiet'), h('span', { class: 'gap' }), btn(good() || !plan ? t('importing.go', { n: good() }) : t('importing.nothing'), run, 'main', { id: 'import-go', disabled: !good() })]
      : [h('span', { class: 'gap' }), btn(t('common.cancel'), () => win.close(), 'quiet'), btn(t('importing.next'), () => read(() => ({ text })), 'main', { id: 'import-next', disabled: busy || !text.trim() })]),
  })
}
