// The panel of one item: a new one, a correction, buying and selling, and taking it away.
const BOXES = ['amount', 'qty', 'avg', 'price', 'cost', 'value', 'rate', 'end_date']
const RATED = ['cash', 'loan'], ENDS = ['cash', 'invest', 'loan']
/** Only the boxes of this kind go to the server. */
function boxesOf(st) {
  const used = [...valueBoxes(st.kind, st.mode), ...(RATED.includes(st.kind) ? ['rate'] : []), ...(ENDS.includes(st.kind) ? ['end_date'] : [])]
  return Object.fromEntries(BOXES.map((b) => [b, used.includes(b) ? st.boxes[b] : '']))
}

/** `name` and `done`: from a line that was left out of the preview. */
function openItem(item = null, { name = '', done = null } = {}) {
  const id = item?.id
  const state = item
    ? { kind: item.kind, name: item.name, place: item.place ?? '', memo: item.memo ?? '', currency: item.currency, mode: item.mode, boxes: { ...item.boxes }, existing: false, fx: '' }
    : { kind: 'cash', name, place: '', memo: '', currency: S.base, mode: null, boxes: Object.fromEntries(BOXES.map((b) => [b, ''])), existing: false, fx: '' }
  let more = !!item && !!(state.memo || state.boxes.rate || state.boxes.end_date), got = null

  const sent = () => ({ ...(id != null && { id }), item: { kind: state.kind, name: state.name, place: state.place, memo: state.memo, currency: state.currency, mode: state.kind === 'invest' ? state.mode : null, boxes: boxesOf(state), existing: state.existing }, ...(state.fx.trim() && { fx: state.fx }) })
  const worth = h('div', { class: 'worthline', 'aria-live': 'polite' }), fxPlace = h('div', { hidden: true })
  let turn = 0, timer
  /** What the boxes come to, without saving. */
  function count(ms = 150) {
    clearTimeout(timer)
    const mine = ++turn
    timer = setTimeout(async () => {
      try {
        const r = await call('item.check', sent())
        if (mine !== turn || !P) return
        got = r
        showWorth()
      } catch (e) { console.error(e) }
    }, ms)
  }
  function showWorth() {
    const g = got?.gain, own = got?.own, abroad = state.currency !== S.base
    worth.replaceChildren(...[
      state.kind === 'invest' && own != null && h('b', {}, t('panel.worth', { value: money(own, { cur: state.currency }) })),
      g && h('span', { class: upDown(g.own) }, `${money(g.own, { cur: state.currency, sign: true })}${g.pct == null ? '' : ` (${percent(g.pct, 2, true)})`}`),
      abroad && own != null && got.base != null && h('span', { class: 'sub' }, t('panel.worth_base', { value: money(got.base) })),
    ].filter(Boolean))
    worth.hidden = !worth.childNodes.length
    const lacks = abroad && (got?.fx_missing || !!state.fx)
    if (fxPlace.hidden === lacks) {
      fxPlace.hidden = !lacks
      fxPlace.replaceChildren(...(lacks ? [field('fx', t('field.fx'), rateBox(state, 'fx', state.currency))] : []))
    }
  }
  const again = (patch) => (v) => { patch(v); P.bad = {}; drawPanel(); count(0) }
  const radio = (key, options, set) => h('div', { class: 'types' }, options.map(([v, label]) => h('label', { class: state[key] === v ? 'on' : '' },
    h('input', { type: 'radio', name: key, id: `f-${key}-${v}`, value: v, checked: state[key] === v, onchange: () => again(set)(v) }), label)))
  const setKind = (v) => {
    const worthBox = (k) => k === 'invest' ? 'value' : 'amount', amount = state.boxes[worthBox(state.kind)]
    if ((v === 'invest') !== (state.kind === 'invest')) { state.boxes.amount = state.boxes.value = ''; state.boxes[worthBox(v)] = amount }
    state.kind = v
    state.mode = v === 'invest' ? state.mode ?? 'units' : state.mode
  }

  const make = (st) => {
    fxPlace.hidden = true
    fxPlace.replaceChildren()
    showWorth()
    const extra = [
      ...(RATED.includes(st.kind) ? [field('rate', boxName('rate', st.kind), numBox(st.boxes, 'rate'))] : []),
      ...(ENDS.includes(st.kind) ? [field('end_date', boxName('end_date', st.kind), textBox(st.boxes, 'end_date', { type: 'date' }))] : []),
    ]
    return [
      id == null ? h('fieldset', {}, h('legend', { class: 'name' }, t('field.kind')), radio('kind', kindOpts(), setKind))
        : h('div', { class: 'field' }, h('p', {}, h('b', {}, t('kind.' + st.kind)), ` · ${currencyName(st.currency)}`), h('span', { class: 'hint' }, t('panel.fixed'))),
      id != null && tradeButtons(item),
      field('name', t('field.name'), textBox(st, 'name', { maxlength: '40', 'data-first': id == null })),
      field('place', t('field.place'), textBox(st, 'place', { maxlength: '30', placeholder: t('field.place_hint') })),
      id == null && field('currency', t('field.currency'), select(st.currency, S.currencies.map((c) => [c, currencyName(c)]), again((v) => { st.currency = v; st.fx = '' }))),
      st.kind === 'invest' && h('fieldset', {}, h('legend', { class: 'name' }, t('field.mode')), radio('mode', modeOpts(), (v) => { st.mode = v })),
      h('div', { class: 'two' }, valueBoxes(st.kind, st.mode).map((b) => field(b, boxName(b, st.kind), numBox(st.boxes, b)))),
      fxPlace, worth,
      h('button', { class: 'unfold', type: 'button', id: 'more', 'aria-expanded': String(more), onclick: () => { more = !more; drawPanel() } }, svg('open', 14), t('panel.more')),
      more && [
        extra.length > 0 && h('div', { class: 'two' }, extra),
        field('memo', t('field.memo'), h('textarea', { rows: '2', maxlength: '200', value: st.memo, oninput: (e) => { st.memo = e.target.value } })),
        id == null && S.records.length > 0 && h('label', { class: 'tick' }, h('input', { type: 'checkbox', id: 'f-existing', checked: st.existing, onchange: (e) => { st.existing = e.target.checked } }), h('span', {}, t('check.existing'), h('span', { class: 'hint' }, t('check.existing_hint')))),
      ],
      id != null && h('div', { class: 'ending' },
        h('div', {}, btn(t('panel.gone'), () => closeItem(id), '', { id: 'gone' }), h('span', { class: 'hint' }, t('panel.gone_hint'))),
        h('div', {}, btn(t('panel.wrong'), () => deleteItem(item), 'danger', { id: 'wrong' }), h('span', { class: 'hint' }, t('panel.wrong_body')))),
    ]
  }
  openPanel(t(id == null ? 'panel.new' : 'panel.edit'), make, {
    state,
    foot: () => [h('span', { class: 'gap' }), h('button', { class: 'btn accent', type: 'submit', id: 'keep' }, t('panel.save'))],
    submit: async () => {
      const r = await call('item.save', sent())
      if (r.wrong) {
        if (['rate', 'end_date', 'memo'].some((k) => k in r.wrong)) more = true
        return showBad(r.wrong)
      }
      shutPanel()
      done?.()
      U.a = U.b = null
      await showFresh([r.id])
      saySaved(t('panel.saved'), r)
    },
  })
  P.typed = () => count()
  count(0)
}

