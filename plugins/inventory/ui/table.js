// Every item in one table: sorting, columns, and changes to many items at once.
/** A head cell that sorts. `state`: { key, down }. */
Goods.sortCell = (key, label, state, onsort, cls = '') => h('th', { class: cls, 'aria-sort': state.key === key ? (state.down ? 'descending' : 'ascending') : 'none' },
  h('button', { type: 'button', id: `sort-${key}`, onclick: () => { Object.assign(state, state.key === key ? { down: !state.down } : { key, down: false }); onsort() } }, label, h('span', { class: `ico goods-dir${state.key === key ? '' : ' off'}` }, svg(state.key === key && state.down ? 'down' : 'up', 13, 2))))

;(() => {
  const T = { find: '', sort: { key: 'name', down: false }, page: 0, picked: new Set(), last: null }
  const PER = [30, 50, 100]
  const NUMBERS = ['stock', 'safety', 'buy', 'sell']
  const columns = () => [...['sku', 'barcode', 'stock', 'safety', 'buy', 'sell'].map((key) => ({ key, name: t(`field.${key}`) })), ...S.attrs.map((attr) => ({ key: `attr:${attr.id}`, name: attr.name, attr })), { key: 'created', name: t('field.created') }]
  // Hidden columns are kept as "-key", so an attribute made later shows by itself.
  const hidden = () => new Set((S.ui.columns ?? []).filter((k) => k.startsWith('-')).map((k) => k.slice(1)))
  const shownColumns = () => { const off = hidden(); return columns().filter((c) => !off.has(c.key)) }
  const perPage = () => (PER.includes(S.ui.per_page) ? S.ui.per_page : PER[0])
  const isNumber = (c) => NUMBERS.includes(c.key) || c.attr?.kind === 'number'
  function worth(item, c) {
    if (c.key === 'name') return item.name
    if (c.key === 'created') return item.created_at
    if (!c.attr) return item[c.key] ?? ''
    const v = item.values[c.attr.id]
    return v == null || v === '' ? '' : c.attr.kind === 'number' ? Number(v) : textOf(c.attr, v)
  }
  /** The items found, in the order of the table. Items without the value come last either way. */
  function rowsNow() {
    const c = shownColumns().find((x) => x.key === T.sort.key) ?? { key: 'name' }
    const way = T.sort.down ? -1 : 1
    return S.items.filter((i) => matches(i, T.find)).sort((a, b) => {
      const x = worth(a, c), y = worth(b, c)
      return (x === '') - (y === '') || way * (typeof x === 'number' ? x - y : x.localeCompare(y, lang, { numeric: true })) || a.id - b.id
    })
  }

  let box = null, bar = null
  function cellOf(item, c) {
    if (c.key === 'stock') return h('td', { class: 'num goods-stay' }, stockOf(item.stock), item.status === 'low' && h('span', { class: 'dot', role: 'img', 'aria-label': t('status.low'), title: t('status.low') }))
    const v = worth(item, c)
    if (c.attr?.kind === 'file' && v) { const f = item.values[c.attr.id]; return h('td', {}, h('button', { class: 'link cut', type: 'button', title: f.name, onclick: () => keepFile(() => call('file.save', { id: f.id })) }, f.name)) }
    const text = v === '' ? '-' : c.key === 'created' ? ymd(v) : isNumber(c) ? amount(v) : v
    return h('td', { class: isNumber(c) || c.key === 'created' ? 'num' : '' }, h('span', { class: `cut${v === '' ? ' sub' : ''}`, title: text }, text))
  }
  function pick(e, item, rows) {
    const on = e.target.checked
    const from = e.shiftKey && T.last != null ? rows.findIndex((i) => i.id === T.last) : -1
    const to = rows.indexOf(item)
    for (const i of from < 0 ? [item] : rows.slice(Math.min(from, to), Math.max(from, to) + 1)) on ? T.picked.add(i.id) : T.picked.delete(i.id)
    T.last = item.id
    fill()
  }
  function fill() {
    if (!box?.isConnected) return
    for (const id of T.picked) if (!itemOf(id)) T.picked.delete(id)
    const cols = shownColumns(), rows = rowsNow(), per = perPage()
    T.page = Math.max(0, Math.min(T.page, Math.ceil(rows.length / per) - 1))
    const start = T.page * per, here = rows.slice(start, start + per)
    const picked = here.filter((i) => T.picked.has(i.id)).length
    const resort = () => { T.page = 0; T.last = null; fill() }
    const turn = (n) => { T.page += n; fill(); box.querySelector('.scroll').scrollTop = 0 }
    Goods.keep(box, () => refill(box, rows.length ? h('div', { id: 'table-scroll', class: `scroll goods-table${T.picked.size ? ' picked' : ''}` }, h('table', {},
      h('thead', {}, h('tr', {}, h('th', { class: 'pin goods-tick' }, partly(h('input', { type: 'checkbox', id: 'pick-page', 'aria-label': t('table.select_page'), checked: here.length > 0 && picked === here.length, onchange: (e) => { for (const i of here) e.target.checked ? T.picked.add(i.id) : T.picked.delete(i.id); fill() } }), picked > 0 && picked < here.length)),
        Goods.sortCell('name', t('field.name'), T.sort, resort, 'pin goods-name'), cols.map((c) => Goods.sortCell(c.key, c.name, T.sort, resort, `${isNumber(c) || c.key === 'created' ? 'num' : ''}${c.key === 'stock' ? ' goods-stay' : ''}`)))),
      h('tbody', {}, here.map((i) => h('tr', { class: T.picked.has(i.id) ? 'on' : '', 'data-id': i.id }, h('td', { class: 'pin goods-tick' }, h('input', { type: 'checkbox', 'data-check': i.id, checked: T.picked.has(i.id), 'aria-label': t('table.select', { name: i.name }), onclick: (e) => pick(e, i, rows) })),
        h('td', { class: 'pin goods-name' }, h('span', { class: 'goods-who' }, photo(i, 36), h('button', { class: 'goods-open cut', type: 'button', 'data-edit': i.id, title: i.name, onclick: () => Goods.itemWindow({ id: i.id }) }, i.name))), cols.map((c) => cellOf(i, c)))))))
      : emptyView(null, T.find.trim() ? t('find.none_for', { text: T.find.trim() }) : t('pick.no_items'), T.find.trim() ? [btn(t('find.clear'), () => { T.find = ''; again(); byId('find').focus() })] : [btn(t('item.add'), () => openItemForm(), { icon: 'plus', cls: 'main' }), btn(t('act.import'), () => go('import', { target: 'items' }), { icon: 'sheet' })], { art: !S.items.length }),
      rows.length > 0 && h('div', { class: 'goods-pager' }, h('label', {}, h('span', { class: 'sub' }, t('table.per_page')), select(String(per), PER.map((n) => [String(n), amount(n)]), (n) => { S.ui.per_page = Number(n); call('ui.save', { key: 'per_page', value: Number(n) }).catch(sayError); T.page = 0; fill() }, { id: 'per-page' })),
        h('span', { class: 'gap' }), h('span', { class: 'num sub' }, t('table.range', { from: start + 1, to: start + here.length, n: rows.length })),
        icoBtn('left', t('table.previous'), () => turn(-1), { disabled: !T.page, id: 'page-previous' }), icoBtn('right', t('table.next'), () => turn(1), { disabled: start + per >= rows.length, id: 'page-next' }))))
    drawBar()
  }
  /** Stays as it is while the number of picked items does, so an open menu keeps its place. */
  function drawBar() {
    const n = T.picked.size
    if (bar.dataset.n === String(n)) return
    bar.dataset.n = n
    Goods.keep(bar, () => refill(bar, n > 0 && h('div', { class: 'floatbar goods-bar', role: 'toolbar', 'aria-label': t('table.picked', { n }) }, h('b', {}, t('table.picked', { n })),
      btn([t('table.edit'), svg('down', 13)], (e) => bulkMenu(e.currentTarget), { icon: 'edit', id: 'bulk-edit', 'aria-haspopup': 'menu' }), btn(t('table.fill'), openFill, { icon: 'spark', id: 'fill' }),
      btn(t('act.excel'), () => excel([...T.picked]), { icon: 'download', id: 'bulk-excel' }), btn(t('act.delete'), Goods.once(removePicked), { icon: 'trash', id: 'bulk-delete' }), icoBtn('x', t('table.unpick'), () => { T.picked.clear(); T.last = null; fill() }))))
  }
  const again = () => { const root = byId('page').firstElementChild; refill(root); PAGES.table.draw(root) }
  const excel = (ids) => keepFile(() => call('export', { what: 'items', ids, columns: ['name', ...shownColumns().map((c) => c.key)] }))
  async function removePicked() {
    const ids = [...T.picked]
    await Goods.remove(ids, ids.length === 1 ? t('item.delete_title', { name: itemOf(ids[0]).name }) : t('item.delete_many', { n: ids.length }))
  }
  function columnMenu(e) {
    const anchor = e.currentTarget
    if (popped?.anchor === anchor) return closePop()
    const box = h('div', { class: 'menu', onkeydown: (e) => arrows(e, box) }, h('label', {}, h('input', { type: 'checkbox', checked: true, disabled: true }), t('field.name')),
      columns().map((c) => h('label', {}, h('input', { type: 'checkbox', checked: !hidden().has(c.key), 'data-column': c.key, onchange: (e) => {
        const off = hidden()
        e.target.checked ? off.delete(c.key) : off.add(c.key)
        S.ui.columns = columns().filter((x) => off.has(x.key)).map((x) => `-${x.key}`)
        call('ui.save', { key: 'columns', value: S.ui.columns }).catch(sayError)
        fill()
      } }), h('span', { class: 'cut' }, c.name))))
    pop(anchor, box, { right: true })
    box.querySelector('input:not(:disabled)').focus({ preventScroll: true })
  }
  PAGES.table = {
    fixed: true,
    draw(root) {
      box = h('div', { class: 'goods-tablebox' })
      bar = h('div', {})
      refill(root, h('p', { class: 'crumb' }, t('nav.data')), heading(t('nav.table'), Goods.addButton(() => openItemForm()), btn('', (e) => menu(e.currentTarget, [
        { text: t('import.title_update'), icon: 'sheet', run: () => go('import', { target: 'update' }) }, '-', { text: t('item.trash'), icon: 'trash', run: () => openTrash() },
      ], { right: true }), { icon: 'more', cls: 'square', id: 'table-more', 'aria-label': t('act.more'), 'aria-haspopup': 'menu' })),
        h('div', { class: 'tools' }, finder({ value: T.find, oninput: (text) => { T.find = text; T.page = 0; T.last = null; fill() } }), h('span', { class: 'gap' }), btn(t('act.excel'), () => excel(rowsNow().map((i) => i.id)), { icon: 'download', disabled: !S.items.length, id: 'table-excel' }), btn(t('table.columns'), columnMenu, { icon: 'columns', id: 'columns', 'aria-haspopup': 'menu' })), box, bar)
      fill()
    },
    refresh() { fill(); byId('table-excel').disabled = !S.items.length },
  }

  // ---------- the same value for many ----------
  function bulkMenu(anchor) {
    const field = (key, name) => ({ text: t('table.bulk_field', { name }), run: () => openBulk(key, name) })
    menu(anchor, [field('name', t('field.name')), field('photo', t('field.photo')), { text: t('table.barcode_missing'), run: () => bulk([...T.picked], 'barcode_missing') },
      field('buy', t('field.buy')), field('sell', t('field.sell')), field('safety', t('field.safety')), S.attrs.length > 0 && '-', ...S.attrs.map((a) => field(`attr:${a.id}`, a.name))])
  }
  /** True when it is saved. What is wrong with the value goes to `node`. */
  async function bulk(ids, field, value, node) {
    try {
      const r = await call('items.bulk_set', { ids, field, ...(value !== undefined && { value }) })
      if (r.errors) { Goods.faults(node, r.errors); return false }
      await load()
      say(t('table.bulk_done', { n: r.n }))
      return true
    } catch (e) { sayError(e); return false }
  }
  function openBulk(key, name) {
    const ids = [...T.picked], attr = key.startsWith('attr:') ? attrOf(Number(key.slice(5))) : null
    let typed = key === 'photo' || attr?.kind === 'file' ? null : ''
    const set = (v) => { typed = v; Goods.fault(node, 'value', null) }
    const control = key === 'photo' ? Goods.photoInput('', () => '', set) : attr ? Goods.valueInput(attr, '', set, { id: 'bulk-value' }) : h('input', { id: 'bulk-value', autocomplete: 'off', inputmode: key === 'name' ? null : 'decimal', placeholder: key === 'safety' ? t('item.safety_hint') : key === 'name' ? null : '0', oninput: (e) => set(e.target.value) })
    const node = h('div', { class: 'gform', onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && !e.defaultPrevented && e.target.tagName === 'INPUT') { e.preventDefault(); submit() } } }, h('p', { class: 'sub' }, t('table.bulk_body')), Goods.field('value', name, control, { id: 'bulk-value' }))
    const submit = Goods.once(async () => {
      closePop()
      await Promise.allSettled([...Goods.uploads])
      let value = typed ?? '', error = null
      if (attr) ({ value, error } = Goods.readValue(attr, typed))
      else if (key === 'name') { value = value.trim(); error = !value ? 'bad.name_empty' : value.length > 255 ? 'bad.name_long' : null } else if (key === 'safety') { value = value.trim() ? parseNum(value) : null; error = value == null && typed.trim() ? numFault(typed, 'bad.safety') : null } else if (key !== 'photo') { value = value.trim() ? parseNum(value, { digits: 3 }) : 0; error = value == null ? numFault(typed, 'bad.price') : null }
      if (error) return Goods.faults(node, { value: error })
      if (await bulk(ids, key, value, node)) d.close()
    })
    const d = dialog({ title: t('table.bulk_title', { n: ids.length }), body: [node], keep: () => !typed || Goods.askLeave(), foot: [btn(t('act.cancel'), () => d.leave()), btn(t('act.save'), submit, { cls: 'main', id: 'bulk-save' })] })
  }

  // ---------- empty attributes ----------
  function openFill() {
    const ids = [...T.picked]
    if (ids.length > 100) return say(t('fill.too_many'), { error: true })
    const cells = []
    const lines = ids.map(itemOf).filter(Boolean).sort(byName).map((item) => {
      const empty = S.attrs.filter((a) => a.kind === 'text' && !item.values[a.id])
      return empty.length > 0 && h('div', { class: 'goods-fill' }, h('div', { class: 'goods-who' }, thing(item, 36)), h('div', { class: 'goods-cells' }, empty.map((attr) => {
        const cell = { id: item.id, attr: attr.id, value: '', mine: false }
        const input = Goods.valueInput(attr, '', (v) => { cell.value = v; cell.mine = true; input.classList.remove('suggest'); counted() }, { label: `${item.name}, ${attr.name}` })
        input.maxLength = 255
        cells.push(Object.assign(cell, { input }))
        return h('label', {}, h('span', { class: 'sub cut' }, attr.name), input)
      })))
    }).filter(Boolean)
    if (!cells.length) return say(t('fill.none'))
    let open = true, asking = null
    const note = h('div', { 'aria-live': 'polite' })
    const apply = btn('', () => submit(), { cls: 'main', id: 'fill-apply' })
    const counted = () => { const n = cells.filter((c) => c.value.trim()).length; apply.textContent = t('fill.apply', { n }); apply.disabled = !n }
    /** Cells a person touched keep what the person wrote. */
    const take = (rows) => {
      for (const c of cells) {
        if (c.mine) continue
        c.value = rows.find((r) => r.id === c.id && r.attr === c.attr)?.value ?? ''
        c.input.value = c.value
        c.input.classList.toggle('suggest', !!c.value)
      }
      counted()
    }
    const lead = () => refill(note, h('p', { class: 'note' }, t('fill.lead')))
    const byRules = () => refill(note, h('p', { class: 'note soon' }, svg('info', 17), t('fill.by_rules')))
    async function ask() {
      const mine = asking = {}
      const timer = setTimeout(() => { if (asking === mine) { asking = null; byRules() } }, 60000)
      refill(note, h('p', { class: 'note' }, spin(), h('span', {}, t('fill.asking')), h('span', { class: 'gap' }), link(t('act.stop'), () => { asking = null; lead() })))
      const quick = call('fill.suggest', { ids, ai: false }).then((r) => { if (open && !mine.done) take(r.rows) }).catch(console.error)
      try {
        const r = await call('fill.suggest', { ids, ai: true })
        if (!open || asking !== mine) return
        mine.done = true
        take(r.rows)
        r.by === 'model' ? lead() : byRules()
      } catch (e) { console.error(e); await quick; if (open && asking === mine) byRules() } finally { clearTimeout(timer); if (asking === mine) asking = null }
    }
    const submit = Goods.once(async () => {
      try {
        asking = null
        const { n } = await call('fill.apply', { rows: cells.filter((c) => c.value.trim()).map((c) => ({ id: c.id, attr: c.attr, value: c.value.trim() })) })
        d.close()
        await load()
        say(t('fill.done', { n }))
      } catch (e) { sayError(e); lead() }
    })
    const d = dialog({ title: t('fill.title'), cls: 'big2', body: [note, lines], onclose: () => { open = false; asking = null }, keep: () => !cells.some((c) => c.mine) || Goods.askLeave(), foot: [btn(t('act.cancel'), () => d.leave()), apply] })
    // A field that has the focus opens its words over the table before anything is asked.
    closePop()
    d.box.focus({ preventScroll: true })
    counted()
    ask()
  }
})()
