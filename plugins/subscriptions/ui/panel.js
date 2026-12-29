// The panel at the side: one subscription, or the currency and its rates.
let P = null
function openPanel(p) {
  P = { bad: {}, back: spot(document.activeElement), was: JSON.stringify(p.state), ...p }
  byId('app').inert = true
  drawPanel()
  const first = byId('panel').querySelector(P.first) ?? byId('close')
  first.focus()
  first.select?.()
}
function drawPanel() {
  if (!P) return put('panel')
  const at = spot(document.activeElement), top = byId('panel').querySelector('form')?.scrollTop ?? 0
  put('panel', h('div', { class: 'scrim', onclick: closePanel }), h('div', { class: 'sheet', role: 'dialog', 'aria-modal': 'true', 'aria-label': P.title },
    h('header', {}, h('h2', {}, P.title), icoBtn('x', t('panel.close'), closePanel, { id: 'close' })),
    h('form', { novalidate: true, onsubmit: (e) => { e.preventDefault(); P?.submit() } }, P.make(P.state), h('footer', {}, P.foot?.(), h('span', { class: 'gap' }), h('button', { class: 'btn accent', type: 'submit', id: 'keep' }, t('panel.save'))))))
  byId('panel').querySelector('form').scrollTop = top
  if (at && document.activeElement === document.body) byId('panel').querySelector(at)?.focus({ preventScroll: true })
}
async function closePanel() {
  if (!P || P.asking) return
  if (JSON.stringify(P.state) !== P.was) {
    P.asking = true
    const go = await confirmAsk(t('panel.leave_title'), t('panel.leave_body'), t('panel.leave'), true)
    if (!P) return
    P.asking = false
    if (!go) return
  }
  shutPanel()
}
function shutPanel() {
  const back = P?.back
  P = null
  byId('app').inert = false
  drawPanel()
  ;(back && document.querySelector(back) || byId('tab-' + U.tab) || box).focus({ preventScroll: true })
}
function showBad(bad) {
  P.bad = bad
  if (['url', 'note', 'remind'].some((k) => bad[k])) P.more = true
  drawPanel()
  byId('panel').querySelector('[aria-invalid]')?.focus()
}
function once(work) {
  let busy = false
  return async () => {
    if (busy) return
    busy = true
    try { await work() } catch (e) { sayError(e) } finally { busy = false }
  }
}
/** Takes the error off a box as soon as it is changed. */
function mended(name) {
  if (!P.bad[name]) return
  delete P.bad[name]
  byId('bad-' + name)?.remove()
  for (const el of byId('panel').querySelectorAll(`[aria-describedby="bad-${name}"]`)) { el.removeAttribute('aria-invalid'); el.removeAttribute('aria-describedby') }
}
function wrong(name, control) {
  const bad = P?.bad[name]
  if (bad) { control.setAttribute('aria-invalid', 'true'); control.setAttribute('aria-describedby', 'bad-' + name) }
  return bad && h('span', { class: 'bad', role: 'alert', id: 'bad-' + name }, t(bad))
}
const field = (name, label, control, ...more) => h('div', { class: 'field' }, h('label', { class: 'name', for: control.id }, t('field.' + label)), control, wrong(name, control), more)

// ---------- a subscription ----------
const UNITS = ['day', 'week', 'month', 'year']
const REMINDS = [0, 1, 3, 7, 14, 30]
const STATUSES = ['active', 'to_cancel', 'cancelled']
const alike = (name) => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '')