// ---------- buying, selling, paying ----------
const SIDES = { invest: [['buy', 'buy'], ['sell', 'sell']], cash: [['plus', 'plus'], ['minus', 'minus']], loan: [['minus', 'pay'], ['plus', 'borrow']], other: [] }
const tradeButtons = (item) => SIDES[item.kind].length > 0 && h('div', { class: 'acts' }, SIDES[item.kind].map(([side, key]) => btn(t('panel.' + key), async () => { if (await leaveAsk()) openTrade(item, side, t('panel.' + key)) }, '', { id: side })))
function openTrade(item, side, title) {
  const units = item.kind === 'invest' && item.mode === 'units', back = P?.back
  const names = units ? side === 'buy' ? ['qty', 'price'] : ['qty'] : ['amount']
  const label = { qty: t('field.qty'), price: t('field.unit_price'), amount: t('field.amount') }
  const state = { qty: '', price: '', amount: '' }
  const after = h('div', { class: 'after', 'aria-live': 'polite', hidden: true })
  const ask = (dry) => call('item.trade', { id: item.id, side, qty: state.qty, price: state.price, amount: state.amount, dry })
  const mainBox = item.kind === 'invest' ? ['value', 'cost'] : ['amount']
  const facts = (b) => units ? b.avg ? t('panel.trade_result', { qty: b.qty, avg: priced(b.avg, item.currency) }) : t('panel.trade_result_qty', { qty: b.qty })
    : mainBox.filter((k) => b[k]).map((k) => mainBox.length > 1 ? `${boxName(k, item.kind)} ${priced(b[k], item.currency)}` : t('panel.trade_result_amount', { amount: priced(b[k], item.currency) })).join(', ')
  let turn = 0, timer
  function preview() {
    clearTimeout(timer)
    const mine = ++turn
    timer = setTimeout(async () => {
      try {
        const r = names.every((n) => state[n].trim()) ? await ask(true) : null
        if (mine !== turn || !P) return
        const ok = r && !(r.bad && Object.keys(r.bad).length)
        after.hidden = !ok
        if (ok) after.replaceChildren(h('span', { class: 'sub' }, t('panel.trade_after')), h('b', {}, facts(r.boxes)), ...(r.closes ? [h('span', { class: 'hint' }, t('check.closes'))] : []))
        P.bad = ok || !r ? {} : r.bad
        noteBad()
      } catch (e) { console.error(e) }
    }, 250)
  }
  shutPanel()
  openPanel(title, () => [
    h('div', { class: 'now' }, h('b', {}, placed(item)), h('span', { class: 'sub' }, facts(item.boxes))),
    h('div', { class: 'two' }, names.map((n, i) => field(n, label[n], numBox(state, n, { id: 't-' + n, 'data-first': i === 0 }), item.currency !== S.base && n !== 'qty' && h('span', { class: 'hint' }, item.currency)))),
    after,
    h('p', { class: 'hint' }, t('check.other_account')),
  ], {
    state,
    foot: () => [h('span', { class: 'gap' }), btn(t('panel.trade_cancel'), closePanel, 'quiet', { id: 'trade-cancel' }), h('button', { class: 'btn accent', type: 'submit', id: 'trade-apply' }, t('panel.trade_apply'))],
    submit: async () => {
      const r = await ask(false)
      if (r.bad && Object.keys(r.bad).length) return showBad(r.bad)
      shutPanel()
      U.a = U.b = null
      await showFresh([item.id])
      saySaved(t('panel.saved'), { undo: r.undo, compare: !!S.changes, trade: true })
    },
  })
  P.back = back ?? P.back
  P.typed = preview
}

// ---------- taking it away ----------
const closeItem = once(async (id) => {
  if (!await leaveAsk()) return
  try {
    const r = await call('item.close', { id })
    shutPanel()
    U.a = U.b = null
    await load()
    saySaved(t('panel.gone_done'), r)
  } catch (e) { sayError(e) }
})
const deleteItem = once(async (item) => {
  if (!await confirmAsk(t('panel.wrong_title', { name: item.name }), t('panel.wrong_body'), t('panel.wrong_do'), true)) return
  try {
    await call('item.delete', { ids: [item.id] })
    shutPanel()
    U.a = U.b = null
    await load()
    say(t('panel.wrong_done'))
  } catch (e) { sayError(e) }
})
