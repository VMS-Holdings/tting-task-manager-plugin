// A sale being written: new, changed, returned or copied. The server counts, this shows what it says while the person types.
const { openSaleForm } = (() => {
  const MODES = ['excluded', 'included', 'none']
  const blank = () => ({ item_id: null, name: '', spec: '', unit: '', qty: null, price: null, by: 'auto', no_tax: false, note: '' })
  const isBlank = (l) => !l.item_id && !l.name.trim() && l.qty == null && l.price == null && !l.note.trim()
  /** What a box holds that is no number goes as nothing, and the server says what is missing. */
  const clean = (v) => typeof v === 'number' && Number.isNaN(v) ? null : v
  const sameLines = (a, b) => same(bodyOf({ lines: a }).lines, bodyOf({ lines: b }).lines)
  const bodyOf = ({ typed, ...st }) => ({ ...st, lines: st.lines.map((l) => ({ ...l, qty: clean(l.qty), price: clean(l.price) })) })

  async function openSaleForm({ as, id, customer_id, form } = {}) {
    try {
      const st = form ?? (as ? await call('sale.form', { as, id, customer_id }) : null)
        ?? { id: null, customer_id: customer_id ?? null, date: S.today, tax_mode: S.prefs.tax_mode, due: null, memo: '', origin_id: null, lines: [] }
      if (!st.lines.length) st.lines.push(blank())
      const [origin, was] = await Promise.all([st.origin_id ? call('sale.get', { id: st.origin_id }) : null, st.id ? call('sale.get', { id: st.id }) : null])
      show(st, origin?.sale.number, was, as ? `form-${as}-${id}` : customer_id ? `form-for-${customer_id}` : 'form')
    } catch (e) { sayError(e) }
  }

  function show(st, origin, was, place) {
    const as = st.origin_id ? 'form.return' : st.id ? 'form.edit' : 'form.new'
    /** The last answer of `sale.check`. */
    let R = null, asked = 0, timer = 0
    /** Spots that change while typing: made again with the sheet. */
    let at = {}
    /** Lines whose price was typed here. Those that came with the form say nothing of where it is from. */
    const own = new WeakSet()
    /** The price such a line came with is of the item it came with. */
    const came = new WeakMap()
    const keepPrice = (l) => { if (l.item_id && l.by === 'hand' && !own.has(l) && !came.has(l)) came.set(l, { id: l.item_id, price: l.price }) }
    st.typed = customerOf(st.customer_id)?.name ?? st.customer_name ?? ''

    function changed(ms = 150) {
      clearTimeout(timer)
      timer = setTimeout(count, ms)
    }
    async function count() {
      const mine = ++asked
      try {
        const got = await call('sale.check', bodyOf(st))
        if (mine !== asked) return
        R = got
        if (SHEETS.includes(sheet)) patch()
      } catch (e) { if (mine === asked) console.error(e) }
    }

    // ---------- who and when ----------
    function setCustomer(c, name = null) {
      st.customer_id = c?.id ?? null
      if (name) st.customer_name = name
      else delete st.customer_name
      st.typed = c?.name ?? name ?? st.typed
      delete sheet.bad.customer
      noteBad()
      changed(0)
      patch()
    }
    const customers = (typed) => {
      const now = customerOf(st.customer_id)?.name, words = typed.trim() === now ? '' : typed.trim()
      return [...S.customers.filter((c) => (!c.hidden || c.id === st.customer_id) && fits(c.name, words)).slice(0, 50).map((c) => ({ key: c.id, label: c.name, hint: c.balance ? money(c.balance) : '', pick: (el, tab) => { el.value = c.name; setCustomer(c); if (!tab) step(el) } })),
        words && !S.customers.some((c) => sameKey(c.name) === sameKey(words)) && { key: 'new', label: t('form.customer_new', { name: words }), pick: (el, tab) => { el.value = words; setCustomer(null, words); if (!tab) step(el) } }].filter(Boolean)
    }
    function customerBox() {
      const box = findBox({ value: st.typed, eager: true, list: customers, id: 'form-customer', maxlength: 80, placeholder: t('form.customer_find'), 'data-first': !st.customer_id, ontype: (v) => { st.typed = v; if (st.customer_id || st.customer_name) { st.customer_id = null; delete st.customer_name; changed(); patch() } } })
      box.firstChild.addEventListener('blur', () => {
        const c = !st.customer_id && !st.customer_name && st.typed.trim() && S.customers.find((x) => !x.hidden && sameKey(x.name) === sameKey(st.typed))
        if (c) { box.firstChild.value = c.name; setCustomer(c) }
      })
      return box
    }
    const dueBox = () => field('due', t('form.due'), dateBox(st.due ?? R?.due ?? '', { id: 'form-due', typed: (iso) => { st.due = iso || null; changed() } }))
    const lastOnes = once(async () => {
      if (st.lines.some((l) => !isBlank(l)) && !await confirmAsk(t('act.leave_title'), t('act.leave_body'), t('form.last'))) return
      const last = await call('sale.form', { as: 'last', customer_id: st.customer_id })
      if (!last) return say(t('form.no_last'))
      st.lines = last.lines
      st.tax_mode = last.tax_mode
      R = null
      sheet.bad = {}
      drawSheets()
      count()
      byId('form-line-0-qty')?.focus()
    })

    // ---------- lines ----------
    function pickItem(n, item, name, plain, el, tab) {
      const l = st.lines[n]
      if (!(item && item.id === l.item_id)) {
        delete l.new_item
        const had = item && !own.has(l) && came.get(l)
        if (had) Object.assign(l, had.id === item.id ? { by: 'hand', price: had.price } : { by: 'auto' })
        Object.assign(l, item ? { item_id: item.id, name: item.name, spec: item.spec, unit: item.unit, no_tax: item.no_tax } : { item_id: null, name, ...(!plain && { new_item: true }) }, l.by === 'auto' && { price: null })
        if (l.qty == null) { l.qty = 1000; at.lines[n].qty.value = inBox(1000, 3) }
        if (had && l.by === 'hand') at.lines[n].price.value = inBox(l.price, pricePlaces())
        el.value = l.name
        at.lines[n].unit.value = l.unit
        at.lines[n].under()
        delete sheet.bad[`line.${n}.name`]
        noteBad()
        changed(0)
      }
      if (!tab) step(el)
    }
    const items = (n) => (typed) => {
      const l = st.lines[n], words = l.item_id && typed.trim() === l.name ? '' : typed.trim()
      return [...S.items.filter((i) => (!i.hidden || i.id === l.item_id) && fits(`${i.name} ${i.spec}`, words, itemKey)).slice(0, 50).map((i) => ({ key: i.id, label: i.name, hint: [i.spec, i.price != null && priceText(i.price)].filter(Boolean).join(' · '), pick: (el, tab) => pickItem(n, i, null, false, el, tab) })),
        ...(words ? [{ key: 'new', label: t('form.item_new', { name: words }), pick: (el, tab) => pickItem(n, null, words, false, el, tab) }, { key: 'plain', label: t('form.item_plain', { name: words }), pick: (el, tab) => pickItem(n, null, words, true, el, tab) }] : [])]
    }
    function lineRow(l, n) {
      keepPrice(l)
      const id = `form-line-${n}`, spots = at.lines[n] = {}, name = (key) => `line.${n}.${key}`, label = (key) => ({ 'aria-label': `${t('form.' + key)} ${n + 1}` })
      const drop = icoBtn('x', `${t('form.remove_line')} ${n + 1}`, () => { st.lines.splice(n, 1); if (!st.lines.length) st.lines.push(blank()); R = null; sheet.bad = {}; drawSheets(); count(); byId(`form-line-${Math.min(n, st.lines.length - 1)}-item`)?.focus() }, { id: id + '-drop', class: 'icon drop-line' })
      spots.sum = h('output', { class: 'num' })
      const sum = h('div', { class: 'field sum' }, h('span', { class: 'name' }, t('form.amount')), spots.sum)
      if (l.discount) {
        return h('li', { class: 'line discount' }, h('div', { class: 'field item' }, h('span', { class: 'fixed' }, l.name)),
          h('div', { class: 'price' }, field(name('price'), t('form.discount_amount'), spots.price = priceBox(typeof l.price === 'number' ? -l.price : null, (v) => { l.price = v == null || Number.isNaN(v) ? null : -Math.abs(v); changed() }, { id: id + '-price', placeholder: t('form.discount_amount') }))), sum, h('div', { class: 'note' }, note()), drop)
      }
      const under = h('div', { class: 'under' })
      spots.under = () => {
        const loose = !l.item_id && l.name.trim()
        under.replaceChildren(...(l.item_id ? [l.spec && h('span', { class: 'hint' }, l.spec), l.no_tax && h('span', { class: 'tag' }, t('form.no_tax'))]
          : loose ? [h('span', { class: 'tag' }, t(l.new_item ? 'draft.is_new' : 'draft.plain_item')), textBox(l, 'spec', { id: id + '-spec', maxlength: 60, placeholder: t('form.spec'), 'aria-label': `${t('form.spec')} ${n + 1}` }), tick(l.no_tax, t('form.no_tax'), (on) => { l.no_tax = on; changed(0) }, { id: id + '-free' })] : []).filter(Boolean))
      }
      function note() { return field(name('note'), t('form.note'), textBox(l, 'note', { id: id + '-note', maxlength: 100, ...label('note') })) }
      const item = field(name('name'), t('form.item'), findBox({ value: l.name, eager: true, list: items(n), id: id + '-item', maxlength: 80, placeholder: t('form.item_find'), ...label('item'), ontype: (v) => {
        const had = l.item_id || l.new_item
        l.name = v
        if (!had) return (!!v.trim() !== !!under.childElementCount) && spots.under()
        l.item_id = null
        l.no_tax = false
        delete l.new_item
        if (l.by === 'auto') l.price = null
        spots.under()
        changed()
      } }), under)
      item.querySelector('input').addEventListener('blur', (e) => {
        const same = !l.item_id && !l.new_item && l.name.trim() ? S.items.filter((i) => !i.hidden && itemKey(i.name) === itemKey(l.name)) : []
        if (same.length === 1) pickItem(n, same[0], null, false, e.target, true)
        else spots.under()
      })
      spots.unit = textBox(l, 'unit', { id: id + '-unit', maxlength: 10, ...label('unit') })
      spots.qty = numBox(l.qty, 3, (v) => { l.qty = v; changed() }, { id: id + '-qty', ...label('qty') })
      spots.price = priceBox(l.price, (v) => { Object.assign(l, v == null ? { by: 'auto', price: null } : { by: 'hand', price: v }); own.add(l); changed() }, { id: id + '-price', ...label('price') })
      spots.price.addEventListener('blur', () => patch())
      spots.why = h('span', { class: 'whyspot' })
      spots.under()
      item.classList.add('item')
      return h('li', { class: 'line' }, item, h('div', { class: 'qty' }, field(name('qty'), t('form.qty'), spots.qty)), h('div', { class: 'unit' }, field(name('unit'), t('form.unit'), spots.unit)),
        h('div', { class: 'price' }, field(name('price'), t(st.tax_mode === 'included' ? 'form.price_included' : 'form.price'), spots.price, spots.why)), sum, h('div', { class: 'note' }, note()), drop)
    }
    function add(line) {
      const n = st.lines.length
      st.lines.push(line)
      drawSheets()
      count()
      byId(`form-line-${n}-${line.discount ? 'price' : 'item'}`)?.focus()
    }
    /** Enter goes on: over the boxes of a line, then to the next line, a new one, or the save button after an empty one. */
    function step(el) {
      const m = /^form-line-(\d+)-(item|spec|qty|unit|price|note)$/.exec(el.id)
      if (!m) return (el.id === 'form-customer' ? byId('form-line-0-item') : byId({ 'form-date': 'form-mode', 'form-due': 'form-line-0-item' }[el.id]))?.focus()
      const n = Number(m[1]), l = st.lines[n]
      if (m[2] === 'item' && isBlank(l) && st.lines.length > 1) return byId('form-save').focus()
      const next = { item: 'qty', spec: 'qty', qty: 'price', unit: 'price' }[m[2]]
      if (next) { byId(`form-line-${n}-${next}`)?.focus(); return byId(`form-line-${n}-${next}`)?.select() }
      n + 1 < st.lines.length ? byId(`form-line-${n + 1}-${st.lines[n + 1].discount ? 'price' : 'item'}`)?.focus() : st.lines.length < 50 ? add(blank()) : byId('form-save').focus()
    }
    function keys(e) {
      if (e.key !== 'Enter' || e.isComposing || e.keyCode === 229 || e.target.tagName !== 'INPUT') return
      if (e.metaKey || e.ctrlKey) { e.preventDefault(); return sheet.submit() }
      if (e.defaultPrevented || e.target.type === 'checkbox') return
      e.preventDefault()
      step(e.target)
    }

    const history = (n) => async () => {
      const l = st.lines[n]
      try {
        const { here, others } = await call('price.history', { customer_id: st.customer_id, item_id: l.item_id, ...(st.id && { except: st.id }) })
        const row = (p) => h('li', {}, h('button', { type: 'button', onclick: () => { Object.assign(l, { by: 'hand', price: p.price }); own.add(l); shutSheet(); changed(0); byId(`form-line-${n}-price`)?.focus() } },
          h('span', {}, dayShort(p.date)), h('span', { class: 'sub' }, [p.customer, p.tax_mode !== st.tax_mode && t('tax.' + p.tax_mode)].filter(Boolean).join(' · ')), h('b', {}, priceText(p.price))))
        const part = (title, list) => [h('h3', {}, title), list.length ? h('ul', { class: 'prices' }, list.map(row)) : h('p', { class: 'hint' }, t('form.history_empty'))]
        openSheet({ id: 'history', title: () => `${t('form.history')}: ${l.name}`, make: () => [st.customer_id && part(t('form.history_here'), here), part(t('form.history_others'), others)] })
      } catch (e) { sayError(e) }
    }

    // ---------- what the server counted ----------
    function patch() {
      const c = customerOf(st.customer_id)
      at.who.replaceChildren(...(st.customer_name ? [h('span', { class: 'tag' }, t('draft.is_new'))] : c ? [
        h('span', {}, [(R?.balance ?? c.balance) < 0 ? t('form.now_prepaid', { amount: money(-(R?.balance ?? c.balance)) }) : t('form.now', { amount: money(R?.balance ?? c.balance) }),
          c.limit != null && !(R?.over > 0) && c.limit >= (R?.balance ?? c.balance) && t('form.room', { amount: money(c.limit - (R?.balance ?? c.balance)) })].filter(Boolean).join(', ')),
        R?.over > 0 && h('b', { class: 'warn' }, t('form.room_over', { amount: money(R.over) }))].filter(Boolean) : []))
      at.last.hidden = !c || !!st.id || !!st.origin_id
      at.last.disabled = !R?.has_last
      at.last.title = R && !R.has_last ? t('form.no_last') : ''
      if (st.due == null && R?.due && !at.due.contains(document.activeElement) && at.due.querySelector('.whenbox')?.dataset.iso !== R.due) { at.due.replaceChildren(dueBox()); noteBad() }
      st.lines.forEach((l, n) => {
        const spots = at.lines[n], got = R?.lines[n]
        spots.sum.textContent = got && l.qty != null && got.price != null ? money(st.tax_mode === 'included' ? got.total : got.supply, { bare: true }) : '–'
        if (l.discount) return
        if (l.by === 'auto' && document.activeElement !== spots.price) spots.price.value = inBox(got?.price, pricePlaces())
        const why = l.by === 'hand' ? own.has(l) && priceWhy({ kind: 'hand' }) : priceWhy(got?.from), key = JSON.stringify([why, l.item_id])
        if (spots.whyKey === key) return
        spots.whyKey = key
        spots.why.replaceChildren(...(l.item_id ? [link(why || t('form.price_none'), history(n), { id: `form-line-${n}-why`, title: t('form.history') })] : []))
      })
      at.over.textContent = R?.return_over?.length ? t('form.return_over', { items: R.return_over.join(', ') }) : ''
      at.over.hidden = !at.over.textContent
      for (const k of ['supply', 'tax', 'total']) at[k].textContent = R ? money(R[k], { bare: k !== 'total' }) : '–'
    }

    const make = () => {
      at = { lines: [], who: h('div', { class: 'whonow', role: 'status' }), last: btn(t('form.last'), lastOnes, 'small', { id: 'form-last' }), due: h('div'), over: h('p', { class: 'note', role: 'status' }), supply: at.supply, tax: at.tax, total: at.total }
      at.due.append(dueBox())
      return h('div', { class: 'saleform', onkeydown: keys },
        origin && h('p', { class: 'hint' }, t('form.return_of', { number: origin })),
        h('div', { class: 'ends' }, h('div', { class: 'who' }, field('customer', t('form.customer'), customerBox())), field('date', t('form.date'), dateBox(st.date, { id: 'form-date', typed: (iso) => { st.date = iso; changed() } })),
          field('tax_mode', t('form.tax_mode'), select(st.tax_mode, MODES.map((m) => [m, t('tax.' + m)]), (v) => { st.tax_mode = v; still(drawSheets); changed(0) }, { id: 'form-mode' })), at.due),
        h('div', { class: 'whoside' }, at.who, at.last),
        h('div', { class: 'lines' }, h('div', { class: 'heads', 'aria-hidden': 'true' }, ['item', 'qty', 'unit', st.tax_mode === 'included' ? 'price_included' : 'price', 'amount', 'note'].map((k) => h('span', { class: 'h-' + k }, t('form.' + k)))), h('ul', {}, st.lines.map(lineRow))),
        h('div', { class: 'acts more-lines' }, btn([svg('plus', 14), t('form.add_line')], () => add(blank()), 'small', { id: 'form-add', disabled: st.lines.length >= 50 }), btn([svg('plus', 14), t('form.add_discount')], () => add({ ...blank(), name: t('form.discount'), qty: 1000, by: 'hand', discount: true }), 'small quiet', { id: 'form-discount', disabled: st.lines.length >= 50 })),
        at.over,
        field('memo', t('form.memo'), h('textarea', { id: 'form-memo', maxlength: 500, rows: 2, value: st.memo, oninput: (e) => { st.memo = e.target.value } }), h('span', { class: 'hint' }, t('form.memo_hint'))))
    }
    const foot = () => {
      const sum = (k) => h('span', { class: 'fsum ' + k }, h('span', { class: 'sub' }, t('form.' + k)), at[k] = h('b'))
      const out = [h('div', { class: 'fsums', role: 'status' }, sum('supply'), sum('tax'), sum('total')), h('span', { class: 'acts last' }, btn(t('act.cancel'), closeSheet, 'quiet', { id: 'form-cancel' }), btn(t('act.save'), null, 'accent', { id: 'form-save', type: 'submit' }))]
      patch()
      return out
    }

    /** The lines are saved as one list: a line changed elsewhere goes into the list here, unless the same part of it was typed in. */
    function mergeLines(now) {
      const { base } = sheet
      if (sameLines(now, base.lines)) return false
      let both = false
      if (sameLines(st.lines, base.lines)) st.lines = structuredClone(now)
      else if (st.lines.length === base.lines.length && now.length === base.lines.length) now.forEach((l, n) => {
        const mine = st.lines[n], from = base.lines[n], other = (a) => a.item_id !== from.item_id || a.name !== from.name
        // The price that comes back with the item a line came with is the one saved now.
        if (came.get(mine)?.id === from.item_id) l.item_id ? came.set(mine, { id: l.item_id, price: l.price }) : came.delete(mine)
        // How many and how much were written for the item that stood there.
        if ((other(l) || other(mine)) && !sameLines([mine], [from]) && !sameLines([l], [from])) both = true
        else both = merge(mine, from, l) || both
      })
      else both = !sameLines(st.lines, now)
      base.lines = structuredClone(now)
      return both
    }
    /** How often there was something for the person to look at before saving. */
    let looks = 0
    async function renew() {
      const now = st.id ? await call('sale.form', { as: 'edit', id: st.id }) : null
      const from = now?.origin_id ?? (st.id ? null : st.origin_id)
      const [of, saved] = await Promise.all([from ? call('sale.get', { id: from }) : null, now ? call('sale.get', { id: st.id }) : null])
      return () => {
        let both = false
        if (now) {
          const { lines, ...rest } = now
          both = merge(st, sheet.base, rest)
          both = mergeLines(lines) || both
          was = saved
        }
        origin = of?.sale.number
        // The sale just read can have a customer or an item made after `S` was read: those are not gone.
        const nameOf = (id) => customerOf(id)?.name ?? (id === saved?.sale.customer_id ? saved.sale.customer : null)
        const nobody = !!st.customer_id && nameOf(st.customer_id) == null
        const loose = st.lines.filter((l) => l.item_id && !itemOf(l.item_id) && !now?.lines.some((x) => x.item_id === l.item_id))
        if (nobody) Object.assign(st, { customer_id: null, typed: '' })
        for (const l of loose) l.item_id = null
        if (st.customer_id) st.typed = nameOf(st.customer_id)
        if (sheet.base.customer_id) sheet.base.typed = nameOf(sheet.base.customer_id) ?? sheet.base.typed
        if (R?.lines.length !== st.lines.length) R = null
        drawSheets()
        count()
        if (nobody || loose.length) say(t(nobody ? 'gone.picked_customer' : 'gone.picked_item'), { error: true, ms: 8000 })
        else if (both) sayBoth()
        const look = both || nobody || loose.length > 0
        if (look) looks++
        return look
      }
    }

    async function submit() {
      if (st.id && await renewSheet()) return
      const seen = looks
      /** After a question. What was changed elsewhere meanwhile goes in first, or stops the saving. */
      const stop = async () => !SHEETS.includes(sheet) || (!!st.id && await renewSheet()) || looks !== seen
      const save = (more) => changing(() => call('sale.save', { ...(st.id ? { id: st.id, ...newIn(bodyOf(st), bodyOf(sheet.base)) } : bodyOf(st)), ...more }))
      const kept = st.lines.filter((l) => !isBlank(l))
      if (kept.length && kept.length < st.lines.length) { st.lines = kept; R = null; drawSheets() }
      if (was && was.sale.customer_id !== st.customer_id && (was.linked_payments > 0 || was.returns.length || was.sale.origin)
        && (!await confirmAsk(t('form.unlink_title'), t('form.unlink_body'), t('form.unlink')) || await stop())) return
      let out = await save()
      if (out.over) {
        if (!await confirmAsk(t('form.over_title'), t('form.over_body', { amount: money(out.over) }), t('form.over_save')) || await stop()) return
        out = await save({ allow_over: true })
      }
      if (out.wrong) { count(); return showBad(out.wrong) }
      // The sale the form was opened from makes way for the one that was saved.
      do SHEETS.pop(); while (topSheet()?.id === 'sale')
      drawSheets()
      await load()
      openSale(out.id)
    }
    const sheet = openSheet({ id: 'form', place, title: () => t(as), wide: true, state: st, make, foot, submit, renew, gone: 'gone.sale' })
    if (st.customer_id) byId(isBlank(st.lines[0]) ? 'form-line-0-item' : `form-line-0-${st.lines[0].discount ? 'price' : 'qty'}`)?.focus({ preventScroll: true })
    count()
  }
  return { openSaleForm }
})()
