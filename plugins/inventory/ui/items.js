// The item list with its columns of groups, and the page of one item.
/** What the item pages share with each other. */
const Goods = {
  /** Where the list was left. Each column: by (null, name, barcode, buy, sell, attr:<id>), sort, pick (the group that is open). */
  list: { find: '', have: false, cols: [], picked: undefined },
  narrow: () => innerWidth < 720,
  /** Redraws inside `root` and gives back the scroll places and the focus. */
  keep(root, work) {
    const at = document.activeElement
    const key = root.contains(at) && (at.id ? `#${CSS.escape(at.id)}` : ['data-item', 'data-group', 'data-check', 'data-edit', 'data-move', 'data-partner'].filter((k) => at.hasAttribute(k)).map((k) => `[${k}="${CSS.escape(at.getAttribute(k))}"]`)[0])
    const boxes = () => [...root.querySelectorAll('.list, .scroll, .peek, .moves')]
    const were = boxes().map((x) => [x.scrollTop, x.scrollLeft])
    work()
    boxes().forEach((x, i) => { if (were[i]) [x.scrollTop, x.scrollLeft] = were[i] })
    if (key && !root.contains(document.activeElement)) root.querySelector(key)?.focus({ preventScroll: true })
  },
  /** A second press while the first is still at work does nothing. */
  once(work) {
    let on = false
    return async (...args) => {
      if (on) return
      on = true
      try { return await work(...args) } finally { on = false }
    }
  },
  /** Adds rows as the end comes into sight. `mark.shown` remembers how many there are. */
  grow(box, list, row, mark, step = 100) {
    let n = 0
    const end = h('i', { class: 'more-rows' })
    const add = (to) => { end.before(...list.slice(n, to).map(row)); n = Math.min(to, list.length); mark.shown = n; if (n >= list.length) { eye.disconnect(); end.remove() } }
    const eye = new IntersectionObserver((seen) => { if (seen.some((s) => s.isIntersecting)) { add(n + step); if (n < list.length) { eye.unobserve(end); eye.observe(end) } } }, { rootMargin: '400px' })
    box.append(end)
    eye.observe(end)
    add(Math.max(step, mark.shown ?? 0))
  },
  day: (at) => (new Date(at).getFullYear() === new Date().getFullYear() ? ymd(at).slice(5) : ymd(at)),
  moveName: (m) => t(m.initial ? 'item.initial' : `kind.${m.kind}`),
  three: (item) => h('div', { class: 'three goods-three' }, KINDS.map((k) => btn(h('span', { class: 'cut' }, t(`kind.${k}`)), () => go('sheet', { kind: k, items: [item.id] }), { icon: k, id: `item-${k}`, title: t(`kind.${k}`) }))),
  /** The button that adds an item, with the other ways to add under the arrow. */
  addButton: (onadd) => h('span', { class: 'split' }, btn(t('item.add'), onadd, { icon: 'plus', cls: 'main', id: 'add-item' }),
    btn('', (e) => menu(e.currentTarget, [
      { text: t('item.add_options'), icon: 'list', run: () => go('options') },
      { text: t('act.import'), icon: 'sheet', run: () => go('import', { target: 'items' }) },
    ], { right: true }), { icon: 'down', cls: 'main', id: 'add-more', 'aria-label': t('act.more'), 'aria-haspopup': 'menu' })),
  async remove(ids, title) {
    if (!await confirmAsk(title, t('item.delete_body'), t('act.delete'), true)) return false
    const out = await run(() => call('items.delete', { ids }))
    if (!out) return false
    say(t('item.deleted', { n: out.n }), { act: [t('act.undo'), () => Goods.restore(ids)], ms: 7000 })
    return true
  },
  async restore(ids) {
    const out = await run(() => call('items.restore', { ids }))
    if (!out) return false
    say(out.renamed?.length ? t('item.renamed', { names: out.renamed.map((r) => `${r.name} ${r.sku}`).join(', ') }) : t('item.restored', { n: out.n }), { ms: 6000 })
    return true
  },
}