/** `sub`: the one to change, or nothing for a new one. `at`: the box to begin in. `note`, `undo`: what was just done to it. */
function openSub(sub, { at = 'name', note, undo } = {}) {
  const state = {
    name: sub?.name ?? '', amount: typed(sub?.amount, sub?.currency), currency: sub?.currency ?? S.currency, every: String(sub?.every ?? 1), unit: sub?.unit ?? 'month',
    date: sub?.next ?? '', trial: !!sub?.trial, autorenew: sub?.autorenew ?? true, category: sub?.category ?? 'other', remind: String(sub?.remind ?? 7), usage: sub?.usage ?? '',
    url: sub?.url ?? '', note: sub?.note ?? '', status: sub?.status ?? 'active', cancelled_on: sub?.cancelled_on ?? S.today,
  }
  const was = { ...state }
  const same = () => !!sub && state.amount === was.amount && state.currency === was.currency
  const item = () => {
    const { status, cancelled_on, ...s } = state
    return { ...s, date: s.date || null, usage: s.usage || null, remind: Number(s.remind), was_amount: same() ? sub.was_amount : null }
  }
  const tell = h('p', { class: 'tell', 'aria-live': 'polite' }), there = h('p', { class: 'hint warned', 'aria-live': 'polite' })
  const retell = later(() => call('sum', { items: [item()] }), (r) => { tell.textContent = tellText(state, r.rows[0], same() ? sub.amount : null) })
  const checkThere = () => {
    const name = alike(state.name)
    there.textContent = name && S.subs.some((s) => s.id !== sub?.id && s.currency === state.currency && alike(s.name) === name) ? t('panel.there') : ''
  }
  const set = (key, { bad = key, draw } = {}) => (v) => {
    state[key] = v
    mended(bad)
    if (key === 'name' || key === 'currency') checkThere()
    if (draw) drawPanel()
    retell()
  }
  const input = (key, props, how) => h('input', { type: 'text', autocomplete: 'off', id: 'f-' + key, value: state[key], oninput: (e) => set(key, how)(e.target.value), ...props })
  const choose = (key, options, how) => select(state[key], options, set(key, how), { id: 'f-' + key })
  const check = (key) => h('label', { class: 'check' }, h('input', { type: 'checkbox', id: 'f-' + key, checked: state[key], onchange: (e) => set(key, { bad: 'date', draw: true })(e.target.checked) }), t('field.' + key))
  const make = () => {
    const every = input('every', { inputmode: 'numeric', maxlength: '2', class: 'num', 'aria-label': t('field.every') })
    const unit = choose('unit', UNITS.map((u) => [u, t('unit.' + u)]), { bad: 'every' })
    unit.setAttribute('aria-label', t('field.unit'))
    return [
      note && h('div', { class: 'note' }, h('span', {}, note), btn(t('check.undo'), () => { shutPanel(); undo() }, 'small', { id: 'undo' })),
      field('name', 'name', input('name', { maxlength: '40' }), there),
      h('div', { class: 'two' },
        field('amount', 'amount', input('amount', { inputmode: 'decimal', class: 'num' })),
        field('currency', 'currency', choose('currency', currencyOpts()))),
      h('div', { class: 'two' },
        h('div', { class: 'field', role: 'group', 'aria-label': t('field.cycle') }, h('span', { class: 'name' }, t('field.cycle')), h('div', { class: 'pair' }, every, unit), wrong('every', every)),
        field('date', state.autorenew ? 'date' : 'end_date', input('date', { type: 'date' }))),
      h('div', { class: 'checks' }, check('trial'), check('autorenew')),
      h('div', { class: 'two' },
        field('category', 'category', choose('category', S.categories.map((c) => [c, catName(c)]))),
        field('usage', 'usage', choose('usage', [['', t('panel.usage_none')], ...USAGES.map((u) => [u, t('usage.' + u)])]))),
      sub && h('div', { class: 'two' },
        field('status', 'status', choose('status', STATUSES.map((x) => [x, t('status.' + x)]), { draw: true })),
        state.status === 'cancelled' && field('cancelled_on', 'cancelled_on', input('cancelled_on', { type: 'date', max: S.today }))),
      folder('more', t('panel.more'), !!P.more, () => { P.more = !P.more; drawPanel() }),
      P.more && [
        field('remind', 'remind', choose('remind', REMINDS.map((n) => [String(n), n ? t('panel.remind', { n }) : t('panel.remind_none')])), h('span', { class: 'hint' }, t('panel.remind_hint'))),
        field('url', 'url', input('url', { type: 'url', inputmode: 'url' }), h('span', { class: 'hint' }, t('panel.url_hint'))),
        field('note', 'note', input('note', { maxlength: '200' }))],
      tell]
  }
  const foot = () => sub && btn(t('panel.delete'), async () => {
    if (!await confirmAsk(t('panel.delete_title'), t('panel.delete_body'), t('panel.delete'), true)) return
    try {
      await call('subs.delete', { ids: [sub.id] })
      shutPanel()
      await load()
      say(t('panel.deleted'))
    } catch (e) { sayError(e) }
  }, 'quiet danger', { id: 'delete' })
  const submit = once(async () => {
    const moved = state.status !== was.status || (state.status === 'cancelled' && state.cancelled_on !== was.cancelled_on)
    const r = !sub ? await call('subs.save', { items: [item()] })
      : await call('subs.update', { id: sub.id, item: item(), ...(moved && { status: state.status }), ...(moved && state.status === 'cancelled' && { cancelled_on: state.cancelled_on }) })
    if (r.wrong?.length) return showBad(Object.fromEntries(r.wrong[0].bad.map((b) => [b.field, b.key])))
    shutPanel()
    if (sub) {
      await load()
      say(t('panel.saved'))
    } else {
      await showSaved(r.ids)
      sayUndo(t('panel.saved'), () => undoSave(r.batch))
    }
  })
  openPanel({ title: t(sub ? 'panel.edit' : 'panel.new'), state, make, foot, submit, first: '#f-' + at, more: at === 'url' || !!(sub && (sub.url || sub.note || sub.remind !== 7)) })
  checkThere()
  retell()
}
/** What was chosen, said back in one sentence. The day is the one the server counted. */
function tellText(s, row, known) {
  if (!row || s.status === 'cancelled' || row.bad.some((b) => ['amount', 'currency', 'every', 'date'].includes(b.field))) return ''
  if (!s.autorenew) return row.next ? t(row.next < S.today ? 'list.ended_on' : 'panel.ends', { date: dayText(row.next) }) : ''
  const minor = row.amount ?? known
  const vars = { cycle: cycleText(s.every, s.unit), amount: minor == null ? `${s.amount.trim()} ${s.currency}` : money(minor, s.currency) }
  if (!row.next) return t('panel.no_date', vars)
  return t(s.trial ? 'panel.trial' : 'panel.sub', { ...vars, date: dayText(row.next) })
}

