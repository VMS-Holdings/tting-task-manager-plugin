// Fields with a reason under them, the form of one item (as a page and as a window), and many items from options.
Object.assign(Goods, {
  uploads: new Set(),
  askLeave: () => confirmAsk(t('item.leave_title'), t('item.leave_body'), t('item.leave'), true),
  /** A label, a control and the room for what is wrong with it. */
  field: (key, label, control, { id, must = false, side = null } = {}) => h('div', { class: 'gf', 'data-f': key }, h('label', { class: 'lab', for: id }, label, must && h('span', { class: 'c-low', 'aria-hidden': 'true' }, ' *')),
    h('div', { class: 'gf-in' }, h('div', { class: 'gf-line' }, control, side), h('p', { class: 'err', role: 'alert', hidden: true }))),
  /** Shows what is wrong in the field `key` of `root`, or clears it. False when there is no such field. */
  fault(root, key, message) {
    const box = [...root.querySelectorAll('[data-f]')].find((f) => f.dataset.f === key)
    if (!box) return false
    const err = box.querySelector('.err')
    err.hidden = !message
    err.textContent = message ? t(message) : ''
    box.querySelectorAll('input, .goods-photo > button').forEach((i) => (message ? i.setAttribute('aria-invalid', 'true') : i.removeAttribute('aria-invalid')))
    return true
  },
  /** Shows every fault and goes to the first. */
  faults(root, errors) {
    root.querySelectorAll('[data-f]').forEach((f) => Goods.fault(root, f.dataset.f, errors[f.dataset.f]))
    const lost = Object.entries(errors).find(([key]) => ![...root.querySelectorAll('[data-f]')].some((f) => f.dataset.f === key))
    if (lost) say(t(lost[1]), { error: true })
    const first = root.querySelector('[aria-invalid="true"]')
    first?.focus()
    first?.scrollIntoView({ block: 'nearest' })
  },
  /** What was typed for an attribute as it is saved: { value } or { error }. */
  readValue(attr, typed) {
    if (attr.kind === 'file') return { value: typed?.id ?? '' }
    const text = String(typed ?? '').trim()
    if (!text) return { value: '' }
    if (attr.kind === 'number') { const n = parseNum(text, { minus: true }); return n == null ? { error: numFault(text, 'bad.number') } : { value: String(n) } }
    if (attr.kind === 'date') {
      const m = /^(\d{4})[-./](\d{1,2})[-./](\d{1,2})$/.exec(text)
      const value = m && `${m[1]}-${m[2].padStart(2, '0')}-${m[3].padStart(2, '0')}`
      return m && ymd(new Date(Number(m[1]), m[2] - 1, Number(m[3])).getTime()) === value ? { value } : { error: 'bad.date' }
    }
    return text.length > 255 ? { error: 'bad.long' } : { value: text }
  },
  typedOf: (attr, value) => (attr.kind === 'number' && value ? plain(Number(value)) : value ?? ''),
  /** Offers words under `input`. Enter takes one only after an arrow chose it. */
  suggest(input, words, onpick) {
    const box = h('div', { class: 'menu goods-words', role: 'listbox' })
    let at = -1, quiet = false
    const mine = () => popped?.box === box
    const take = (word) => { closePop(); onpick(word); quiet = true; input.focus(); quiet = false }
    const draw = () => {
      const list = words()
      at = Math.min(at, list.length - 1)
      refill(box, list.map((w, n) => h('button', { type: 'button', role: 'option', tabindex: '-1', class: n === at ? 'at' : '', 'aria-selected': String(n === at), onclick: () => take(w) }, h('span', { class: 'cut' }, w))))
      box.words = list
      return list.length
    }
    const open = () => { if (quiet) return; at = -1; if (!draw()) { if (mine()) closePop() } else if (mine()) popped.place(); else pop(input, box, { width: 'same' }) }
    for (const type of ['focus', 'click', 'input']) input.addEventListener(type, open)
    input.addEventListener('keydown', (e) => {
      if (e.isComposing) return
      if (e.key === 'Tab' && mine()) closePop()
      if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
        e.preventDefault()
        if (!mine()) return open()
        at = Math.max(-1, Math.min(box.words.length - 1, at + (e.key === 'ArrowDown' ? 1 : -1)))
        draw()
        box.children[at]?.scrollIntoView({ block: 'nearest' })
      }
      if (e.key === 'Enter' && mine()) {
        if (at >= 0) { e.preventDefault(); e.stopImmediatePropagation(); take(box.words[at]) } else closePop()
      }
    })
  },
  /** The control for a value of `attr`. `onchange` gets the text, or the file. */
  valueInput(attr, value, onchange, { id, label = attr.name } = {}) {
    if (attr.kind === 'file') return Goods.fileInput(value, onchange, { id, label })
    const input = h('input', { id, 'aria-label': label, autocomplete: 'off', value: value ?? '', inputmode: attr.kind === 'number' ? 'decimal' : null, placeholder: attr.kind === 'date' ? ymd(Date.now()) : null, oninput: () => onchange(input.value) })
    const set = (v) => { input.value = v; onchange(v); input.dispatchEvent(new CustomEvent('taken', { bubbles: true })) }
    if (attr.kind === 'text') Goods.suggest(input, () => usedValues(attr, input.value), set)
    if (attr.kind !== 'date') return input
    const button = icoBtn('calendar', `${label}: ${t('field.date')}`, () => {
      if (popped?.anchor === button) return closePop()
      const read = Goods.readValue(attr, input.value).value
      const from = read ? new Date(`${read}T00:00`).getTime() : null
      let month = from ?? Date.now()
      const box = h('div', { class: 'menu goods-cal' })
      const draw = () => refill(box, calendar({ month, from, onmonth: (m) => { month = m; draw() }, onpick: (at) => { closePop(); set(ymd(at)); input.focus() } }))
      draw()
      pop(button, box, { right: true })
    }, { size: 16 })
    return h('div', { class: 'combo goods-date' }, input, button)
  },
  fileInput(value, onchange, { id, label }) {
    const box = h('div', { class: 'goods-file' })
    const use = async ([file]) => {
      if (file.size > 10 * 1024 * 1024) return say(t('bad.file_size'), { error: true })
      refill(box, spin(), h('span', { class: 'cut' }, file.name))
      const work = readFile(file).then(({ name, mime, b64 }) => call('files.add', { name, mime, b64 }))
      Goods.uploads.add(work)
      try { value = await work; onchange(value) } catch (e) { sayError(e) } finally { Goods.uploads.delete(work); draw() }
    }
    const draw = () => refill(box, value ? h('span', { class: 'token' }, h('button', { class: 'link cut', type: 'button', title: value.name, onclick: () => keepFile(() => call('file.save', { id: value.id })) }, value.name),
      icoBtn('x', t('act.remove'), () => { value = null; onchange(null); draw(); box.querySelector('button').focus() }, { size: 13 })) : btn(t('item.file_choose'), () => pickFiles(use), { icon: 'clip', cls: 'small', id, 'aria-label': `${label}: ${t('item.file_choose')}` }))
    draw()
    return dropFiles(box, use)
  },
  /** The place for a photo: press it or drop a picture on it. `name()` gives the letter when there is none. */
  photoInput(value, name, onchange) {
    const box = h('div', { class: 'goods-photo', 'data-f': 'photo' })
    const err = h('p', { class: 'err', role: 'alert', hidden: true })
    const use = async ([file]) => {
      const work = shrink(file)
      Goods.uploads.add(work)
      try { value = await work; onchange(value); err.hidden = true } catch (e) { err.textContent = errorText(e); err.hidden = false } finally { Goods.uploads.delete(work) }
      draw()
    }
    const draw = () => refill(box, h('button', { type: 'button', id: 'f-photo', 'aria-label': t(value ? 'item.photo_change' : 'item.photo_add'), title: t('item.photo_drop'), onclick: () => pickFiles(use, { accept: 'image/*' }) },
      value ? photo({ photo: value, name: name() }, 94) : h('span', { class: 'goods-nophoto' }, svg('photo', 24), h('span', {}, t('item.photo_add')))), value && link(t('item.photo_remove'), () => { value = ''; onchange(''); draw(); box.querySelector('button').focus() }), err)
    draw()
    return dropFiles(box, use)
  },
  /** The fields of one item. `item`: the one being edited. Gives { node, dirty, save, sync }. */
  itemForm({ item = null, name = '', barcode = '', inWindow = false, onenter }) {
    const v = item ? { name: item.name, sku: item.sku, barcode: item.barcode, photo: item.photo, buy: plain(item.buy), sell: plain(item.sell), safety: plain(item.safety), initial: '', values: {} }
      : { name, sku: '', barcode, photo: '', buy: '', sell: '', safety: '', initial: '', values: {} }
    for (const a of S.attrs) if (item?.values[a.id] != null) v.values[a.id] = Goods.typedOf(a, item.values[a.id])
    const was = JSON.stringify(v)
    const node = h('div', { class: 'gform', onkeydown: (e) => {
      // A scanner ends every code with Enter: in the barcode that only moves on.
      if (e.key !== 'Enter' || e.isComposing || e.defaultPrevented || e.target.tagName !== 'INPUT') return
      e.preventDefault()
      if (e.target.id === 'f-barcode') node.querySelector('[data-f^="attr:"] input, #f-buy')?.focus()
      else onenter()
    }, oninput: (e) => clear(e), ontaken: (e) => clear(e) })
    const clear = (e) => { const f = e.target.closest('[data-f]'); if (f) Goods.fault(node, f.dataset.f, null) }
    const text = (key, extra = {}) => { const input = h('input', { id: `f-${key}`, value: v[key], autocomplete: 'off', oninput: () => { v[key] = input.value }, ...extra }); return input }
    const number = (key, extra) => text(key, { inputmode: 'decimal', ...extra })
    const code = (kind) => {
      const input = text(kind, kind === 'sku' ? { placeholder: t('item.sku_auto') } : {})
      const make = btn(t('item.make_code'), Goods.once(async () => { try { input.value = v[kind] = (await call('item.codes', { kind, n: 1 })).codes[0]; Goods.fault(node, kind, null) } catch (e) { sayError(e) } }), { id: `make-${kind}`, 'aria-label': `${t(`field.${kind}`)}: ${t('item.make_code')}` })
      return Goods.field(kind, t(`field.${kind}`), input, { id: `f-${kind}`, side: make })
    }
    const attrs = h('div', { class: 'gsec' })
    let drawn = ''
    /** An attribute may be made, renamed or deleted elsewhere while the form is open. */
    const sync = () => {
      const now = JSON.stringify(S.attrs.map((a) => [a.id, a.name, a.kind]))
      if (now === drawn) return
      drawn = now
      refill(attrs, (S.attrs.length > 0 || !inWindow) && h('div', { class: 'gsec-top' }, h('b', {}, t('field.attrs')), h('span', { class: 'gap' }), !inWindow && link(t('item.edit_attrs'), () => go('attrs'))),
        S.attrs.map((a) => Goods.field(`attr:${a.id}`, a.name, Goods.valueInput(a, v.values[a.id], (x) => { v.values[a.id] = x }, { id: `f-attr-${a.id}` }), { id: `f-attr-${a.id}` })))
      attrs.hidden = !attrs.children.length
    }
    sync()
    refill(node, h('div', { class: 'gsec goods-head' }, h('div', {}, Goods.field('name', t('field.name'), text('name', { required: true }), { id: 'f-name', must: true }), code('sku'), code('barcode')), Goods.photoInput(v.photo, () => v.name, (x) => { v.photo = x })), attrs,
      h('div', { class: 'gsec' }, Goods.field('buy', t('field.buy'), number('buy', { placeholder: '0' }), { id: 'f-buy' }), Goods.field('sell', t('field.sell'), number('sell', { placeholder: '0' }), { id: 'f-sell' })),
      h('div', { class: 'gsec' }, !item && Goods.field('initial', t('field.initial'), number('initial', { placeholder: '0' }), { id: 'f-initial' }), Goods.field('safety', t('field.safety'), number('safety', { placeholder: t('item.safety_hint') }), { id: 'f-safety' })))
    function read() {
      const errors = {}, values = {}
      const num = (key, digits, empty, bad) => { if (!v[key].trim()) return empty; const n = parseNum(v[key], { digits }); if (n == null) errors[key] = numFault(v[key], bad); return n }
      if (!v.name.trim()) errors.name = 'bad.name_empty'
      else if (v.name.trim().length > 255) errors.name = 'bad.name_long'
      for (const key of ['sku', 'barcode']) if (v[key].trim().length > 255) errors[key] = 'bad.long'
      for (const a of S.attrs) { const got = Goods.readValue(a, v.values[a.id]); if (got.error) errors[`attr:${a.id}`] = got.error; else values[a.id] = got.value }
      const data = { name: v.name.trim(), sku: v.sku.trim(), barcode: v.barcode.trim(), photo: v.photo, buy: num('buy', 3, 0, 'bad.price'), sell: num('sell', 3, 0, 'bad.price'), safety: num('safety', 4, null, 'bad.safety'), values }
      if (item) Object.assign(data, { id: item.id, rev: item.rev })
      else data.initial = num('initial', 4, 0, 'bad.new_qty')
      return { errors, data }
    }
    /** Gives { id }, { gone }, { theirs }, or null when it stays open. */
    async function save() {
      closePop()
      await Promise.allSettled([...Goods.uploads])
      sync()
      const { errors, data } = read()
      Goods.faults(node, errors)
      if (Object.keys(errors).length) return null
      return Goods.settle((extra) => call('item.save', { ...data, ...extra }), node, (r) => confirmAsk(t('item.dup_title'), t('item.dup_body', { names: r.dup.join(', ') }), t('item.dup_go')))
    }
    return { node, save, sync, item, dirty: () => JSON.stringify(v) !== was }
  },
  /** Sends a change and asks about what comes back until it is saved or given up. */
  async settle(send, node, askTwin) {
    const extra = {}
    for (;;) {
      let r
      try { r = await send(extra) } catch (e) { sayError(e); return null }
      if (r.errors) { Goods.faults(node, r.errors); return null }
      if (r.dup) { if (!await askTwin(r)) return null; extra.dup_ok = true; continue }
      if (r.conflict === 'gone') return { gone: true }
      if (r.conflict) {
        const answer = await askConflict()
        if (!answer) return null
        if (answer === 'theirs') return { theirs: true }
        extra.force = true
        continue
      }
      return r
    }
  },
  /** An item in a window, which may be above another one. */
  itemWindow({ id = null, name = '', barcode = '' }, done) {
    let form, d
    const make = () => { form = Goods.itemForm({ item: id ? itemOf(id) : null, name, barcode, inWindow: true, onenter: () => submit() }) }
    const submit = Goods.once(async () => {
      const out = await form.save()
      if (!out) return
      if (out.gone) { d.close(); await load(); return say(t('item.gone'), { error: true }) }
      if (out.theirs) { await load(); if (!itemOf(id)) { d.close(); return say(t('item.gone'), { error: true }) } make(); return d.draw([form.node]) }
      d.close()
      await load()
      say(t('item.saved'))
      const item = itemOf(out.id)
      if (item) done?.(item)
    })
    make()
    d = dialog({ title: t(id ? 'item.edit' : 'item.add'), cls: 'mid', focus: '#f-name', keep: () => !form.dirty() || Goods.askLeave(), body: [form.node],
      foot: [id && btn(t('act.detail'), async () => { await d.leave(); if (!dialogs.includes(d)) go('item', { id }) }, { cls: 'text pri' }), h('span', { class: 'gap' }), btn(t('act.cancel'), () => d.leave()), btn(t('act.save'), submit, { cls: 'main', id: 'save-item' })] })
  },
})
/** A window that adds an item. `done(item)` comes after it is saved. */
window.openItemForm = (start, done) => Goods.itemWindow({ name: start?.name ?? '', barcode: start?.barcode ?? '' }, done)

