// Settings, with a sample statement beside them that follows every change before it is saved.
const { openSettings } = (() => {
const SHOW = ['balance', 'account', 'due', 'note']
const CURRENCIES = { of: (code) => { try { return new Intl.DisplayNames(lang, { type: 'currency' }).of(code) } catch { return code } } }

function openSettings() {
  if (!S) return
  const from = ({ prefs: p, currency }) => ({ us: { ...p.us }, currency, tax_rate: p.tax_rate, tax_mode: p.tax_mode, kind: p.term.kind, days: p.term.kind === 'days' ? p.term.days : 30, show: { ...p.show } })
  const s = from(S)
  const termOf = (x) => ({ kind: x.kind, days: x.kind === 'days' ? x.days : 0 })
  let sheet, turn = 0, timer
  const paper = h('div', { class: 'paper', id: 'prefs-preview' })

  function preview(wait = 200) {
    clearTimeout(timer)
    const mine = ++turn
    timer = setTimeout(async () => {
      try {
        const { html } = await call('statement.sample', { us: s.us, show: s.show, tax_mode: s.tax_mode })
        // The server escapes what people wrote.
        if (mine === turn) paper.innerHTML = html
      } catch (e) { if (mine === turn) sayError(e) }
    }, wait)
  }
  function make() {
    const days = h('span', { class: 'after', hidden: s.kind !== 'days' }, numBox(s.days, 0, (n) => { s.days = n }, { id: 'prefs-days', 'aria-label': t('customer.days') }))
    const us = (key) => { const label = t('prefs.' + (key === 'name' ? 'company' : key)); return field('us.' + key, label, textBox(s.us, key, { id: 'prefs-us-' + key, oninput: () => preview() })) }
    return h('div', { class: 'beside' },
      h('div', {},
        h('h3', {}, t('prefs.us')), h('p', { class: 'hint' }, t('prefs.us_hint')),
        us('name'), us('reg_no'), h('div', { class: 'pair' }, us('owner'), us('phone')), us('address'), us('account'),
        h('h3', { class: 'next' }, t('prefs.statement')),
        h('div', { class: 'ticks' }, SHOW.map((k) => tick(s.show[k], t('prefs.show_' + k), (on) => { s.show[k] = on; preview(0) }, { id: 'prefs-show-' + k }))),
        h('h3', { class: 'next' }, t('prefs.money')),
        field('tax_mode', t('prefs.tax_mode'), select(s.tax_mode, ['excluded', 'included', 'none'].map((m) => [m, t('tax.' + m)]), (m) => { s.tax_mode = m; preview(0) }, { id: 'prefs-tax-mode' })),
        field('tax_rate', t('prefs.tax_rate'), numBox(s.tax_rate, 2, (n) => { s.tax_rate = n }, { id: 'prefs-tax-rate' }), h('span', { class: 'hint' }, t('prefs.tax_rate_hint'))),
        field('term', t('prefs.term'), h('span', { class: 'term2' }, select(s.kind, [['days', t('customer.term_days')], ['next_month_end', t('customer.term_month')]], (k) => { s.kind = k; days.hidden = k !== 'days' }, { id: 'prefs-term' }), days)),
        field('currency', t('prefs.currency'), select(s.currency, S.currencies.map((c) => [c, `${c} · ${CURRENCIES.of(c)}`]), (c) => { s.currency = c }, { id: 'prefs-currency', disabled: !S.currency_open }), !S.currency_open && h('span', { class: 'hint' }, t('prefs.currency_fixed'))),
        h('p', { class: 'hint next' }, t('prefs.model'))),
      h('section', { class: 'sampled', 'aria-label': t('prefs.preview') }, h('h3', {}, t('prefs.preview')), paper))
  }
  async function save() {
    const wrong = {}
    if (s.tax_rate == null || Number.isNaN(s.tax_rate)) wrong.tax_rate = { key: 'bad.tax_rate' }
    if (s.kind === 'days' && (s.days == null || Number.isNaN(s.days))) wrong.term = { key: 'bad.term_days' }
    if (Object.keys(wrong).length) return showBad(wrong)
    const { base } = sheet, parts = Object.entries({ us: newIn(s.us, base.us), show: newIn(s.show, base.show) }).filter(([, v]) => Object.keys(v).length)
    const valuesOf = (x) => ({ currency: x.currency, tax_rate: x.tax_rate, tax_mode: x.tax_mode, term: termOf(x) })
    const args = { ...Object.fromEntries(parts), ...newIn(valuesOf(s), valuesOf(base)) }
    const out = await run(() => call('settings.save', args))
    if (!out || topSheet() !== sheet) return
    if (out.wrong) return showBad(out.wrong)
    shutSheet()
    say(t('prefs.saved'))
  }
  async function renew() {
    return () => {
      const both = merge(s, sheet.base, from(S))
      drawSheets()
      preview(0)
      if (both) sayBoth()
      return both
    }
  }
  sheet = openSheet({ id: 'settings', place: 'settings', title: () => t('tab.settings'), state: s, renew, wide: true, make, submit: save, foot: () => btn(t('act.save'), null, 'accent', { type: 'submit', id: 'prefs-save' }), onclose: () => { clearTimeout(timer); turn++ } })
  preview(0)
}
return { openSettings }
})()