// ---------- the currency ----------
/** `empty`: begin at the first rate that is missing. */
function openRates(empty = false) {
  const state = Object.fromEntries(S.rates.map((r) => [r.currency, r.rate]))
  const base = () => {
    const el = select(S.currency, currencyOpts(), async (v) => {
      if (!await changeCurrency(v, Object.values(state).some((x) => x.trim()))) { el.value = S.currency; return }
      if (!P) return
      P = null
      openRates()
    }, { id: 'currency' })
    return h('div', { class: 'field' }, h('label', { class: 'name', for: 'currency' }, t('rates.base')), el)
  }
  const make = () => [
    base(),
    S.rates.length > 0 && h('p', { class: 'hint' }, t('rates.hint')),
    S.rates.length ? S.rates.map(({ currency: c }) => {
      const el = h('input', { type: 'text', inputmode: 'decimal', class: 'num rate', autocomplete: 'off', id: 'rate-' + c, value: state[c], oninput: (e) => { state[c] = e.target.value; mended(c) } })
      return h('div', { class: 'field' }, h('div', { class: 'raterow' }, h('label', { for: el.id }, t('rates.one', { currency: currencyName(c) })), el, h('span', {}, currencyName(S.currency))), wrong(c, el))
    }) : h('p', { class: 'empty' }, t('rates.none'))]
  const submit = once(async () => {
    const r = await call('rates.save', { rates: state })
    if (r?.wrong?.length) return showBad(Object.fromEntries(r.wrong.map((w) => [w.currency, w.key])))
    shutPanel()
    await load()
    if (U.preview) sumRows()
    say(t('rates.saved'))
  })
  const gap = S.rates.find((r) => !r.rate)
  openPanel({ title: t('rates.title'), state, make, submit, first: empty && gap ? '#rate-' + gap.currency : '#currency' })
}
