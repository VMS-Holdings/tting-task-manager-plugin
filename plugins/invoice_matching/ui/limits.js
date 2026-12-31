// The window of what still counts as the same, the currency everything is added up in, and whether the AI reads.
const LIMIT_WAYS = { percent: 'limits.percent', money: 'limits.money', both: 'limits.both' }
async function openLimits() {
  if (byId('limits-window')) return
  let was
  try { was = await call('settings.get') } catch (e) { return sayError(e) }
  if (byId('limits-window')) return
  const { base_locked: locked, ...set } = was
  let effect = null, error = '', wait, turn = 0
  const changed = () => Object.keys(set).some((k) => set[k] !== was[k])
  /** Before saving: how many invoices would get another result. */
  const attempt = () => {
    const mine = ++turn
    clearTimeout(wait)
    effect = null; error = ''
    if (changed()) wait = setTimeout(async () => {
      let next = null, wrong = ''
      try { next = await call('settings.try', set) } catch (e) { wrong = errorText(e) }
      if (mine !== turn) return
      effect = next; error = wrong
      w.redraw()
    }, 300)
    w.redraw()
  }
  const percent = (k, label) => h('span', { class: 'unit' }, h('input', { class: 'field num', inputmode: 'decimal', value: set[k], 'data-field': k, 'aria-label': `${label} %`, oninput: (e) => { set[k] = e.target.value; attempt() } }), '%')
  const save = async () => {
    clearTimeout(wait)
    turn++
    try { await call('settings.save', set) } catch (e) { error = errorText(e); return w.redraw() }
    w.close(true)
    say(t('act.saved'))
    await reread()
  }
  const sample = SHARED.has.sample
    ? workBtn(t('list.sample_clear'), clearSample, '', { id: 'limits-sample' })
    : workBtn(t('list.look_around'), async () => { await call('sample.load'); await reread(); if (await w.close()) await goTo('invoices') }, '', { id: 'limits-sample' })
  const row = (title, hint, ...control) => h('div', { class: 'limit' }, h('div', {}, h('h3', {}, title), hint && h('p', { class: 'sub' }, hint)), h('div', { class: 'bar wrap' }, control))
  const w = openWindow({ id: 'limits-window', width: 620, keep: changed, closed: () => { turn++; clearTimeout(wait) }, draw: () => ({
    title: t('limits.title'),
    body: [
      row(t('limits.price'), t('limits.price_hint'), percent('price_percent', t('limits.price'))),
      row(t('limits.amount'), t('limits.amount_hint'),
        h('div', { class: 'seg', role: 'group', 'aria-label': t('limits.amount') }, Object.entries(LIMIT_WAYS).map(([k, label]) => h('button', { type: 'button', id: `how-${k}`, 'aria-pressed': set.amount_how === k, onclick: () => { set.amount_how = k; attempt() } }, t(label)))),
        set.amount_how !== 'money' && percent('amount_percent', t('limits.amount')),
        set.amount_how !== 'percent' && h('span', { class: 'unit' }, h('input', { class: 'field num wide', inputmode: 'decimal', value: set.amount_money, 'data-field': 'amount_money', 'aria-label': `${t('limits.amount')} ${set.base}`, oninput: (e) => { set.amount_money = e.target.value; attempt() } }), set.base)),
      row(t('limits.base'), t(locked ? 'limits.base_locked' : 'limits.base_hint'), h('select', { class: 'field', id: 'limits-base', 'aria-label': t('limits.base'), disabled: locked, onchange: (e) => { set.base = e.target.value; attempt() } }, [...new Set([set.base, ...SHARED.currencies])].map((c) => h('option', { value: c, selected: c === set.base }, c)))),
      row(t('limits.ai'), t('limits.ai_hint'), h('input', { type: 'checkbox', id: 'limits-ai', role: 'switch', checked: set.ai === true, 'aria-label': t('limits.ai'), onchange: (e) => { set.ai = e.target.checked; attempt() } })),
      row(t('limits.sample'), null, sample),
      h('div', { class: 'effect', role: 'status' }, effect && h('p', { class: `note ${effect.changes ? 'look' : 'sea'}` }, t('limits.changes', { n: effect.changes }), effect.rates > 0 && set.base !== was.base && [h('br'), t('limits.base_clears', { n: effect.rates })])), badLine(error)],
    foot: [btn(t('act.cancel'), () => w.close()), workBtn(t('act.save'), save, 'main', { id: 'limits-save', disabled: !changed() })],
  }) })
}
