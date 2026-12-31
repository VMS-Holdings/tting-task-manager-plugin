// What is owed to each vendor, by how long it is over.
const OWED = { day: null, by: 'due', span: 30, open: new Set() }
const owedArgs = () => ({ day: OWED.day ?? S?.today, by: OWED.by, span: OWED.span })
const bucketNames = (d) => [t(d.by === 'due' ? 'owed.not_yet' : 'owed.same_day'), ...[0, 1, 2, 3].map((i) => `${comma(i * d.span + 1)}-${comma((i + 1) * d.span)}`), t('owed.older')]

SCREENS.owed = {
  read: async () => call('owed.get', S || OWED.day ? owedArgs() : { ...owedArgs(), day: (await call('state')).today }),
  draw(d) {
    const names = bucketNames(d)
    const amount = (n, look = '') => h('td', { class: `num ${n === 0 ? 'zero' : n < 0 ? 'neg' : ''} ${look}` }, fmt.amount(n))
    const flip = (r) => () => { OWED.open.has(r.vendor_id) ? OWED.open.delete(r.vendor_id) : OWED.open.add(r.vendor_id); drawAround(show) }
    const setSpan = (e) => { const n = parseNumber(e.target.value, 1); if (!(n >= 1 && n <= 365)) { e.target.value = d.span; return say(t('owed.span_wrong'), { error: true }) } OWED.span = n; reload() }
    const file = (what) => (e) => saveFiles({ what, ...owedArgs() }, e.currentTarget)
    const total = d.buckets.reduce((a, n) => a + Math.max(n, 0), 0)
    return [
      h('div', { class: 'bar' }, h('h1', {}, t('tabs.owed')), h('input', { type: 'date', id: 'owed-day', value: d.day, 'aria-label': t('owed.day'), style: 'width:140px', onchange: (e) => { OWED.day = e.target.value || null; reload() } }),
        seg([['due', t('owed.by_due'), { id: 'owed-by-due' }], ['day', t('owed.by_day'), { id: 'owed-by-day' }]], d.by, (v) => { OWED.by = v; reload() }, t('owed.by')),
        h('label', { class: 'pair' }, h('input', { class: 'num', type: 'text', inputmode: 'numeric', id: 'owed-span', value: d.span, 'aria-label': t('owed.span'), onchange: setSpan }), t('owed.each')), h('span', { class: 'gap' }),
        d.rows.length > 0 && [btn(t('owed.pdf'), file('owed_pdf'), '', { id: 'owed-pdf' }), btn(t('owed.xlsx'), file('owed_xlsx'), '', { id: 'owed-xlsx' })]),
      d.drafts > 0 && h('div', { class: 'banner', style: 'margin:0 0 8px' }, h('span', {}, t('owed.drafts', { n: d.drafts })), link(t('owed.see_drafts'), () => { Object.assign(BILLS, { q: '', tile: 'draft', states: [], unpaid: false, pages: 1 }); go('bills') })),
      !d.rows.length ? emptyState(t('owed.empty'), t('owed.empty_body'), [btn(t('owed.to_bills'), () => go('bills'))]) : [
        h('div', { class: 'figures' }, h('div', {}, h('span', {}, t('owed.sum')), h('b', {}, fmt.money(d.sum))), h('div', {}, h('span', {}, t('owed.late')), h('b', { class: d.late ? 'bad' : '' }, fmt.money(d.late)))),
        total > 0 && h('div', { class: 'ages', 'aria-hidden': 'true' }, d.buckets.map((n, i) => n > 0 && h('i', { class: `a${i}`, style: `flex:${n / total}`, title: `${names[i]} ${fmt.money(n)}` }))),
        h('div', { class: 'box wide', tabindex: 0, role: 'region', 'aria-label': t('tabs.owed') }, h('table', { class: 'tbl owed' },
          h('thead', {}, h('tr', {}, h('th', {}, t('fields.vendor')), names.map((n) => h('th', { class: 'num' }, n)), h('th', { class: 'num' }, t('fields.total')))),
          h('tbody', {}, d.rows.map((r) => {
            const open = OWED.open.has(r.vendor_id)
            return [h('tr', { 'data-id': r.vendor_id }, h('td', {}, h('button', { class: 'open fold', type: 'button', 'aria-expanded': open, onclick: flip(r) }, svg(open ? 'down' : 'right', 14), h('span', { class: 'clip' }, r.vendor))), r.buckets.map((n, i) => amount(n, i && n ? `a${i}` : '')), amount(r.sum, 'strong')),
              open && r.bills.map((b) => h('tr', { class: 'inner', 'data-id': `b${b.id}` }, h('td', {}, link(b.number, () => go(`bills/${b.id}`)), h('span', { class: 'sub' + (b.late > 0 ? ' bad' : '') }, `${fmt.day(d.by === 'due' ? b.due : b.day)}${b.late > 0 ? ` · ${t('day.late', { n: b.late })}` : ''}`)), r.buckets.map((_, i) => (i === b.bucket ? amount(b.left) : h('td', {}))), h('td', {}))),
              open && h('tr', { class: 'inner', 'data-id': `v${r.vendor_id}` }, h('td', { colspan: 8 }, link(t('owed.vendor'), () => openVendor(r.vendor_id), { class: 'link hint', 'aria-label': t('owed.vendor_of', { name: r.vendor }) })))]
          })), h('tfoot', {}, h('tr', {}, h('td', {}, t('owed.all')), d.buckets.map((n) => amount(n)), amount(d.sum)))))],
    ]
  },
}
