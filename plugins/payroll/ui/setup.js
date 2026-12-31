// Items, rates and settings. Everything is changed in its row. What moves the pay in an open ledger is shown before it is kept.
let I = null
/** What was not taken yet, by box: the text and why. */
const WRONG = {}

/** The rows that are drawn: what each is called, by its `data-id`. */
let named = new Map()
function drawSetup(again = false) {
  if (U.tab !== 'setup' || !I) return
  if (again) delete painted['view-setup']
  const typedIn = TYPED.field?.closest?.('#view-setup tr[data-id]')?.dataset.id, was = named
  named = new Map([...I.items.map((i) => [`item-${i.id}`, i.name]), ...I.rates.map((r) => [`rate-${r.since}`, monthText(r.since)])])
  drawAround(() => paint('view-setup', [I.items, I.rates, I.first, I.settings, WRONG], () => [itemCard('pay'), itemCard('deduct'), rateCard(), settingsCard(), h('p', { class: 'hint', id: 'setup-note' }, t('setup.only_help'))]))
  if (typedIn && !named.has(typedIn)) sayGone('gone.item', { name: was.get(typedIn) ?? '' })
}

// ---------- one change ----------
let changes = Promise.resolve()
/** One after another. A box that is refused keeps its text and says why. */
function keep(key, value, work) {
  changes = changes.then(async () => {
    delete WRONG[key]
    try { await work() } catch (e) { WRONG[key] = { value, text: failText(e) } }
    drawSetup(true)
  })
  return changes
}
/** Tries it first: when the pay in an open ledger moves, a person decides. False: it was not kept. */
async function weigh(method, args) {
  const { months } = await call('trial', { method, args })
  if (months.length && !await askMoves(months)) return false
  await change(method, args)
  return true
}
const askMoves = (months) => new Promise((resolve) => {
  let ok = false
  openDialog({ id: 'moves', title: () => t('setup.moves'), onclose: () => resolve(ok), make: (close) => ({
    body: h('div', { class: 'moves' }, months.map((m) => {
      const by = m.to - m.from
      return h('section', { 'data-id': m.month }, h('p', {}, by ? t(by > 0 ? 'setup.moved_up' : 'setup.moved_down', { month: monthText(m.month), won: won(Math.abs(by)) }) : t('setup.moved_even', { month: monthText(m.month) })),
        h('div', { class: 'scroll' }, h('table', { class: 'table pin' }, h('tbody', {}, m.lines.slice(0, 50).map((l) => h('tr', { 'data-id': l.staff }, h('th', { scope: 'row' }, l.name), h('td', { class: 'num' }, `${comma(l.from)} → ${comma(l.to)}`), h('td', { class: 'num' }, h('b', {}, signed(l.to - l.from)))))))),
        m.lines.length > 50 && h('p', { class: 'hint' }, t('setup.more_people', { n: m.lines.length - 50 })))
    })),
    foot: [btn(t('common.cancel'), () => close(), '', { id: 'moves-cancel' }), btn(t('setup.go'), () => { ok = true; close() }, 'accent', { id: 'moves-ok', 'data-first': true })],
  }) })
})

/** A box that is kept when it is left or Enter is pressed. */
function box(key, shown, label, commit, extra = {}) {
  const wrong = WRONG[key]
  const done = (el) => {
    if (wrong ? el.value === wrong.value : el.value === shown) return
    if (el.value === shown) { delete WRONG[key]; return drawSetup(true) }
    keep(key, el.value, () => commit(el.value))
  }
  return [h('input', { type: 'text', id: key, value: wrong?.value ?? shown, autocomplete: 'off', 'aria-label': label, 'aria-invalid': wrong && 'true', ...extra,
    onblur: (e) => done(e.target), onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) e.target.blur() } }), wrong && h('span', { class: 'bad', role: 'alert' }, wrong.text)]
}

