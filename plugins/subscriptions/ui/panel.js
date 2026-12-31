// The panel at the side: one subscription, or the currency and its rates.
let P = null
/** `fresh` gives `state` as the server has it now, or null when it is gone. `base`: what it gave last. `clash`: changed here and elsewhere. */
function openPanel({ back = document.activeElement, ...p }) {
  P = { bad: {}, base: { ...p.state }, clash: new Set(), news: 0, gone: false, back: back instanceof Element && back !== document.body ? again(back) : back, ...p }
  byId('app').inert = true
  drawPanel()
  const first = byId('panel').querySelector(P.first) ?? byId('close')
  first.focus()
  first.select?.()
}
function drawPanel() {
  if (!P) return put('panel')
  put('panel', h('div', { class: 'scrim', onclick: closePanel }), h('div', { class: 'sheet', role: 'dialog', 'aria-modal': 'true', 'aria-label': P.title() },
    h('header', {}, h('h2', {}, P.title()), icoBtn('x', t('panel.close'), closePanel, { id: 'close' })),
    h('form', { novalidate: true, onsubmit: (e) => { e.preventDefault(); P?.submit() } }, P.gone && h('p', { class: 'note', role: 'alert' }, t('panel.gone')), P.make(P.state),
      h('footer', {}, !P.gone && P.foot?.(), h('span', { class: 'gap' }), h('button', { class: 'btn accent', type: 'submit', id: 'keep', disabled: P.gone }, t('panel.save'))))))
}
const FOLDED = ['remind', 'url', 'note']
const redrawPanel = () => drawAround(drawPanel)
const dirty = () => [...new Set([...Object.keys(P.state), ...Object.keys(P.base)])].some((k) => P.state[k] !== P.base[k])
/** Takes over what changed elsewhere meanwhile. A box the person has changed stays as it is, and says what is there now. */
function followPanel() {
  if (!P?.fresh) return P?.followed?.()
  if (P.gone) return
  if (P.currency && P.currency !== S.currency) return P.restart?.()
  const now = P.fresh()
  if (!now) { P.gone = true; return redrawPanel() }
  const moved = [...new Set([...Object.keys(now), ...Object.keys(P.base)])].filter((k) => now[k] !== P.base[k])
  if (!moved.length) return
  for (const k of moved) {
    if (P.state[k] === P.base[k] || P.unseen?.(k)) {
      // Else the box would get back what was typed in it before.
      if (TYPED.field?.id === P.box(k)) TYPED.field = null
      P.state[k] = now[k]
    }
    if (P.state[k] === now[k]) P.clash.delete(k)
    else { P.clash.add(k); P.news++ }
    P.base[k] = now[k]
    if (now[k] === undefined && !P.clash.has(k)) { delete P.state[k]; delete P.base[k] }
  }
  if (FOLDED.some((k) => P.clash.has(k))) P.more = true
  redrawPanel()
  P.followed?.()
}
/** Looks once more before saving. False when the person has to see first what changed. */
async function stillSo() {
  const mine = P, before = P.news
  await load()
  return P === mine && !P.gone && P.news === before
}
async function closePanel() {
  if (!P || P.asking) return
  if (!P.gone && dirty()) {
    const mine = P
    P.asking = true
    const go = await confirmAsk(t('panel.leave_title'), t('panel.leave_body'), t('panel.leave'), true)
    mine.asking = false
    if (!go || P !== mine) return
  }
  shutPanel()
}
function shutPanel() {
  const back = P?.back
  P = null
  byId('app').inert = false
  drawPanel()
  ;(back?.() || byId('tab-' + U.tab) || box).focus({ preventScroll: true })
}
function showBad(bad) {
  P.bad = bad
  if (FOLDED.some((k) => bad[k])) P.more = true
  redrawPanel()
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
const clashed = (...keys) => keys.filter((k) => P?.clash.has(k)).map((k) => h('span', { class: 'hint warned', role: 'status' }, t('panel.clash', { now: P.told(k, P.base[k]) })))
const field = (name, label, control, ...more) => h('div', { class: 'field' }, h('label', { class: 'name', for: control.id }, t('field.' + label)), control, clashed(name), wrong(name, control), more)

// ---------- a subscription ----------
const UNITS = ['day', 'week', 'month', 'year']
const REMINDS = [0, 1, 3, 7, 14, 30]
const STATUSES = ['active', 'to_cancel', 'cancelled']
const alike = (name) => name.toLowerCase().replace(/[^\p{L}\p{N}]/gu, '')

/** `sub`: the one to change, or nothing for a new one. `at`: the box to begin in. `note`, `undo`: what was just done to it. */
function openSub(sub, { at = 'name', note, undo } = {}) {
  const id = sub?.id
  const saved = () => S.subs.find((s) => s.id === id)
  const boxes = (sub) => ({
    name: sub?.name ?? '', amount: typed(sub?.amount, sub?.currency), currency: sub?.currency ?? S.currency, every: String(sub?.every ?? 1), unit: sub?.unit ?? 'month',
    date: sub?.next ?? '', trial: !!sub?.trial, autorenew: sub?.autorenew ?? true, category: sub?.category ?? 'other', remind: String(sub?.remind ?? 7), usage: sub?.usage ?? '',
    url: sub?.url ?? '', note: sub?.note ?? '', status: sub?.status ?? 'active', cancelled_on: sub?.cancelled_on ?? S.today,
  })
  const state = boxes(sub)
  const untouched = (...keys) => keys.every((k) => state[k] === P.base[k])
  const same = () => !!saved() && untouched('amount', 'currency')
  const item = () => {
    const { status, cancelled_on, ...s } = state
    return { ...s, date: s.date || null, usage: s.usage || null, remind: Number(s.remind), was_amount: same() ? saved().was_amount : null }
  }
  const tell = h('p', { class: 'tell', 'aria-live': 'polite' }), there = h('p', { class: 'hint warned', 'aria-live': 'polite' })
  const retell = later(() => call('sum', { items: [item()] }), (r) => { tell.textContent = tellText(state, r.rows[0], same() ? saved().amount : null) })
  const checkThere = () => {
    const name = alike(state.name)
    there.textContent = name && S.subs.some((s) => s.id !== id && s.currency === state.currency && alike(s.name) === name) ? t('panel.there') : ''
  }
  const set = (key, { bad = key, draw } = {}) => (v) => {
    state[key] = v
    mended(bad)
    if (key === 'name' || key === 'currency') checkThere()
    if (draw) redrawPanel()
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
        h('div', { class: 'field', role: 'group', 'aria-label': t('field.cycle') }, h('span', { class: 'name' }, t('field.cycle')), h('div', { class: 'pair' }, every, unit), clashed('every', 'unit'), wrong('every', every)),
        field('date', state.autorenew ? 'date' : 'end_date', input('date', { type: 'date' }))),
      h('div', { class: 'checks' }, check('trial'), check('autorenew'), clashed('trial', 'autorenew')),
      h('div', { class: 'two' },
        field('category', 'category', choose('category', S.categories.map((c) => [c, catName(c)]))),
        field('usage', 'usage', choose('usage', [['', t('panel.usage_none')], ...USAGES.map((u) => [u, t('usage.' + u)])]))),
      sub && h('div', { class: 'two' },
        field('status', 'status', choose('status', STATUSES.map((x) => [x, t('status.' + x)]), { draw: true })),
        state.status === 'cancelled' && field('cancelled_on', 'cancelled_on', input('cancelled_on', { type: 'date', max: S.today }))),
      folder('more', t('panel.more'), !!P.more, () => { P.more = !P.more; redrawPanel() }),
      P.more && [
        field('remind', 'remind', choose('remind', REMINDS.map((n) => [String(n), n ? t('panel.remind', { n }) : t('panel.remind_none')])), h('span', { class: 'hint' }, t('panel.remind_hint'))),
        field('url', 'url', input('url', { type: 'url', inputmode: 'url' }), h('span', { class: 'hint' }, t('panel.url_hint'))),
        field('note', 'note', input('note', { maxlength: '200' }))],
      tell]
  }
  const foot = () => sub && btn(t('panel.delete'), async () => {
    if (!await confirmAsk(t('panel.delete_title'), t('panel.delete_body'), t('panel.delete'), true)) return
    try {
      await call('subs.delete', { ids: [id] })
      shutPanel()
      await load()
      say(t('panel.deleted'))
    } catch (e) { sayError(e) }
  }, 'quiet danger', { id: 'delete' })
  const submit = once(async () => {
    if (sub && !await stillSo()) return
    const moved = !untouched('status') || (state.status === 'cancelled' && !untouched('cancelled_on'))
    const r = !sub ? await call('subs.save', { items: [item()] })
      : await call('subs.update', { id, item: item(), ...(moved && { status: state.status }), ...(moved && state.status === 'cancelled' && { cancelled_on: state.cancelled_on }) })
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
  const told = (k, v) => {
    if (k === 'trial' || k === 'autorenew') return `${t('field.' + k)}: ${t(v ? 'panel.on' : 'panel.off')}`
    const box = byId(P.box(k))
    return [...(box?.options ?? [])].find((o) => o.value === v)?.label || (v && (k === 'date' || k === 'cancelled_on') ? dayText(v) : v) || t('panel.none')
  }
  openPanel({ title: () => t(sub ? 'panel.edit' : 'panel.new'), state, make, foot, submit, told, box: (k) => 'f-' + k, unseen: (k) => k === 'cancelled_on' && state.status !== 'cancelled', fresh: sub && (() => saved() && boxes(saved())), followed: () => { checkThere(); retell() }, first: '#f-' + at, more: at === 'url' || !!(sub && (sub.url || sub.note || sub.remind !== 7)) })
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
/** `empty`: begin at the first rate that is missing. `back`: where the focus goes when it closes. */
function openRates(empty = false, back = document.activeElement) {
  const rates = () => Object.fromEntries(S.rates.map((r) => [r.currency, r.rate]))
  const state = rates()
  const reopen = () => { const from = P.back; P = null; openRates(false, from) }
  let choosing = false
  const base = () => {
    const el = select(S.currency, currencyOpts(), async (v) => {
      choosing = true
      const done = await changeCurrency(v, Object.values(state).some((x) => x?.trim()))
      choosing = false
      if (P?.state !== state) return
      if (done) reopen()
      else byId('currency').value = S.currency
    }, { id: 'currency' })
    return h('div', { class: 'field' }, h('label', { class: 'name', for: 'currency' }, t('rates.base')), el)
  }
  const make = () => {
    const others = Object.keys(state)
    return [
      base(),
      others.length > 0 && h('p', { class: 'hint' }, t('rates.hint')),
      others.length ? others.map((c) => {
        const el = h('input', { type: 'text', inputmode: 'decimal', class: 'num rate', autocomplete: 'off', id: 'rate-' + c, value: state[c] ?? '', oninput: (e) => { state[c] = e.target.value; mended(c) } })
        return h('div', { class: 'field', 'data-id': c }, h('div', { class: 'raterow' }, h('label', { for: el.id }, t('rates.one', { currency: currencyName(c) })), el, h('span', {}, currencyName(S.currency))), clashed(c), wrong(c, el))
      }) : h('p', { class: 'empty' }, t('rates.none'))]
  }
  const submit = once(async () => {
    if (!await stillSo()) return
    const r = await call('rates.save', { rates: state })
    if (r?.wrong?.length) return showBad(Object.fromEntries(r.wrong.map((w) => [w.currency, w.key])))
    shutPanel()
    await load()
    if (U.preview) sumRows()
    say(t('rates.saved'))
  })
  const gap = S.rates.find((r) => !r.rate)
  openPanel({
    title: () => t('rates.title'), state, make, submit, back, first: empty && gap ? '#rate-' + gap.currency : '#currency', fresh: rates, box: (k) => 'rate-' + k, told: (k, v) => v || t('panel.none'),
    currency: S.currency,
    // What was typed was meant for the currency before.
    restart() { if (!choosing) { reopen(); say(t('rates.moved')) } },
  })
}