;(() => {
  // ---------- the page ----------
  let form = null
  const out = (id) => (id && itemOf(id) ? ['item', { id }] : ['items', {}])
  function drawForm(root, id) {
    const submit = Goods.once(async () => {
      const mine = form
      const r = await mine.save()
      if (!r || !root.isConnected) return
      await load({ quiet: true })
      if (r.gone || (r.theirs && !itemOf(id))) { say(t('item.gone'), { error: true }); return go('items', {}, { force: true }) }
      if (r.theirs) return drawForm(root, id)
      say(t('item.saved'))
      Goods.list.picked = r.id
      go(...out(r.id), { force: true })
    })
    form = Goods.itemForm({ item: id ? itemOf(id) : null, onenter: submit })
    refill(root, h('button', { class: 'link crumb goods-crumb', type: 'button', id: 'crumb', onclick: () => go('items') }, svg('left', 13), t('nav.items')), heading(t(id ? 'item.edit' : 'item.add')), form.node,
      h('div', { class: 'finish' }, btn(t('act.save'), submit, { cls: 'main', id: 'save-item' }), btn(t('act.cancel'), () => go(...out(id)))))
  }
  PAGES['item-form'] = {
    draw(root, { id = null }) {
      if (id && !itemOf(id)) { say(t('item.gone'), { error: true }); return setTimeout(() => go('items', {}, { force: true })) }
      drawForm(root, id)
      if (!Goods.narrow()) byId('f-name').focus({ preventScroll: true })
    },
    refresh(root, { id = null }) {
      const now = id && itemOf(id)
      if (now && now.rev !== form.item.rev && !form.dirty()) drawForm(root, id)
      else form.sync()
    },
    typed: () => !!form?.dirty(),
    guard: () => !form?.dirty() || Goods.askLeave(),
  }
})()