;(() => {
  const L = Goods.list
  const SORTS = ['name_up', 'name_down', 'qty_up', 'qty_down']
  const DEEP = 3
  const freshCol = () => ({ by: null, sort: 'name_up', pick: null })

  // ---------- groups ----------
  const ways = () => ['name', 'barcode', 'buy', 'sell', ...S.attrs.filter((a) => a.kind !== 'file').map((a) => `attr:${a.id}`)]
  const attrIn = (by) => (by?.startsWith('attr:') ? attrOf(Number(by.slice(5))) : null)
  const wayName = (by) => attrIn(by)?.name ?? t(`field.${by}`)
  const isNumber = (by) => by === 'buy' || by === 'sell' || attrIn(by)?.kind === 'number'
  const keyIn = (item, by) => String((by.startsWith('attr:') ? item.values[by.slice(5)] : item[by]) ?? '')
  const keyName = (key, by) => (key === '' ? '-' : isNumber(by) ? amount(Number(key)) : key)
  function groupsOf(items, { by, sort }) {
    const all = new Map()
    for (const i of items) { const k = keyIn(i, by); if (!all.has(k)) all.set(k, []); all.get(k).push(i) }
    const list = [...all].map(([key, of]) => ({ key, of: [...of].sort(byName), first: Math.min(...of.map((i) => i.id)), stock: sum(of.map((i) => i.stock)) }))
    const way = sort.endsWith('down') ? -1 : 1
    const names = (a, b) => (isNumber(by) ? Number(a.key) - Number(b.key) : a.key.localeCompare(b.key, lang, { numeric: true }))
    return list.sort((a, b) => (sort.startsWith('qty') ? way * (a.stock - b.stock) : (a.key === '') - (b.key === '') || way * names(a, b)) || a.first - b.first)
  }
  const sortItems = (items, sort) => {
    const way = sort.endsWith('down') ? -1 : 1
    return [...items].sort((a, b) => way * (sort.startsWith('qty') ? a.stock - b.stock : a.name.localeCompare(b.name, lang, { numeric: true })) || a.id - b.id)
  }

  // ---------- the list ----------
  const shownItems = () => S.items.filter((i) => (!L.have || i.stock > 0) && matches(i, L.find))
  function choose(id) {
    L.picked = id
    if (Goods.narrow()) return go('item', { id })
    fill()
    colsBox.lastElementChild.scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }
  const itemRow = (i) => h('button', { class: `r${i.id === L.picked ? ' on' : ''}`, type: 'button', 'data-item': i.id, 'data-id': i.id, 'aria-current': i.id === L.picked ? 'true' : null, onclick: () => choose(i.id) },
    thing(i), i.status === 'low' && h('span', { class: 'dot', title: t('status.low'), role: 'img', 'aria-label': t('status.low') }), stockOf(i.stock))
  const groupRow = (g, n, col, at) => h('button', { class: `g${g.key === col.pick ? ' on' : ''}`, type: 'button', 'data-group': at ? `${at}-${n}` : n, 'data-id': `${col.by}=${g.key}`, 'aria-expanded': String(g.key === col.pick), onclick: () => { col.pick = g.key; L.cols.slice(at + 1).forEach((c) => { c.pick = null; c.shown = 0 }); fill(true) } },
    h('span', { class: 'cut', title: keyName(g.key, col.by) }, keyName(g.key, col.by)), h('span', { class: 'stack' }, g.of.slice(0, 3).map((i) => photo(i, 40))),
    h('span', { class: 'fact' }, h('b', {}, amount(g.of.length)), h('span', { class: 'sub' }, t('list.items_label'))), h('span', { class: 'fact' }, h('b', {}, amount(g.stock).replace('-', '−')), h('span', { class: 'sub' }, t('list.stock_label'))), svg('right', 16))
  function column(items, col, at) {
    const used = L.cols.slice(0, at).map((c) => c.by)
    const regroup = (by) => { L.cols.length = at + 1; Object.assign(col, { by, pick: null, shown: 0 }); fill() }
    const pickWay = (e) => menu(e.currentTarget, [{ text: t('list.group_none'), on: !col.by, run: () => regroup(null) }, '-', ...ways().filter((w) => !used.includes(w)).map((w) => ({ text: wayName(w), on: col.by === w, run: () => regroup(w) }))])
    const pickSort = (e) => menu(e.currentTarget, SORTS.map((s) => ({ text: t(`list.sort_${s}`), on: col.sort === s, run: () => { col.sort = s; fill() } })), { right: true })
    const groups = col.by && groupsOf(items, col)
    const tail = at ? `-${at}` : ''
    const list = h('div', { class: 'list', id: `list${tail}` })
    const node = h('div', { class: `col${at === 0 && !col.by ? ' wide' : ''}`, onkeydown: (e) => walk(e, list) },
      h('header', {}, at > 0 && icoBtn('left', t('act.back'), () => { L.cols[at - 1].pick = null; fill() }, { cls: 'goods-back', id: `back${tail}` }),
        at < DEEP ? btn([h('span', { class: 'cut' }, col.by ? t('list.group_by', { name: wayName(col.by) }) : t('list.group')), svg('down', 14)], pickWay, { cls: 'text', id: `group-by${tail}`, 'aria-haspopup': 'menu' }) : h('span', { class: 'goods-plain' }, t('list.items_label')),
        h('span', { class: 'gap' }), icoBtn('sort', `${t('list.sort')}: ${t(`list.sort_${col.sort}`)}`, pickSort, { id: `sort${tail}`, 'aria-haspopup': 'menu' })),
      h('div', { class: 'sum' }, h('span', {}, groups ? t('list.groups', { n: groups.length }) : t('list.items', { n: items.length })), h('span', {}, t('list.total', { n: amount(sum(items.map((i) => i.stock))) }))), list)
    if (!items.length) list.append(emptyView(null, L.find.trim() ? t('find.none_for', { text: L.find.trim() }) : t('find.none'), [btn(t('find.clear'), () => { L.find = ''; L.have = false; redraw(); byId('find')?.focus() })], { art: false }))
    else if (groups) Goods.grow(list, groups, (g) => groupRow(g, groups.indexOf(g), col, at), col)
    else Goods.grow(list, sortItems(items, col.sort), itemRow, col)
    return node
  }
  /** Up and down go through the rows, left and right through the columns. */
  function walk(e, list) {
    if (e.target.closest('header') || !e.target.closest('.list')) return
    if (arrows(e, list)) return
    const step = { ArrowRight: 'nextElementSibling', ArrowLeft: 'previousElementSibling' }[e.key]
    const to = step && list.parentElement[step]
    if (to?.classList.contains('col')) { e.preventDefault(); (to.querySelector('.on') ?? to.querySelector('.list button'))?.focus() }
  }

  // ---------- the item that is chosen ----------
  const known = new Map()
  /** The records of an item are asked for again only when something was saved since. */
  function recent(id) {
    const had = known.get(id)
    if (had?.rev === S.rev) return had.got
    const got = call('item.get', { id }).then((r) => r.moves)
    known.set(id, { rev: S.rev, got })
    got.catch(() => known.delete(id))
    return got
  }
  function gauge(item) {
    if (item.safety == null) return h('p', { class: 'sub goods-safety' }, t('item.safety_none'))
    const most = Math.max(item.safety * 2, item.stock * 1.1)
    const part = (n) => `${Math.max(0, Math.min(100, (n / most) * 100))}%`
    return [item.safety > 0 && h('div', { class: 'bar', 'aria-hidden': 'true' }, h('i', { class: item.status, style: `width:${part(item.stock)}` }), h('b', { style: `left:${part(item.safety)}` })),
      h('p', { class: 'sub goods-safety' }, t('item.safety_is', { n: amount(item.safety) }))]
  }
  function peekView(item) {
    if (!item) return h('div', { class: 'peek' }, h('div', { class: 'empty' }, h('p', {}, t('list.nothing'))))
    const moves = h('div')
    recent(item.id).then((all) => refill(moves, all.length ? all.slice(0, 3).map((m) => h('button', { class: 'mv', type: 'button', 'data-id': m.tx, onclick: () => go('history', { tx: m.tx }) }, kindIcon(m.kind),
      h('span', { class: 'who' }, h('span', { class: `cut${m.partner?.gone ? ' gone' : ''}` }, m.partner?.name ?? Goods.moveName(m)), h('span', { class: 'sub' }, m.partner ? `${Goods.moveName(m)} · ${Goods.day(m.at)}` : Goods.day(m.at))), h('b', { class: `num c-${m.kind}` }, signed(m.delta)))) : h('p', { class: 'sub goods-none' }, t('item.no_moves')))).catch((e) => refill(moves, h('p', { class: 'err goods-none' }, errorText(e))))
    return h('div', { class: 'peek', id: 'peek' }, h('div', { class: 'who2' }, photo(item, 72), h('div', { class: 'who' }, h('h2', {}, item.name), item.line && h('span', { class: 'sub' }, item.line)), icoBtn('right', t('act.detail'), () => go('item', { id: item.id }), { id: 'open-item' })),
      h('div', { class: 'goods-now' }, h('span', { class: `big${item.stock < 0 ? ' minus' : ''}` }, amount(item.stock).replace('-', '−')), statusPill(item)), gauge(item), Goods.three(item), h('p', { class: 'sub goods-recent' }, t('item.recent')), moves)
  }

  let colsBox = null
  /** Draws the columns again. `end`: show the column that was just opened. */
  function fill(end = false) {
    if (!colsBox?.isConnected) return
    if (!L.cols.length) L.cols.push(freshCol())
    if (L.picked && !itemOf(L.picked)) L.picked = null
    if (L.picked === undefined) L.picked = S.items.filter((i) => i.status === 'low').sort((a, b) => minus(a.stock, a.safety) - minus(b.stock, b.safety) || byName(a, b))[0]?.id
    const views = []
    let items = shownItems()
    for (let at = 0; ; at++) {
      const col = L.cols[at] ??= freshCol()
      if (col.by && !ways().includes(col.by)) { L.cols.length = at + 1; Object.assign(col, { by: null, pick: null }) }
      views.push(column(items, col, at))
      const inside = col.by && col.pick != null ? items.filter((i) => keyIn(i, col.by) === col.pick) : []
      if (!inside.length) break
      items = inside
    }
    views.at(-1).classList.add('last')
    const left = colsBox.scrollLeft
    Goods.keep(colsBox, () => refill(colsBox, views, peekView(itemOf(L.picked))))
    colsBox.scrollLeft = left
    if (end) views.at(-1).scrollIntoView({ block: 'nearest', inline: 'nearest' })
  }
  const redraw = () => { const root = byId('page').firstElementChild; refill(root); PAGES.items.draw(root) }
  PAGES.items = {
    fixed: true,
    draw(root) {
      colsBox = null
      if (!S.items.length) {
        L.picked = undefined
        return refill(root, heading(t('nav.items')), emptyView(t('list.empty_title'), t('list.empty_body'), [
          btn(t('item.add'), () => go('item-form'), { icon: 'plus', cls: 'main', id: 'add-item' }), btn(t('act.import'), () => go('import', { target: 'items' }), { icon: 'sheet' }), btn(t('sample.load'), Goods.once(loadSample), { cls: 'text pri', id: 'load-sample' })]))
      }
      colsBox = h('div', { class: 'cols' })
      const find = finder({ value: L.find, oninput: (text) => { L.find = text; L.cols.forEach((c) => { c.shown = 0 }); fill() } })
      find.addEventListener('keydown', (e) => { if (e.key === 'ArrowDown' && !e.isComposing) { e.preventDefault(); colsBox.querySelector('.list button')?.focus() } })
      refill(root, heading(t('nav.items'), Goods.addButton(() => go('item-form')), btn(t('nav.data'), () => go('table'), { icon: 'data', id: 'data-page' })),
        h('div', { class: 'goods-stock' }, ['in', 'out'].map((k) => btn(t(`kind.${k}`), () => openNav(k), { icon: k, cls: k, id: `quick-${k}` }))),
        h('div', { class: 'tools' }, find, checkbox(t('find.in_stock'), L.have, (on) => { L.have = on; fill() }, { id: 'in-stock' })), colsBox)
      fill()
    },
    refresh(root) {
      if (!colsBox || !S.items.length) { refill(root); this.draw(root) } else fill()
    },
  }

  // ---------- the page of one item ----------
  function standing(item) {
    if (item.safety == null) return h('span', { class: 'sub' }, t('item.safety_none'))
    const gap = minus(item.stock, item.safety)
    return h('span', { class: `pill goods-long ${item.status}` }, gap === 0 ? t('item.equal', { safety: amount(item.safety) }) : t(gap < 0 ? 'item.below' : 'item.above', { safety: amount(item.safety), n: amount(Math.abs(gap)) }))
  }
  const facts = (list) => list.length > 0 && h('dl', { class: 'facts' }, list.map(([name, value]) => h('div', {}, h('dt', {}, name), h('dd', {}, value === '' || value == null ? '-' : value))))
  const valueView = (attr, value) => (attr.kind === 'file' && value ? link(value.name, () => keepFile(() => call('file.save', { id: value.id })), { 'data-id': `file-${attr.id}` }) : textOf(attr, value))
  function itemView(root, item, moves, more) {
    const off = !!item.deleted_at
    const card = h('aside', { class: 'card' }, h('div', { class: 'goods-card' }, h('p', { class: 'sub' }, t('field.stock')), h('p', { class: `big${item.stock < 0 ? ' minus' : ''}` }, amount(item.stock).replace('-', '−')), h('p', { class: 'goods-standing' }, standing(item)), !off && Goods.three(item)),
      h('div', { class: 'moves', id: 'moves' }, moves == null ? h('p', { class: 'goods-wait' }, spin()) : !moves.length ? h('p', { class: 'sub goods-wait' }, t('item.no_moves')) : [moves.map((m) => h('button', { class: 'mv', type: 'button', 'data-move': m.tx, 'data-id': m.tx, onclick: () => go('history', { tx: m.tx }) }, kindIcon(m.kind),
        h('span', { class: 'who' }, h('span', { class: 'cut' }, Goods.moveName(m)), h('span', { class: 'sub cut' }, Goods.day(m.at), m.partner && [' · ', h('span', { class: m.partner.gone ? 'gone' : '' }, m.partner.name)])), h('span', { class: 'r2 num' }, h('b', { class: `c-${m.kind}` }, signed(m.delta)), h('span', { class: 'sub goods-after' }, amount(m.after).replace('-', '−'))))),
        more && h('button', { class: 'mv goods-all', type: 'button', id: 'all-moves', onclick: () => go('history', { item: item.id }) }, t('item.all_moves'))]))
    const acts = off ? [h('span', { class: 'pill low' }, t('item.deleted_at', { at: ymd(item.deleted_at) })), btn(t('act.restore'), Goods.once(() => Goods.restore([item.id])), { icon: 'undo', id: 'restore-item' })]
      : [btn(t('act.edit'), () => go('item-form', { id: item.id }), { icon: 'edit', id: 'edit-item' })]
    refill(root, h('button', { class: 'link crumb goods-crumb', type: 'button', id: 'crumb', onclick: () => go('items') }, svg('left', 13), t('nav.items')), h('div', { class: 'two goods-two' }, h('div', { class: 'goods-main' },
      h('div', { class: 'top' }, h('h1', { class: off ? 'gone' : '' }, item.name), h('span', { class: 'gap' }), acts, btn('', (e) => menu(e.currentTarget, [
        { text: t('item.log'), icon: 'history', run: () => openLog(item) },
        ...(off ? [] : ['-', { text: t('act.delete'), icon: 'trash', risk: true, run: async () => { if (await Goods.remove([item.id], t('item.delete_title', { name: item.name })) && U.route.name === 'item') go('items') } }]),
      ], { right: true }), { icon: 'more', cls: 'square', id: 'item-more', 'aria-label': t('act.more'), 'aria-haspopup': 'menu' })),
      h('div', { class: 'goods-first' }, facts([['SKU', item.sku], [t('field.barcode'), item.barcode]]), photo(item, 94)),
      facts(S.attrs.map((a) => [a.name, valueView(a, item.values[a.id])])), facts([[t('field.buy'), amount(item.buy)], [t('field.sell'), amount(item.sell)]]), facts([[t('field.safety'), item.safety == null ? '' : amount(item.safety)]])), card))
  }
  async function readItem(root, id) {
    try {
      const { item, moves, more } = await busy(() => call('item.get', { id }))
      if (!root.isConnected || U.route.args.id !== id) return
      Goods.keep(root, () => itemView(root, item, moves, more))
    } catch (e) { if (root.isConnected) { sayError(e); if (!itemOf(id)) go('items') } }
  }
  PAGES.item = {
    draw(root, { id }) {
      const item = itemOf(id)
      if (item) { L.picked = id; itemView(root, item, null) }
      readItem(root, id)
    },
    refresh: (root, { id }) => readItem(root, id),
  }

  async function openLog(item) {
    const none = () => h('span', { class: 'sub' }, t('item.empty_value'))
    const read = (l, v) => (v === '' ? none() : ['buy', 'sell', 'safety'].includes(l.field) && Number.isFinite(Number(v)) ? amount(Number(v)) : v)
    const line = (l) => h('div', { class: 'goods-log' }, h('time', { class: 'sub num' }, stamp(l.at)), l.action !== 'edit' ? h('span', {}, t(`item.log_${l.action}`)) : l.field === 'photo' ? h('span', {}, t('item.photo_changed'))
      : h('span', {}, h('b', {}, l.field === 'attr' ? l.attr : t(`field.${l.field}`)), h('span', { class: 'goods-change' }, h('span', { class: 'sub' }, read(l, l.before)), ' → ', h('span', {}, read(l, l.after)))))
    const d = dialog({ title: t('item.log'), cls: 'mid', body: [h('p', { class: 'goods-wait' }, spin())] })
    try { const { log } = await call('item.log', { id: item.id }); d.draw(log.length ? log.map(line) : [h('p', { class: 'empty' }, t('item.log_empty'))]) } catch (e) { d.draw([h('p', { class: 'err' }, errorText(e))]) }
  }
})()