// ---------- items ----------
function itemCard(side) {
  const pay = side === 'pay', all = I.items.filter((i) => i.side === side)
  const cols = pay ? ['item', 'kind', 'unit', 'times', 'ordinary', 'free', 'use'] : ['item', 'kind', 'how', 'use']
  return h('section', { class: 'card', id: 'items-' + side },
    h('header', {}, h('h2', {}, t('setup.' + side)), h('span', { class: 'gap' }), btn([svg('plus', 14), t('setup.add')], () => openItem(side), 'small', { id: pay ? 'add-item' : 'add-deduct' })),
    pay && h('p', { class: 'hint' }, t('setup.ordinary_hint')),
    h('div', { class: 'scroll' }, h('table', { class: 'table pin inrow' },
      h('thead', {}, h('tr', {}, cols.map((k) => h('th', { scope: 'col' }, t('setup.' + k))), h('th', { scope: 'col' }, unseen(t('setup.order'))))),
      h('tbody', {}, all.map((i, n) => itemRow(i, n, all, pay))))))
}
function itemRow(i, n, all, pay) {
  const id = (k) => `item-${i.id}-${k}`, law = i.kind === 'law', timed = i.kind === 'hours' || i.kind === 'days', none = () => h('span', { class: 'none' }, '-')
  const save = (k, v) => keep(id(k), null, () => weigh('item.save', { id: i.id, [k]: v }))
  const label = (k) => `${i.name} ${t('setup.' + k)}`
  const tick = (k, off = false) => h('td', {}, h('input', { type: 'checkbox', id: id(k), checked: i[k === 'use' ? 'active' : k], disabled: off, 'aria-label': label(k), onchange: (e) => save(k === 'use' ? 'active' : k, e.target.checked) }), whyNot(id(k === 'use' ? 'active' : k)))
  const move = (by) => () => keep(id('order'), null, () => { const ids = all.map((x) => x.id); [ids[n], ids[n + by]] = [ids[n + by], ids[n]]; return change('item.order', { ids }) })
  return h('tr', { 'data-id': `item-${i.id}`, class: i.active ? '' : 'off' },
    h('th', { scope: 'row' }, law ? i.name : box(id('name'), i.name, label('item'), (x) => weigh('item.save', { id: i.id, name: x }), { maxlength: 30 })),
    h('td', {}, t('kind.' + i.kind)),
    pay ? [
      h('td', {}, timed ? [select(i.own ? 'own' : '', [['', t('setup.unit_hourly')], ['own', t('setup.unit_own')]], (v) => save('own', v === 'own'), { id: id('own'), 'aria-label': label('unit') }), whyNot(id('own'))] : none()),
      h('td', { class: 'times' }, timed ? box(id('times'), decimal(i.times), label('times'), (x) => weigh('item.save', { id: i.id, times: x.trim().replace(',', '.') }), { class: 'num', inputmode: 'decimal', maxlength: 5 }) : none()),
      i.kind === 'month' ? tick('ordinary') : h('td', {}, none()),
      h('td', {}, select(i.free, ['', 'meal', 'car', 'child'].map((k) => [k, t('free.' + (k || 'none'))]), (v) => save('free', v), { id: id('free'), 'aria-label': label('free') }), whyNot(id('free'))),
    ] : h('td', { class: 'calc-way' }, t('setup.how_' + (law ? i.code : i.kind))),
    law ? h('td', {}, h('span', { class: 'hint' }, t('setup.always'))) : tick('use'),
    h('td', {}, h('div', { class: 'row-acts' }, icoBtn('up', t('setup.up', { name: i.name }), move(-1), { id: id('up'), disabled: n === 0 }), icoBtn('down', t('setup.down', { name: i.name }), move(1), { id: id('down'), disabled: n === all.length - 1 }),
      law ? h('span', { class: 'icon' }) : icoBtn('trash', t('setup.drop', { name: i.name }), () => dropItem(i), { id: id('drop') }))))
}
const whyNot = (key) => WRONG[key] && h('span', { class: 'bad', role: 'alert' }, WRONG[key].text)
const dropItem = (i) => once('drop-item', async () => {
  try { await call('trial', { method: 'item.delete', args: { id: i.id } }) } catch (e) {
    if (!/error\.item_used/.test(String(e?.message))) throw e
    return say(failText(e), { ms: 8000, act: i.active ? [t('setup.retire'), () => keep(`item-${i.id}-active`, null, () => weigh('item.save', { id: i.id, active: false }))] : null })
  }
  if (await confirmAsk(t('setup.drop_title', { name: i.name }), t('setup.drop_body'), t('common.delete'), true)) await owned(() => change('item.delete', { id: i.id }))
})

