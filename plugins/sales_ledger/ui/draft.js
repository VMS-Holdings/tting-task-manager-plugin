// What was read from the text, to be checked and changed before it goes into the ledger, and what is said after.
const draftView = (() => {
  // `M` is what the person sees and changes. The server counts it again after every change and its answer takes the place.
  let root = null, M = null, seen = '', drawn = '', turns = 0, timer = 0, flying = 0, chain = Promise.resolve()
  /** Whether something changed here did not reach the server. */
  let unsaved = false
  let boxes = [], spots = []
  const unfolded = new Set()
  const FIELDS = { customer: ['customer'], item: ['item', 'no_lines', 'no_last'], date: ['date_guess', 'date_late', 'date_opening'], qty: ['qty', 'unit'], price: ['price', 'number', 'sum'], amount: ['amount', 'number'] }
  const METHODS = ['bank', 'cash', 'card', 'other', 'adjust'], MODES = ['excluded', 'included', 'none']
  const nameOf = (m) => m.key.split('.').at(-1)
  const get = (kind, key) => (kind === 's' ? M?.sales : M?.payments)?.find((x) => x.key === key)
  const all = () => [...M.sales, ...M.payments]

  function draw(place) {
    root ??= h('section', { id: 'draft' })
    const back = root.parentNode !== place, now = JSON.stringify(S.draft) + lang
    if (back) place.replaceChildren(root)
    if (back || M?.id !== S.draft.id || M.state !== S.draft.state) { turns++; clearTimeout(timer); timer = 0; unsaved = false; M = structuredClone(S.draft); render() }
    else if (now !== seen && !timer && !flying && !unsaved) accept(structuredClone(S.draft))
    seen = now
  }

  // ---------- changes ----------
  const shape = () => JSON.stringify([lang, M.state, M.sales.map((s) => [s.key, s.customer_id, s.new_customer, s.lines.map((l) => [l.item_id, l.new_item, l.plain, l.name, l.spec])]), M.payments.map((p) => [p.key, p.customer_id, p.new_customer, p.learn])])
  function accept(d) {
    M = d
    unsaved = false
    shape() === drawn ? patch(true) : render(true)
  }
  /** One at a time, in order. An answer to something older than the last change is dropped. */
  function go(work) {
    const mine = turns, id = M.id
    flying++
    return chain = chain.then(work).then((d) => { if (mine === turns && d?.id === M.id) accept(d) }, (e) => {
      if (M.id === id) unsaved = true
      sayError(e)
    }).finally(() => flying--)
  }
  async function keep() {
    const d = await call('draft.edit', { id: M.id, sales: M.sales, payments: M.payments })
    unsaved = false
    return d
  }
  function send() {
    clearTimeout(timer)
    timer = 0
    return go(keep)
  }
  function changed(ms = 200) {
    turns++
    clearTimeout(timer)
    timer = setTimeout(send, ms)
    patch()
  }
  /** Whether the server has everything that was changed here. */
  async function settled() {
    if (timer || unsaved) send()
    await chain
    return !unsaved
  }
  /** The same name in the draft gets the same answer, here at once and on the server. */
  function pick(what, said, to, change, one) {
    if (timer || unsaved) send()
    turns++
    const same = said && (typeof to === 'number' || one.name === said)
    if (what === 'item') for (const s of M.sales) s.lines.forEach((l) => { if (l === one.at || (same && l.said === said)) change(l) })
    else for (const x of what === 'payer' ? M.payments : M.sales) if (x === one.at || (same && (what === 'payer' ? x.payer : x.said) === said)) change(x)
    // The answer to a pick has only what the server knows: what is not kept yet goes instead, with the pick in it.
    same ? go(() => unsaved ? keep() : call('draft.pick', { id: M.id, what, said, to })) : send()
    render()
  }
  function pickCustomer(kind, key, to, name) {
    const at = get(kind, key)
    pick(kind === 's' ? 'customer' : 'payer', kind === 's' ? at.said : at.payer, to, (x) => { x.customer_id = to === 'new' ? null : to; x.new_customer = to === 'new' ? name : null }, { at, name })
  }
  function pickItem(key, n, to, name) {
    const at = get('s', key).lines[n], item = itemOf(to)
    pick('item', at.said, to, (l) => Object.assign(l, item
      ? { item_id: item.id, new_item: false, plain: false, name: item.name, spec: item.spec, unit: item.unit, no_tax: item.no_tax }
      : { item_id: null, new_item: to === 'new', plain: to === 'plain', name }, l.by === 'auto' && { price: null }), { at, name })
  }

  // ---------- pieces ----------
  const cell = (label, cls, ...inside) => h('div', { class: 'cell ' + cls }, h('span', { class: 'lab', 'aria-hidden': 'true' }, label), inside)
  /** A place whose content is made again only when what it shows is new. */
  function spot(el, what, make = (v) => v) { spots.push({ el, what, make, was: undefined }); return el }
  /** A box that turns red or yellow by the marks of its card, and shows what the server filled in while no one types in it. */
  function watch(control, kind, key, line, names, show) {
    const el = control.matches('input, select') ? control : control.querySelector('input')
    boxes.push({ el, kind, key, line, names, show })
    return control
  }
  const markText = ({ key, vars = {} }) => t(key, { ...vars, ...(typeof vars.amount === 'number' && { amount: money(vars.amount) }), ...(vars.date && { date: dayShort(vars.date) }) })
  const markLine = (m) => h('p', { class: 'mark ' + m.level }, m.level !== 'info' && svg('alert', 14), m.level !== 'info' && h('b', {}, t('draft.mark.' + m.level)), h('span', {}, markText(m)))
  const marksAt = (kind, key, line) => spot(h('div', { class: 'marks' }), () => (get(kind, key)?.marks ?? []).filter((m) => (m.line ?? null) === line), (list) => list.map(markLine))
  function unfold(id, label, body) {
    const inside = h('div', { hidden: !unfolded.has(id) }, body)
    const b = h('button', { class: 'unfold', type: 'button', 'data-key': 'open-' + id, 'aria-expanded': String(unfolded.has(id)), onclick: () => {
      inside.hidden = !inside.hidden
      inside.hidden ? unfolded.delete(id) : unfolded.add(id)
      b.setAttribute('aria-expanded', String(!inside.hidden))
    } }, svg('open', 14), label)
    return [b, inside]
  }
  const quote = (kind, x) => x.quotes.length > 0 && h('div', { class: 'quote' }, unfold(kind + x.key, t('draft.quote'), x.quotes.map((q) => h('blockquote', {}, q))))
  const include = (kind, x) => {
    const el = h('input', { type: 'checkbox', checked: x.on, disabled: x.blocked, 'data-key': `${kind}${x.key}-on`, 'aria-label': `${t('draft.include')}: ${x.said ?? x.payer}`, onchange: (e) => { const v = get(kind, x.key), on = e.target.checked; Object.assign(v, { on, chosen: { on, there: v.there } }); changed(0) } })
    spots.push({ el, what: () => { const v = get(kind, x.key); return [v?.on, v?.blocked, v?.marks.map((m) => m.level)] }, run: ([on, blocked, levels]) => {
      el.checked = !!on
      el.disabled = !!blocked
      const card = el.closest('[data-card]').classList
      card.toggle('off', !on)
      card.toggle('fix', levels.includes('fix'))
      card.toggle('check', levels.includes('check'))
    } })
    return h('label', { class: 'on' }, el)
  }
  const dateOfCard = (kind, x) => cell(t('form.date'), 'day', watch(dateBox(x.date, { 'data-key': `${kind}${x.key}-date`, 'aria-label': t('form.date'), typed: (iso) => { get(kind, x.key).date = iso; changed() } }), kind, x.key, null, FIELDS.date))

  function customerCell(kind, x) {
    const now = customerOf(x.customer_id)?.name ?? x.new_customer ?? '', said = kind === 's' ? x.said : x.payer, open = !x.customer_id && !x.new_customer
    const list = (typed) => {
      const words = typed.trim() === now ? '' : typed.trim(), name = words || said
      return [...S.customers.filter((c) => !c.hidden && fits(c.name, words)).slice(0, 50).map((c) => ({ key: c.id, label: c.name, pick: () => pickCustomer(kind, x.key, c.id) })),
        name && !S.customers.some((c) => sameKey(c.name) === sameKey(name)) && { key: 'new', label: t('form.customer_new', { name }), pick: () => pickCustomer(kind, x.key, 'new', name) }].filter(Boolean)
    }
    return cell(t('form.customer'), 'who', watch(findBox({ value: now, eager: true, list, placeholder: t('draft.pick_customer'), 'data-key': `${kind}${x.key}-who`, 'aria-label': t('form.customer') }), kind, x.key, null, FIELDS.customer),
      open && said && h('div', { class: 'under' }, h('span', { class: 'hint' }, t('draft.from_text', { name: said })), btn(t('draft.new_customer'), () => pickCustomer(kind, x.key, 'new', said), 'small', { 'data-key': `${kind}${x.key}-new` })),
      !open && (x.new_customer || (kind === 's' && said && sameKey(said) !== sameKey(now))) && h('div', { class: 'under' }, x.new_customer && h('span', { class: 'tag' }, t('draft.is_new')), said && sameKey(said) !== sameKey(now) && h('span', { class: 'hint' }, t('draft.from_text', { name: said }))))
  }

  function lineRow(s, l, n) {
    const at = () => get('s', s.key)?.lines[n], id = `s${s.key}-${n}`, open = !l.item_id && !l.new_item && !l.plain, now = open ? '' : l.name
    const list = (typed) => {
      const words = typed.trim() === now ? '' : typed.trim(), name = words || l.said
      return [...S.items.filter((i) => !i.hidden && fits(`${i.name} ${i.spec}`, words, itemKey)).slice(0, 50).map((i) => ({ key: i.id, label: i.name, hint: i.spec, pick: () => pickItem(s.key, n, i.id) })),
        ...(name ? [{ key: 'new', label: t('form.item_new', { name }), pick: () => pickItem(s.key, n, 'new', name) }, { key: 'plain', label: t('form.item_plain', { name }), pick: () => pickItem(s.key, n, 'plain', name) }] : [])]
    }
    const other = l.said && now && itemKey(l.said) !== itemKey(now)
    const num = (el, names, key, places) => watch(el, 's', s.key, n, names, () => inBox(at()?.[key], places))
    return h('li', { class: 'line', 'data-id': id },
      cell(t('form.item'), 'item', watch(findBox({ value: now, eager: true, list, placeholder: t('draft.pick_item'), 'data-key': id + '-item', 'aria-label': t('form.item') }), 's', s.key, n, FIELDS.item),
        h('div', { class: 'under' }, l.spec && h('span', { class: 'hint' }, l.spec), l.new_item && h('span', { class: 'tag' }, t('draft.is_new')), l.plain && h('span', { class: 'tag' }, t('draft.plain_item')), (open || other) && l.said && h('span', { class: 'hint' }, t('draft.from_text', { name: l.said })),
          open && l.said && [btn(t('draft.new_item'), () => pickItem(s.key, n, 'new', l.said), 'small', { 'data-key': id + '-new' }), btn(t('draft.plain_item'), () => pickItem(s.key, n, 'plain', l.said), 'small quiet', { 'data-key': id + '-plain' })])),
      cell(t('form.qty'), 'qty', num(numBox(l.qty, 3, (v) => { at().qty = Number.isNaN(v) ? null : v; changed() }, { 'data-key': id + '-qty', 'aria-label': t('form.qty') }), FIELDS.qty, 'qty', 3)),
      cell(t('form.unit'), 'unit', l.item_id ? h('span', { class: 'fixed' }, l.unit) : h('input', { type: 'text', autocomplete: 'off', maxlength: 10, value: l.unit ?? '', 'data-key': id + '-unit', 'aria-label': t('form.unit'), oninput: (e) => { at().unit = e.target.value; changed() } })),
      cell(t('form.price'), 'price', num(priceBox(l.price, (v) => { Object.assign(at(), v == null ? { by: 'auto', price: null } : { by: 'hand', price: Number.isNaN(v) ? null : v }); changed() }, { 'data-key': id + '-price', 'aria-label': t('form.price') }), FIELDS.price, 'price', pricePlaces()),
        spot(h('span', { class: 'hint why' }), () => { const v = at(); return v?.price == null ? '' : priceWhy(v.from) })),
      cell(t('form.supply'), 'sum', spot(h('span', { class: 'fixed num' }), () => { const v = at(); return v?.price == null || v.qty == null ? '–' : money(v.supply, { bare: true }) })),
      s.lines.length > 1 ? icoBtn('x', t('form.remove_line'), () => { get('s', s.key).lines.splice(n, 1); changed(0); render() }, { class: 'icon drop-line', 'data-key': id + '-drop' }) : h('span', { class: 'drop-line' }),
      marksAt('s', s.key, n))
  }

  function saleCard(s) {
    const at = () => get('s', s.key)
    return h('li', { class: 'dcard', tabindex: '-1', 'data-id': 's' + s.key, 'data-card': 's' + s.key }, include('s', s), h('div', { class: 'body' },
      h('div', { class: 'top' }, customerCell('s', s), dateOfCard('s', s),
        cell(t('form.tax_mode'), 'mode', select(s.tax_mode, MODES.map((m) => [m, t('tax.' + m)]), (v) => { at().tax_mode = v; changed(0) }, { 'data-key': `s${s.key}-mode`, 'aria-label': t('form.tax_mode') })),
        h('div', { class: 'cell total' }, h('span', { class: 'lab' }, t('form.total'), s.back && h('span', { class: 'tag' }, t('form.return'))), spot(h('strong'), () => money(at()?.total)),
          spot(h('span', { class: 'hint' }), () => { const v = at(); return v?.tax ? `${t('form.supply')} ${money(v.supply, { bare: true })} · ${t('form.tax')} ${money(v.tax, { bare: true })}` : '' }))),
      marksAt('s', s.key, null),
      h('ul', { class: 'lines' }, s.lines.map((l, n) => lineRow(s, l, n))),
      h('div', { class: 'end' }, btn([svg('plus', 14), t('form.add_line')], () => { at().lines.push({ item_id: null, new_item: false, plain: false, said: '', name: '', spec: '', unit: '', qty: 1000, price: null, by: 'auto', from: null, supply: 0, no_tax: false, note: '' }); changed(0); render(); root.querySelector(`[data-key="s${CSS.escape(s.key)}-${at().lines.length - 1}-item"]`)?.focus() }, 'small quiet', { 'data-key': `s${s.key}-add` }),
        h('input', { type: 'text', autocomplete: 'off', class: 'memo', maxlength: 500, value: s.memo ?? '', placeholder: t('form.memo'), 'aria-label': t('form.memo'), 'data-key': `s${s.key}-memo`, oninput: (e) => { at().memo = e.target.value; changed() } })),
      quote('s', s)))
  }
  function payCard(p) {
    const at = () => get('p', p.key), id = 'p' + p.key
    return h('li', { class: 'dcard pay', tabindex: '-1', 'data-id': id, 'data-card': id }, include('p', p), h('div', { class: 'body' },
      h('div', { class: 'top' },
        cell(t('pay.payer'), 'payer', h('input', { type: 'text', autocomplete: 'off', maxlength: 40, value: p.payer ?? '', 'data-key': id + '-payer', 'aria-label': t('pay.payer'), oninput: (e) => { at().payer = e.target.value; changed() } })),
        customerCell('p', p), dateOfCard('p', p),
        cell(t('pay.method'), 'mode', select(p.method, METHODS.map((m) => [m, t('method.' + m)]), (v) => { at().method = v; changed(0) }, { 'data-key': id + '-method', 'aria-label': t('pay.method') })),
        cell(t('pay.amount'), 'amount', watch(moneyBox(p.amount, (v) => { at().amount = Number.isNaN(v) ? null : v; changed() }, { 'data-key': id + '-amount', 'aria-label': t('pay.amount') }), 'p', p.key, null, FIELDS.amount, () => inBox(at()?.amount, placesOf())))),
      marksAt('p', p.key, null),
      p.learn && tick(p.remember, t('draft.remember'), (on) => { at().remember = on; changed(0) }, { 'data-key': id + '-remember' }),
      quote('p', p)))
  }

  // ---------- the whole ----------
  const counts = () => [t('draft.sales', { n: M.sales.filter((s) => s.on).length }), t('draft.payments', { n: M.payments.filter((p) => p.on).length })]
  function jump(level) {
    const card = root.querySelector('.mark.' + level)?.closest('[data-card]')
    if (!card) return
    reveal(card)
    ;(card.querySelector(level === 'fix' ? '[aria-invalid]' : '.ask') ?? card).focus({ preventScroll: true })
  }
  function render(kept) {
    boxes = []
    spots = []
    drawn = shape()
    still(() => root.replaceChildren(...(M.state === 'applied' ? doneView() : checkView()).flat(9).filter(Boolean)))
    patch(kept)
  }
  function checkView() {
    const unused = new Set(M.unused.map((l) => l.trim()))
    return [
      h('header', {}, h('h2', {}, t('draft.title')), spot(h('div', { class: 'chips' }), () => ['fix', 'check'].map((lv) => [lv, all().filter((x) => lv === 'fix' || x.on || x.blocked).flatMap((x) => x.marks).filter((m) => m.level === lv).length]).filter(([, n]) => n), (list) =>
        list.map(([lv, n]) => h('button', { type: 'button', class: 'chip ' + lv, 'data-key': 'jump-' + lv, onclick: () => jump(lv) }, svg('alert', 14), `${t('draft.mark.' + lv)} ${comma(n)}`)))),
      h('div', { class: 'source' }, unfold('text', t('draft.quote'), h('div', { class: 'text' }, M.text.split('\n').map((line) => h('p', { class: !line.trim() || unused.has(line.trim()) ? '' : 'used' }, line || '\u00a0'))))),
      M.sales.length > 0 && [h('h3', {}, t('draft.sales', { n: M.sales.length })), h('ul', { class: 'dcards' }, M.sales.map(saleCard))],
      M.payments.length > 0 && [h('h3', {}, t('draft.payments', { n: M.payments.length })), h('ul', { class: 'dcards' }, M.payments.map(payCard))],
      h('div', { class: 'rest' }, M.unused.length > 0 && unfold('unused', t('draft.unused', { n: M.unused.length }), h('div', { class: 'text' }, M.unused.map((line) => h('p', {}, line)))), M.lost > 0 && h('p', { class: 'hint' }, t('draft.lost', { n: M.lost }))),
      h('footer', {}, spot(h('b', { role: 'status' }), () => counts().join(', ')), h('span', { class: 'gap' }),
        btn(t('draft.discard'), once(() => { turns++; clearTimeout(timer); timer = 0; return composer.discard(true) }), 'quiet', { id: 'draft-discard' }), btn(t('read.again'), again, 'quiet', { id: 'read-again' }),
        btn(t('draft.apply'), apply, 'accent', { id: 'draft-apply' })),
    ]
  }
  function doneView() {
    const a = M.applied, sales = M.sales.filter((s) => s.on), paid = M.payments.filter((p) => p.on)
    const left = [...new Set([...all().filter((x) => !x.on).flatMap((x) => x.quotes), ...M.unused])]
    const nameIn = (x) => customerOf(x.customer_id)?.name ?? x.new_customer ?? x.said ?? x.payer
    return [
      h('div', { class: 'done', tabindex: '-1', id: 'draft-done', role: 'status' }, svg('check', 20), h('div', {}, h('p', {}, h('b', {}, t(a.before === a.after ? 'draft.applied_same' : 'draft.applied', { sales: t('draft.sales', { n: a.sales }), payments: t('draft.payments', { n: a.payments }), before: money(a.before), after: money(a.after) }))),
        (a.customers > 0 || a.items > 0) && h('p', { class: 'hint' }, inRow(a.customers > 0 && t('draft.made_customers', { n: a.customers }), a.items > 0 && t('draft.made_items', { n: a.items }))))),
      h('ul', { class: 'made' },
        a.sale_ids.map((id, n) => h('li', { 'data-id': id }, h('span', { class: 'tag' }, t('ledger.sale')), h('span', { class: 'who' }, sales[n] ? nameIn(sales[n]) : ''), h('span', { class: 'num' }, sales[n] ? money(sales[n].total) : ''), btn(t('draft.see_statement'), () => openSale(id), n ? 'small' : 'small accent', { id: n ? null : 'draft-statement', 'data-key': 'made-' + id }))),
        paid.map((p) => h('li', {}, h('span', { class: 'tag' }, t('ledger.payment')), h('span', { class: 'who' }, nameIn(p)), h('span', { class: 'num' }, money(p.amount)), h('span')))),
      left.length > 0 && h('div', { class: 'rest' }, unfold('left', t('draft.unused', { n: left.length }), h('div', { class: 'text' }, left.map((line) => h('p', {}, line))))),
      h('div', { class: 'acts' }, btn(t('draft.new_text'), once(() => composer.discard(false)), '', { id: 'draft-new' }), btn(t('act.undo'), undo, 'quiet', { id: 'draft-undo' })),
    ]
  }
  /** Everything that depends on what was typed, but no box a person may be typing in. `kept`: the server has all of it. */
  function patch(kept) {
    if (kept && TYPED.field && root.contains(TYPED.field)) TYPED.saved(TYPED.field)
    for (const s of spots) {
      const v = s.what(), key = JSON.stringify(v)
      if (key === s.was) continue
      s.was = key
      if (s.run) s.run(v)
      else s.el.replaceChildren(...[s.make(v)].flat(9).filter((c) => c != null && c !== false))
    }
    for (const b of boxes) {
      const marks = (get(b.kind, b.key)?.marks ?? []).filter((m) => ((m.line ?? null) === b.line || (b.line === 0 && m.line == null && b.names.includes('no_lines'))) && b.names.includes(nameOf(m)))
      marks.some((m) => m.level === 'fix') ? b.el.setAttribute('aria-invalid', 'true') : b.el.removeAttribute('aria-invalid')
      b.el.classList.toggle('ask', marks.some((m) => m.level === 'check'))
      if (b.show && document.activeElement !== b.el) { const v = b.show(); if (v && b.el.value !== v) b.el.value = v }
    }
    const b = root.querySelector('#draft-apply')
    if (b) b.disabled = !M.can_apply
  }

  // ---------- the buttons ----------
  const apply = once(async () => {
    if (!await settled()) return
    const out = await run(() => call('draft.apply', { id: M.id }))
    if (!out) return
    reveal(root)
    byId('draft-done')?.focus({ preventScroll: true })
  })
  const again = once(async () => {
    if (!await confirmAsk(t('read.again_title'), t('read.again_body'), t('read.again'), true)) return
    turns++
    clearTimeout(timer)
    timer = 0
    await run(() => call('draft.read', { text: M.text, ...(M.sample && { sample: true }) }))
    byId('read-stop')?.focus({ preventScroll: true })
  })
  const undo = once(async () => {
    const out = await run(() => call('draft.undo', { id: M.id }))
    if (!out) return
    say(out.kept > 0 ? t('draft.undone_kept', { n: out.kept }) : t('draft.undone'))
    reveal(root)
    byId('draft-apply')?.focus({ preventScroll: true })
  })
  return { draw }
})()