;(() => {
  // ---------- many items from options ----------
  const MOST = 500
  const fresh = () => ({ name: '', barcode: '', buy: '', sell: '', initial: '', picks: {}, step: 1, rows: [], from: '' })
  let o = fresh(), busySaving = false
  const attrsHere = () => S.attrs.filter((a) => a.kind !== 'file')
  const picksOf = (a) => o.picks[a.id] ?? []
  const count = () => attrsHere().reduce((n, a) => n * Math.max(1, picksOf(a).length), 1)
  const dirty = () => o.step === 2 || [o.name, o.barcode, o.buy, o.sell, o.initial].some((x) => x.trim()) || Object.values(o.picks).some((p) => p.length)
  const crumb = () => h('button', { class: 'link crumb goods-crumb', type: 'button', id: 'crumb', onclick: () => go('items') }, svg('left', 13), t('nav.items'))

  /** Several values of one attribute as tokens. */
  function manyInput(attr, changed) {
    const list = () => (o.picks[attr.id] ??= [])
    const input = h('input', { id: `opt-values-${attr.id}`, 'aria-label': attr.name, autocomplete: 'off', placeholder: t('options.values_hint') })
    const box = h('div', { class: 'tokens', onclick: (e) => { if (e.target === box) input.focus() } })
    const draw = () => { refill(box, list().map((v, n) => h('span', { class: 'token' }, h('span', { class: 'cut' }, textOf(attr, v)), icoBtn('x', `${t('act.remove')} ${textOf(attr, v)}`, () => { list().splice(n, 1); draw(); input.focus(); changed() }, { size: 12 }))), input); input.placeholder = list().length ? '' : t('options.values_hint') }
    /** False when what is typed cannot be a value. */
    const commit = (text = input.value) => {
      const { value, error } = Goods.readValue(attr, text)
      const root = box.closest('.gform')
      if (root) Goods.fault(root, `attr:${attr.id}`, error)
      if (error) return false
      if (value && !list().includes(value)) list().push(value)
      input.value = ''
      if (value) { const had = document.activeElement === input; draw(); if (had) input.focus() }
      changed()
      return true
    }
    Goods.suggest(input, () => (attr.kind === 'text' ? usedValues(attr, input.value).filter((v) => !list().includes(v)) : []), commit)
    input.addEventListener('keydown', (e) => {
      if (e.isComposing) return
      if (e.key === 'Enter') { e.preventDefault(); e.stopPropagation(); commit() }
      if (e.key === 'Tab' && input.value.trim()) commit()
      if (e.key === 'Backspace' && !input.value && list().length) { list().pop(); draw(); input.focus(); changed() }
    })
    draw()
    box.commit = commit
    return box
  }

  function firstStep(root) {
    const total = h('span', { 'aria-live': 'polite' })
    const next = btn(t('act.next'), () => forward(), { cls: 'main', id: 'opt-next' })
    const changed = () => { const n = count(); total.className = n > MOST ? 'err' : ''; total.textContent = n > MOST ? t('options.too_many', { n }) : t('options.count', { n }); next.disabled = n > MOST }
    const text = (key, extra = {}) => { const input = h('input', { id: `opt-${key}`, value: o[key], autocomplete: 'off', oninput: () => { o[key] = input.value; Goods.fault(node, key, null) }, ...extra }); return Goods.field(key, t(`field.${key}`), input, { id: `opt-${key}`, must: key === 'name' }) }
    const boxes = attrsHere().map((a) => [a, manyInput(a, changed)])
    const node = h('div', { class: 'gform' }, h('div', { class: 'gsec' }, text('name'), text('barcode', { placeholder: t('options.barcode_same') })),
      boxes.length > 0 && h('div', { class: 'gsec' }, h('div', { class: 'gsec-top' }, h('b', {}, t('field.attrs')), h('span', { class: 'gap' }), link(t('item.edit_attrs'), () => go('attrs'))), boxes.map(([a, box]) => Goods.field(`attr:${a.id}`, a.name, box, { id: `opt-values-${a.id}` }))),
      h('div', { class: 'gsec' }, text('buy', { inputmode: 'decimal', placeholder: '0' }), text('sell', { inputmode: 'decimal', placeholder: '0' })), h('div', { class: 'gsec' }, text('initial', { inputmode: 'decimal', placeholder: '0' })))
    function forward() {
      if (!boxes.map(([, box]) => box.commit()).every(Boolean) || count() > MOST) return node.querySelector('[aria-invalid="true"]')?.focus()
      const errors = check(o)
      Goods.faults(node, errors)
      if (Object.keys(errors).length) return
      const from = JSON.stringify([o.name, o.barcode, o.buy, o.sell, o.initial, attrsHere().map((a) => [a.id, picksOf(a)])])
      if (from !== o.from) {
        o.from = from
        let mixes = [{}]
        for (const a of attrsHere()) if (picksOf(a).length) mixes = mixes.flatMap((m) => picksOf(a).map((v) => ({ ...m, [a.id]: Goods.typedOf(a, v) })))
        o.rows = mixes.map((values) => ({ name: o.name, barcode: o.barcode, buy: o.buy, sell: o.sell, initial: o.initial, values }))
      }
      o.step = 2
      redraw()
    }
    changed()
    refill(root, crumb(), heading(t('options.title')), h('p', { class: 'sub goods-lead' }, t('options.lead')), node, h('div', { class: 'finish' }, next, btn(t('act.cancel'), () => go('items')), h('span', { class: 'gap' }), total))
    if (!Goods.narrow()) byId('opt-name').focus({ preventScroll: true })
  }
  /** What is wrong in the texts of one line, by field. */
  function check(r) {
    const errors = {}
    if (!r.name.trim()) errors.name = 'bad.name_empty'
    else if (r.name.trim().length > 255) errors.name = 'bad.name_long'
    if (r.barcode.trim().length > 255) errors.barcode = 'bad.long'
    for (const key of ['buy', 'sell']) if (r[key].trim() && parseNum(r[key], { digits: 3 }) == null) errors[key] = numFault(r[key], 'bad.price')
    if (r.initial.trim() && parseNum(r.initial) == null) errors.initial = numFault(r.initial, 'bad.new_qty')
    if (r.values) for (const a of attrsHere()) { const { error } = Goods.readValue(a, r.values[a.id]); if (error) errors[`attr:${a.id}`] = error }
    return errors
  }

  function secondStep(root) {
    // What tells the lines apart comes right after the name, in sight without scrolling.
    const differs = (a) => picksOf(a).length > 1, attrCol = (a) => [`attr:${a.id}`, a.name, 120]
    const cols = [['name', t('field.name'), 170], ...attrsHere().filter(differs).map(attrCol), ['barcode', t('field.barcode'), 150], ['initial', t('field.initial'), 90], ['buy', t('field.buy'), 100], ['sell', t('field.sell'), 100], ...attrsHere().filter((a) => !differs(a)).map(attrCol)]
    const add = btn('', () => submit(), { cls: 'main', id: 'opt-save' })
    const counted = () => { add.textContent = t('options.add', { n: o.rows.length }); add.disabled = !o.rows.length }
    const line = (r) => {
      const cell = ([key, label]) => {
        const id = key.startsWith('attr:') && key.slice(5)
        const input = h('input', { 'aria-label': label, autocomplete: 'off', class: ['initial', 'buy', 'sell'].includes(key) ? 'num' : '', value: (id ? r.values[id] : r[key]) ?? '', oninput: () => { if (id) r.values[id] = input.value; else r[key] = input.value; Goods.fault(tr, key, null) } })
        return h('td', { 'data-f': key }, input, h('p', { class: 'err', role: 'alert', hidden: true }))
      }
      const tr = h('tr', {}, h('td', {}, icoBtn('x', t('options.row_remove'), () => { const next = tr.nextElementSibling ?? tr.previousElementSibling; o.rows.splice(o.rows.indexOf(r), 1); tr.remove(); counted(); next?.querySelector('button').focus() }, { cls: 'round', size: 12 })), cols.map(cell))
      tr.row = r
      return tr
    }
    const body = h('tbody', {}, o.rows.map(line))
    const lineOf = (n) => [...body.children].find((tr) => tr.row === o.rows[n])
    const codes = Goods.once(async () => {
      const empty = o.rows.filter((r) => !r.barcode.trim()), rows = empty.length ? empty : o.rows
      try {
        const { codes } = await call('item.codes', { kind: 'barcode', n: rows.length })
        rows.forEach((r, n) => { r.barcode = codes[n] ?? r.barcode })
        for (const tr of body.children) { tr.querySelector('[data-f="barcode"] input').value = tr.row.barcode; Goods.fault(tr, 'barcode', null) }
      } catch (e) { sayError(e) }
    })
    const show = (bad) => {
      bad.forEach(([n, errors]) => { const tr = lineOf(n); if (tr) for (const [key, e] of Object.entries(errors)) if (!Goods.fault(tr, key, e)) say(t(e), { error: true }) })
      const first = body.querySelector('[aria-invalid="true"]')
      first?.focus()
      first?.scrollIntoView({ block: 'center', inline: 'nearest' })
    }
    const submit = Goods.once(async () => {
      body.querySelectorAll('.err:not([hidden])').forEach((e) => Goods.fault(e.closest('tr'), e.parentElement.dataset.f, null))
      const bad = o.rows.map((r, n) => [n, check(r)]).filter(([, e]) => Object.keys(e).length)
      if (bad.length) return show(bad)
      busySaving = true
      add.disabled = true
      try {
        const num = (x, digits) => (x.trim() ? parseNum(x, { digits }) : 0)
        const r = await call('items.add_many', { items: o.rows.map((r) => ({ name: r.name.trim(), sku: '', barcode: r.barcode.trim(), photo: '', buy: num(r.buy, 3), sell: num(r.sell, 3), safety: null, initial: num(r.initial, 4), dup_ok: true,
          values: Object.fromEntries(attrsHere().map((a) => [a.id, Goods.readValue(a, r.values[a.id]).value]).filter(([, x]) => x !== '')) })) })
        if (r.errors) return show(r.errors.map((e) => [e.row, { [e.field]: e.key }]))
        o = fresh()
        await load({ quiet: true })
        await choose({ title: t('options.done', { n: r.n }), mark: 'check', answers: [{ text: t('act.ok'), value: true, cls: 'main' }] })
        go('items', {}, { force: true })
      } catch (e) { sayError(e) } finally { busySaving = false; if (o.rows.length) add.disabled = false }
    })
    counted()
    refill(root, crumb(), heading(t('options.title')), h('p', { class: 'sub goods-lead' }, t('options.check')),
      h('div', { class: 'scroll goods-options' }, h('table', {}, h('thead', {}, h('tr', {}, h('th'), cols.map(([key, label, w]) => h('th', { style: `min-width:${w}px` }, label, key === 'name' && h('span', { class: 'c-low' }, ' *'), key === 'barcode' && btn(t('item.make_code'), codes, { cls: 'small', id: 'opt-codes' }))))), body)),
      h('div', { class: 'finish' }, btn(t('act.previous'), () => { o.step = 1; redraw() }), add))
  }
  const redraw = () => { const root = byId('page').firstElementChild; refill(root); PAGES.options.draw(root); byId('page').scrollTop = 0 }
  PAGES.options = {
    draw: (root) => (o.step === 1 ? firstStep : secondStep)(root),
    refresh() {},
    typed: () => busySaving || dirty(),
    async guard() {
      if (busySaving) return false
      if (dirty() && !await Goods.askLeave()) return false
      o = fresh()
    },
  }
})()