/** A new item or a new line of rates: `st` holds the fields, `save` gives what is wrong by field, or closes. */
function openForm(id, title, st, make, save) {
  const first = JSON.stringify(st), bad = {}
  const go = () => once(id, async () => {
    for (const k of Object.keys(bad)) delete bad[k]
    try { if (await save()) return me.close(true) } catch (e) { bad[REASONS[/bad\.([a-z_]+)/.exec(String(e?.message))?.[1]] ?? 'name'] = failText(e) }
    me.draw()
    me.box.querySelector('[aria-invalid="true"]')?.focus()
  })
  const text = (k, extra = {}) => h('input', { type: 'text', id: `${id}-${k}`, value: st[k], autocomplete: 'off', 'aria-invalid': bad[k] && 'true', oninput: (e) => { st[k] = e.target.value }, ...extra })
  const me = openDialog({ id, title, guard: () => JSON.stringify(st) !== first, make: (close) => ({
    body: h('div', { class: 'stack', onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && e.target.matches('input[type=text]')) go() } }, make({ text, bad, draw: () => me.draw() })),
    foot: [btn(t('common.cancel'), () => close(), '', { id: id + '-cancel' }), btn(t('setup.add_do'), go, 'accent', { id: id + '-save' })],
  }) })
}
const REASONS = { item_name: 'name', item_same: 'name', item_kind: 'kind', times: 'times', free: 'free', rate_since: 'since', rate_same: 'since', rate_limits: 'low', rate: 'pension' }
function openItem(side) {
  const st = { side, name: '', kind: 'month', own: '', times: '1.5', ordinary: false, free: '' }
  openForm('item', () => t('setup.add'), st, ({ text, bad, draw }) => {
    const pay = st.side === 'pay', timed = pay && ['hours', 'days'].includes(st.kind)
    const pick = (k, list) => select(st[k], list, (v) => { st[k] = v; if (k === 'side' && v === 'deduct' && !['month', 'once'].includes(st.kind)) st.kind = 'month'; draw() }, { id: 'item-' + k })
    return h('div', { class: 'form' },
      field(t('setup.side'), pick('side', [['pay', t('setup.pay')], ['deduct', t('setup.deduct')]])),
      field(t('setup.item'), text('name', { maxlength: 30, 'data-first': true }), { bad: bad.name }),
      field(t('setup.kind'), pick('kind', (pay ? ['month', 'hours', 'days', 'once'] : ['month', 'once']).map((k) => [k, t('kind.' + k)])), { bad: bad.kind }),
      timed && field(t('setup.unit'), pick('own', [['', t('setup.unit_hourly')], ['own', t('setup.unit_own')]])),
      timed && field(t('setup.times'), text('times', { class: 'num', inputmode: 'decimal', maxlength: 5 }), { bad: bad.times }),
      pay && field(t('setup.free'), pick('free', ['', 'meal', 'car', 'child'].map((k) => [k, t('free.' + (k || 'none'))]))),
      pay && st.kind === 'month' && h('div', { class: 'field wide' }, check(t('setup.ordinary'), st.ordinary, (on) => { st.ordinary = on }, { id: 'item-ordinary' }), h('span', { class: 'hint' }, t('setup.ordinary_hint'))))
  }, () => weigh('item.save', { side: st.side, name: st.name, kind: st.kind, ...(st.side === 'pay' && { own: !!st.own, times: st.times.trim().replace(',', '.'), ordinary: st.ordinary, free: st.free }) }))
}

