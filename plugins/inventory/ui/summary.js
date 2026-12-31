// What came in and went out over a period, by item and by day.
(() => {
  const NUMS = ['in', 'out', 'adjust', 'end']
  const V = { period: null, query: '', daily: false, by: 'item', up: true, data: null, error: null }
  let ticket = 0

  const showNum = (key, n) => (key === 'in' ? signed(n) : key === 'out' ? signed(-n) : key === 'adjust' ? signed(n) : amount(n).replace('-', '−'))
  const cell = (key, n) => h('td', { class: `num${n ? (key === 'end' ? (n < 0 ? ' c-low' : '') : ` c-${key}`) : ' zero'}`, 'data-label': t(`summary.${key}`) }, showNum(key, n))
  const nameOf = (row) => { const item = itemOf(row.item.id); return item ? { ...row.item, name: item.name, line: item.line, photo: item.photo } : row.item }
  const fits = (row) => {
    const item = itemOf(row.item.id)
    return item ? matches(item, V.query) : words(V.query).every((w) => `${row.item.name}\n${row.item.line}`.toLowerCase().includes(w))
  }
  const ordered = (rows) => [...rows].sort((a, b) => (V.by === 'item' ? 0 : a[V.by] - b[V.by]) * (V.up ? 1 : -1) || (V.by === 'item' && !V.up ? byName(b.item, a.item) : byName(a.item, b.item)))
  const add = (rows) => Object.fromEntries(NUMS.map((k) => [k, sum(rows.map((r) => r[k]))]))
  const pick = (rows) => (V.query.trim() ? rows.filter(fits) : rows)
  const dayName = (day) => { const [y, m, d] = day.split('-').map(Number); return `${day} (${new Intl.DateTimeFormat(lang, { weekday: 'short' }).format(new Date(y, m - 1, d))})` }

  function line(row, day = '') {
    const item = nameOf(row)
    return h('tr', { 'data-id': `${day}${item.id}` }, h('td', { class: 'pin' }, item.gone ? h('span', { class: 'sum-item' }, thing(item, 36)) : h('button', { class: 'sum-item', type: 'button', onclick: () => go('item', { id: item.id }) }, thing(item, 36))), NUMS.map((k) => cell(k, row[k])))
  }
  const dayLine = (day, rows, total) => h('tr', { class: 'day' }, h('th', { scope: 'rowgroup', class: 'pin' }, dayName(day), h('span', { class: 'sub' }, t('list.items', { n: rows.length }))), NUMS.map((k) => cell(k, total[k])))
  function sortBy(key) {
    if (V.by === key) V.up = !V.up
    else { V.by = key; V.up = key === 'item' }
    drawTable()
    byId('sum-body')?.querySelector(`[data-sort="${key}"]`)?.focus()
  }
  const head = (key) => h('th', { class: key === 'item' ? 'pin' : 'num', 'aria-sort': V.by === key ? (V.up ? 'ascending' : 'descending') : 'none' },
    h('button', { type: 'button', 'data-sort': key, id: `sort-${key}`, onclick: () => sortBy(key) }, t(key === 'item' ? 'field.item' : `summary.${key}`), V.by === key && svg(V.up ? 'up' : 'down', 13)))

  function drawTable() {
    const box = byId('sum-body')
    if (!box) return
    const excel = byId('sum-excel')
    excel.disabled = true
    if (V.error) return refill(box, h('div', { class: 'empty' }, h('p', {}, errorText(V.error)), btn(t('error.retry'), read)))
    if (!V.data) return refill(box)
    if (!V.data.rows.length) return refill(box, emptyView(null, t('summary.empty'), [btn(t('summary.change'), () => byId('period').click(), { icon: 'calendar' })]))
    const rows = ordered(pick(V.data.rows))
    if (!rows.length) return refill(box, emptyView(null, t('find.none_for', { text: V.query.trim() }), [btn(t('find.clear'), () => { V.query = ''; byId('find').value = ''; byId('find').dispatchEvent(new Event('input')); drawTable() })], { art: false }))
    excel.disabled = false
    const body = h('tbody'), total = V.query.trim() ? add(rows) : V.data.total
    const lines = V.daily ? V.data.days.flatMap((d) => { const of = ordered(pick(d.rows)); return of.length ? [() => dayLine(d.day, of, V.query.trim() ? add(of) : d.total), ...of.map((r) => () => line(r, `${d.day}/`))] : [] }) : rows.map((r) => () => line(r))
    const top = box.firstElementChild?.scrollTop ?? 0
    const grown = stockGrow(body, lines, (make) => make(), { tail: () => h('tr') })
    refill(box, h('div', { class: 'scroll', id: 'sum-scroll' }, h('table', { class: `sum${V.daily ? ' daily' : ''}` }, h('thead', {}, h('tr', {}, head('item'), NUMS.map(head))), body,
      h('tfoot', {}, h('tr', {}, h('td', { class: 'pin' }, t('summary.total'), h('span', { class: 'sub' }, t('list.items', { n: rows.length }))), NUMS.map((k) => cell(k, total[k])))))))
    if (top) { grown.all(); box.firstElementChild.scrollTop = top }
  }
  async function read() {
    const mine = ++ticket
    V.error = null
    try {
      const data = await busy(() => call('summary', spanOf(V.period)))
      if (mine !== ticket) return
      V.data = data
    } catch (e) {
      if (mine !== ticket) return
      V.error = e
    }
    drawAround(drawTable)
  }
  function drawPeriod() {
    refill('sum-period', periodPicker({ value: V.period, onchange: (p) => { V.period = p; V.data = null; drawPeriod(); drawTable(); byId('period').focus(); read() } }))
  }
  const tab = (daily, key) => h('button', { type: 'button', id: daily ? 'sum-daily' : 'sum-whole', 'aria-pressed': String(V.daily === daily), onclick: () => {
    V.daily = daily
    byId('sum-daily').setAttribute('aria-pressed', String(daily))
    byId('sum-whole').setAttribute('aria-pressed', String(!daily))
    const at = byId('sum-body').firstElementChild
    if (at) at.scrollTop = 0
    drawTable()
  } }, t(key))
  const save = () => keepFile(() => call('export', { what: 'summary', ...spanOf(V.period), daily: V.daily, ...(V.query.trim() && { ids: [...new Set(pick(V.data.rows).map((r) => r.item.id))] }) }))

  PAGES.summary = {
    fixed: true,
    draw(root) {
      // A named period follows the calendar: "today" of yesterday is not today.
      V.period = V.period?.preset ? periodOf(V.period.preset) : V.period ?? periodOf('d30')
      V.data = null
      refill(root, heading(t('summary.title'), btn(t('act.excel'), save, { icon: 'download', id: 'sum-excel' })),
        h('div', { class: 'tools' }, h('span', { id: 'sum-period' }), finder({ value: V.query, oninput: (v) => { V.query = v; drawTable() } }), h('span', { class: 'gap' }), h('div', { class: 'seg', role: 'group' }, tab(false, 'summary.whole'), tab(true, 'summary.daily'))),
        h('div', { id: 'sum-body' }))
      drawPeriod()
      drawTable()
      read()
    },
    refresh() { read() },
  }
})()
