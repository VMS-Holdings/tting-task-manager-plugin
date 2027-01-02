// What is still owed: by customer and by invoice, by how late it is.
const AGING = { tab: 'contacts', as_of: null, by: 'due', span: 15, currency: null }
const LATE = ['b1', 'b2', 'b3', 'b4']
/** The days of a part of the time, for either length. */
const spanDays = (b, n) => (b === 'current' ? t('bucket.current') : b === 'b4' ? t('bucket.over', { n: n * 3 }) : t('bucket.days', { from: (Number(b[1]) - 1) * n + 1, to: Number(b[1]) * n }))

screens.aging = (route, root) => {
  let data = null, turn = 0
  const wide = new Set()
  if (route.tab || route.bucket || route.contact_id) AGING.tab = route.tab ?? 'invoices'
  const asOf = () => (AGING.as_of && AGING.as_of < S.today ? AGING.as_of : S.today)
  const args = () => ({ as_of: asOf(), by: AGING.by, span: AGING.span, ...(AGING.currency ? { currency: AGING.currency } : {}) })
  const title = h('div', { class: 'head' }), bar = h('div', { class: 'aging-bar' }), box = h('div', { class: 'aging-body' }, grayLines(6))
  const show = (to) => go({ at: 'aging', tab: 'invoices', ...to })

  function drawBar() {
    title.replaceChildren(h('div', { class: 'gap' }, h('h1', {}, t('nav.aging')), h('p', { class: 'dim' }, t('aging.as_of', { date: dayLong(asOf()) }))),
      btn([svg('file', 14), t('aging.export'), svg('down', 13)], (e) => menu(e.currentTarget, ['csv', 'xlsx'].map((f) => ({ label: t(`do.export_${f}`), act: `export-${f}`, run: () => exportAs(f) })), { right: true }), '', { id: 'more', 'aria-haspopup': 'menu', disabled: !data?.contacts.length }))
    const tab = (k) => h('button', { type: 'button', role: 'tab', 'data-tab': k, 'aria-selected': String(AGING.tab === k), onclick: () => { AGING.tab = k; go({ at: 'aging', tab: k }, { replace: true }) } }, t(`aging.tab_${k}`))
    const pick = (name, el) => h('label', { class: 'pick-one' }, h('span', {}, name), el)
    bar.replaceChildren(h('div', { class: 'tabs', role: 'tablist' }, tab('contacts'), tab('invoices')), h('div', { class: 'picks-line' },
      pick(t('aging.date'), h('input', { type: 'date', id: 'as-of', value: asOf(), max: S.today, onchange: (e) => { AGING.as_of = e.target.value && e.target.value < S.today ? e.target.value : null; if (e.target.value > S.today) say(t('aging.no_future'), { error: true }); read() } })),
      pick(t('aging.by'), select(AGING.by, [['due', t('col.due')], ['date', t('aging.by_date')]], (v) => { AGING.by = v; read() }, { id: 'aging-by' })),
      pick(t('aging.span'), select(String(AGING.span), [15, 30].map((n) => [String(n), t('aging.each', { n })]), (v) => { AGING.span = Number(v); read() }, { id: 'aging-span' })),
      data?.currencies.length > 1 && pick(t('form.currency'), select(data.currency, data.currencies.map((c) => [c, c]), (v) => { AGING.currency = v; read() }, { id: 'aging-currency' }))))
  }
  async function exportAs(format) {
    await attempt(async () => {
      const { files, names } = await call('export', { format, what: AGING.tab === 'contacts' ? 'aging_contact' : 'aging_invoice', ...args(), ...(AGING.tab === 'invoices' ? { contact_id: route.contact_id, bucket: route.bucket } : {}) })
      for (const f of files) await saveFile(f)
      say(t('say.file', { name: names[0] }))
    })
  }
  async function readSums() {
    const mine = ++turn, got = await call('aging', args())
    return () => {
      if (mine !== turn || !root.isConnected) return
      data = got
      drawBar()
      drawBox()
    }
  }
  async function read() {
    try { drawAround(await readSums()) } catch (e) { box.replaceChildren(failed(e, read)) }
  }
  const heading = (name) => h('div', { class: 'report-title' }, S.settings.me.company && h('small', {}, S.settings.me.company), h('h2', {}, name), h('small', {}, `${dayLong(asOf())}, ${data.currency}`))
  function drawBox() {
    if (!data.contacts.length) return box.replaceChildren(h('div', { class: 'report' }, h('div', { class: 'empty' }, svg('check', 30), h('p', {}, t('aging.none')), h('div', {}, btn(t('new.invoice'), () => go({ at: 'form', kind: 'invoice' }))))))
    box.replaceChildren(AGING.tab === 'contacts' ? byContact() : byInvoice())
  }

  function byContact() {
    const cur = data.currency, buckets = ['current', ...LATE]
    const cell = (v, to, cls = '') => h('td', { class: `r ${cls}` }, zero(v) ? h('span', { class: 'dim' }, num('0', cur)) : link(num(v, cur), () => show(to)))
    const late = (c) => addUp(LATE.map((b) => c[b]))
    const row = (c) => {
      const open = wide.has(c.contact_id)
      return [h('tr', { 'data-id': `who-${c.contact_id}` }, h('td', { class: 'who' }, h('button', { class: 'icon sm only7', type: 'button', 'aria-expanded': String(open), 'aria-label': t('aging.unfold', { name: c.contact }), onclick: () => { if (open) wide.delete(c.contact_id); else wide.add(c.contact_id); drawBox() } }, svg(open ? 'down' : 'right', 14)), link(h('span', { class: 'cut' }, c.contact), () => go({ at: 'contacts', id: c.contact_id }))),
        buckets.map((b) => cell(c[b], { bucket: b, contact_id: c.contact_id }, 'not7')), h('td', { class: 'r only7' }, num(late(c), cur)), cell(c.total, { contact_id: c.contact_id }, 'strong')),
      open && buckets.filter((b) => !zero(c[b])).map((b) => h('tr', { class: 'only7 inner', 'data-id': `who-${c.contact_id}-${b}` }, h('td', { colspan: 2 }, spanDays(b, AGING.span)), cell(c[b], { bucket: b, contact_id: c.contact_id })))]
    }
    return h('section', { class: 'report' }, heading(t('aging.title_contacts')), h('table', { class: 'grid aging num' },
      h('thead', {}, h('tr', {}, h('th', {}, t('col.contact')), buckets.map((b) => h('th', { class: 'r not7' }, spanDays(b, AGING.span))), h('th', { class: 'r only7' }, t('bucket.late')), h('th', { class: 'r' }, t('sums.total')))),
      h('tbody', {}, data.contacts.map(row)),
      h('tfoot', {}, h('tr', {}, h('td', {}, t('sums.total')), buckets.map((b) => cell(data.sum[b], { bucket: b }, 'not7')), h('td', { class: 'r only7' }, num(late(data.sum), cur)), cell(data.sum.total, {})))))
  }

  function byInvoice() {
    const cur = data.currency, { contact_id, bucket } = route
    const groups = data.groups.filter((g) => !bucket || g.bucket === bucket).map((g) => {
      const rows = g.rows.filter((r) => !contact_id || r.contact_id === contact_id)
      return { bucket: g.bucket, rows, total: addUp(rows.map((r) => r.total)), balance: addUp(rows.map((r) => r.balance)) }
    }).filter((g) => g.rows.length)
    const chip = (text, rest) => h('span', { class: 'chip' }, h('span', { class: 'cut' }, text), icoBtn('x', t('aging.unpick', { name: text }), () => show(rest)))
    const who = contact_id && (S.contacts.find((c) => c.id === contact_id) ?? null)
    const line = (r) => h('tr', { 'data-doc': r.id, 'data-id': `doc-${r.id}`, onclick: () => go({ at: 'list', kind: 'invoice', id: r.id }) },
      h('td', { class: 'day hide7' }, dayShort(r.date)), h('td', { class: 'no' }, h('button', { class: 'link', type: 'button' }, h('span', { class: 'cut' }, r.number))), h('td', { class: 'hide7' }, stateTag(r)), h('td', { class: 'who' }, h('span', { class: 'cut' }, r.contact)),
      h('td', { class: 'r' }, r.age > 0 ? t('aging.days', { n: r.age }) : '-'), h('td', { class: 'r hide7' }, num(r.total, cur)), h('td', { class: 'r strong' }, num(r.balance, cur)),
      h('td', { class: 'act' }, h('button', { class: 'btn sm', type: 'button', onclick: (e) => { e.stopPropagation(); go({ at: 'mail', use: 'remind', doc_id: r.id }) } }, t('aging.remind'))))
    const head = [['date', 'hide7'], ['number'], ['state', 'hide7'], ['contact'], ['days', 'r'], ['total', 'r hide7'], ['balance', 'r']]
    return h('section', { class: 'report' }, heading(t('aging.title_invoices')),
      (who || bucket) && h('div', { class: 'chips' }, who && chip(label(who), { bucket }), bucket && chip(spanDays(bucket, AGING.span), { contact_id })),
      groups.length ? h('table', { class: 'grid aging num' },
        h('thead', {}, h('tr', {}, head.map(([k, cls]) => h('th', { class: cls }, t(`col.${k}`))), h('th', {}, h('span', { class: 'unseen' }, t('aging.remind'))))),
        h('tbody', {}, groups.map((g) => [h('tr', { class: 'group' }, h('td', { colspan: 2 }, spanDays(g.bucket, AGING.span)), h('td', { class: 'hide7' }), h('td', { class: 'hide7' }), h('td', {}), h('td', { class: 'r hide7' }, num(g.total, cur)), h('td', { class: 'r' }, num(g.balance, cur)), h('td', {})), g.rows.map(line)])),
        h('tfoot', {}, h('tr', {}, h('td', { colspan: 2 }, t('sums.total')), h('td', { class: 'hide7' }), h('td', { class: 'hide7' }), h('td', {}), h('td', { class: 'r hide7' }, num(addUp(groups.map((g) => g.total)), cur)), h('td', { class: 'r' }, num(addUp(groups.map((g) => g.balance)), cur)), h('td', {}))))
        : h('div', { class: 'empty' }, h('p', {}, t('form.no_match')), h('div', {}, btn(t('act.all'), () => show({})))))
  }

  root.refresh = readSums
  root.move = (r) => {
    if (r.at !== 'aging') return false
    route = r
    if (r.tab || r.bucket || r.contact_id) AGING.tab = r.tab ?? 'invoices'
    drawBar()
    if (data) drawBox()
    box.scrollTop = 0
    return true
  }
  drawBar()
  root.replaceChildren(title, bar, box)
  return read()
}