// ---------- rates ----------
const SHARES = ['pension', 'health', 'care', 'employ'], LIMITS = ['low', 'high']
/** As the server reads them. What is not a number goes as it is, and is refused there. */
const sent = (k, text) => { const n = SHARES.includes(k) ? Number(text.trim().replace(/\s*%$/, '').replace(',', '.') || NaN) : readMoney(text); return Number.isFinite(n) ? n : 'x' }
const shownRate = (r, k) => SHARES.includes(k) ? decimal(r[k]) : comma(r[k])
const pctSign = (el) => h('span', { class: 'pct' }, el, h('span', { 'aria-hidden': 'true' }, '%'))
function rateCard() {
  const cell = (r, k) => {
    const key = `rate-${r.since}-${k}`, pct = SHARES.includes(k)
    // Changing the share that had to be checked is checking it.
    const [el, why] = box(key, shownRate(r, k), `${monthText(r.since)} ${t('setup.' + k)}`, (x) => weigh('rate.save', { since: r.since, [k]: sent(k, x), check: r.check && k !== 'employ' }), { class: 'num', inputmode: 'decimal', maxlength: pct ? 7 : 13 })
    return h('td', { class: pct ? 'share' : 'limit' }, pct ? pctSign(el) : el, why, k === 'care' && h('span', { class: 'hint' }, t('setup.care_share', { pct: new Intl.NumberFormat(lang, { minimumFractionDigits: 2 }).format(r.care_share) })))
  }
  return h('section', { class: 'card', id: 'rates' },
    h('header', {}, h('h2', {}, t('setup.rates')), h('span', { class: 'gap' }), !I.first && btn(t('setup.reset'), resetRates, 'small quiet', { id: 'reset-rates' }), btn([svg('plus', 14), t('setup.add_rate')], openRate, 'small', { id: 'add-rate' })),
    h('p', { class: 'hint' }, t('setup.rates_hint', { day: dayText('2026-12-29') })),
    I.rates.filter((r) => r.check).map((r) => h('div', { class: 'note warn asks', 'data-id': `check-${r.since}` }, h('p', {}, t('setup.employ_check', { month: monthText(r.since) })), btn(t('setup.checked'), () => keep('rate-check', null, () => change('rate.save', { since: r.since, check: false })), 'small', { id: 'rate-checked-' + r.since }))),
    whyNot('rate-check') || null,
    h('div', { class: 'scroll' }, h('table', { class: 'table pin inrow' },
      h('thead', {}, h('tr', {}, ['since', ...SHARES, ...LIMITS].map((k) => h('th', { scope: 'col' }, t('setup.' + k))), h('th', { scope: 'col' }, unseen(t('common.delete'))))),
      h('tbody', {}, I.rates.map((r, n) => h('tr', { 'data-id': `rate-${r.since}` }, h('th', { scope: 'row' }, monthText(r.since), r.check && h('div', {}, tag(t('setup.unsure'), 'warn'))), [...SHARES, ...LIMITS].map((k) => cell(r, k)),
        h('td', {}, n > 0 && icoBtn('trash', t('setup.drop', { name: monthText(r.since) }), () => dropRate(r), { id: `rate-${r.since}-drop` }))))))))
}
const dropRate = (r) => once('drop-rate', async () => {
  if (await confirmAsk(t('setup.drop_title', { name: sinceText(r.since) }), t('setup.drop_rate_body'), t('common.delete'), true)) await owned(() => weigh('rate.delete', { since: r.since }))
})
const resetRates = () => once('reset-rates', async () => {
  if (await confirmAsk(t('setup.reset_title'), t('setup.reset_body'), t('setup.reset'), true)) await owned(() => weigh('rate.delete', { all: true }))
})
function openRate() {
  const last = I.rates.at(-1), now = S.today.slice(0, 7)
  const st = { since: monthPlus(last.since > now ? last.since : now, 1) }
  for (const k of [...SHARES, ...LIMITS]) st[k] = shownRate(last, k)
  openForm('rate', () => t('setup.add_rate'), st, ({ text, bad }) => [
    monthPick('rate-since', t('setup.since'), st.since, (m) => { st.since = m }, { bad: bad.since }),
    h('div', { class: 'form' }, [...SHARES, ...LIMITS].map((k) => field(t('setup.' + k), SHARES.includes(k) ? pctSign(text(k, { class: 'num', inputmode: 'decimal', maxlength: 7 })) : text(k, { class: 'num', inputmode: 'numeric', maxlength: 13 }), { bad: bad[k] })))],
  () => {
    if (I.rates.some((r) => r.since === st.since)) throw new Error('bad.rate_same')
    return weigh('rate.save', { since: st.since, check: false, ...Object.fromEntries([...SHARES, ...LIMITS].map((k) => [k, sent(k, st[k])])) })
  })
}

// ---------- settings ----------
function settingsCard() {
  const s = I.settings, save = (k, v) => keep('set-' + k, null, () => weigh('settings.save', { [k]: v }))
  const [company, why] = box('set-company', s.company, t('setup.company'), (x) => weigh('settings.save', { company: x }), { maxlength: 60 })
  const tick = (k) => h('div', {}, check([t('setup.' + k), h('span', { class: 'hint' }, t(`setup.${k}_hint`))], s[k], (on) => save(k, on), { id: 'set-' + k }), whyNot('set-' + k))
  return h('section', { class: 'card', id: 'settings' }, h('header', {}, h('h2', {}, t('setup.settings'))),
    h('div', { class: 'settings' },
      field(t('setup.company'), company, { bad: why && WRONG['set-company'].text, hint: t('setup.company_hint') }),
      h('div', { class: 'field', role: 'group', 'aria-label': t('setup.pay_day') }, h('span', { class: 'label' }, t('setup.pay_day')), h('div', { class: 'months' },
        select(String(s.pay_next), [['false', t('setup.same_month')], ['true', t('setup.next_month')]], (v) => save('pay_next', v === 'true'), { id: 'set-pay_next', 'aria-label': t('setup.pay_month') }),
        select(String(s.pay_day), [['0', t('setup.last_day')], ...Array.from({ length: 28 }, (_, n) => [String(n + 1), dates({ day: 'numeric' }).format(new Date(2026, 0, n + 1))])], (v) => save('pay_day', Number(v)), { id: 'set-pay_day', 'aria-label': t('setup.pay_day') })),
      h('span', { class: 'hint' }, t('setup.pay_day_hint')), whyNot('set-pay_day'), whyNot('set-pay_next')),
      tick('prorate'), tick('check_times')))
}
