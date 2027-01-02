// What happened to the stock: the list, its filters, and one record with its versions.
const kindSign = (tx) => (tx.kind === 'adjust' ? tx.lines.some((l) => l.delta == null) ? null : sum(tx.lines.map((l) => l.delta)) : (tx.kind === 'out' ? -1 : 1) * sum(tx.lines.map((l) => l.qty)))
const lineDelta = (tx, l) => l.delta ?? (tx.kind === 'in' ? l.qty : tx.kind === 'out' ? -l.qty : null)
/** One record as it is read. Also what a form looks like before it is saved, when `at` may be empty. */
function recordView(tx, { ontag = null, onitem = null } = {}) {
  const fact = (name, value) => value && h('div', {}, h('dt', {}, name), h('dd', {}, value))
  const all = kindSign(tx)
  return [
    h('dl', { class: 'facts slim' },
      fact(t('field.date'), h('span', { class: 'num' }, tx.at == null ? t('sheet.now') : stamp(tx.at))),
      tx.updated_at && (tx.latest ?? 1) > 1 && !tx.deleted_at && fact(t('history.updated'), h('span', { class: 'num' }, stamp(tx.updated_at))),
      tx.partner && fact(t('field.partner'), h('span', { class: tx.partner.gone ? 'gone' : '' }, tx.partner.name))),
    h('div', { class: 'lines rec' }, h('div', { class: 'hd' }, h('span', {}, t('field.item')), h('span', {}, t(tx.lines.some((l) => l.after != null) ? 'list.stock_label' : 'field.qty')), h('span', {}, t('history.change'))),
      tx.lines.map((l) => { const n = lineDelta(tx, l), free = onitem && !l.item.gone
        return h('div', { class: 'ln', 'data-id': l.item.id }, h(free ? 'button' : 'span', { class: 'it', type: free ? 'button' : null, onclick: free ? () => onitem(l.item.id) : null }, thing(l.item, 36)),
          h('span', { class: 'num was' }, l.after == null ? amount(l.qty) : [stockOf(l.before, ''), '→', stockOf(l.after, '')]), h('b', { class: `num c-${tx.kind}` }, n == null ? '' : signed(n))) })),
    h('div', { class: 'total' }, h('span', {}, t('sheet.items', { n: tx.lines.length })), all != null && h('b', { class: `c-${tx.kind}` }, signed(all))),
    tx.memo && h('p', { class: 'rec-memo' }, ontag ? memoView(tx.memo, ontag) : h('span', { style: 'white-space:pre-wrap;overflow-wrap:anywhere' }, tx.memo)),
    tx.files.length > 0 && h('div', { class: 'rec-files' }, tx.files.map((f) => Sheet.fileChip(f))),
  ]
}

;(() => {
  const NONE = () => ({ items: [], kinds: [], partners: [], tags: [], memo: '', changed: [] })
  const PAGE = 50
  const H = { period: periodOf('all'), filter: NONE(), sort: 'at', rows: [], total: 0, tx: null, open: null }
  let el = {}, listing = 0, opening = 0
  const FILTERS = [['items', 'f_item'], ['kinds', 'f_kind'], ['partners', 'f_partner'], ['tags', 'f_tag'], ['memo', 'f_memo'], ['changed', 'f_changed']]
  const has = (key) => H.filter[key].length > 0
  const filtered = () => H.period.from != null || FILTERS.some(([k]) => has(k))
  const wire = () => ({ ...spanOf(H.period), ...H.filter })

  // ---------- filters ----------
  const choices = {
    items: () => [...S.items].sort(byName).map((i) => [i.id, i.name, i]),
    kinds: () => KINDS.map((k) => [k, t(`kind.${k}`)]),
    partners: () => S.partners.filter((p) => !p.deleted_at || H.filter.partners.includes(p.id)).sort(byName).map((p) => [p.id, p.name]),
    tags: () => [...new Set([...S.tags, ...H.filter.tags])].map((x) => [x, `#${x}`]),
    changed: () => ['edited', 'deleted'].map((x) => [x, t(`history.${x}`)]),
  }
  const empties = { items: 'pick.no_items', partners: 'partner.none', tags: 'history.tag_none' }
  const nameOf = { items: (id) => itemOf(id)?.name ?? H.names?.[id] ?? '-', partners: (id) => partnerOf(id)?.name ?? '-', kinds: (k) => t(`kind.${k}`), tags: (x) => `#${x}`, changed: (x) => t(`history.${x}`) }
  function chipText(key, label) {
    const v = key === 'memo' ? H.filter.memo : H.filter[key].map(nameOf[key]).join(', ')
    return t(`history.${label}`) + (v ? `: ${v}` : '')
  }
  function drawFilters(extra = null) {
    el.chips = {}
    refill(el.filters, periodPicker({ value: H.period, onchange: (p) => { H.period = p; drawFilters(); list() } }),
      FILTERS.filter(([k]) => has(k) || k === extra).map(([k, label]) => {
        const open = h('button', { class: 'cut', type: 'button', title: chipText(k, label), onclick: () => edit(k) }, chipText(k, label))
        return (el.chips[k] = h('span', { class: 'chip', 'data-chip': k, 'data-id': k }, open, icoBtn('x', t('act.remove'), () => { H.filter[k] = NONE()[k]; closePop(); drawFilters(); list() }, { size: 14 })))
      }),
      btn(t('history.add_filter'), (e) => menu(e.currentTarget, FILTERS.map(([k, label]) => ({ text: t(`history.${label}`), on: has(k), run: () => { drawFilters(k); edit(k) } }))), { icon: 'plus', id: 'add-filter' }))
  }
  /** The window under a chip. What is chosen counts at once; the chip leaves when nothing is. */
  function edit(key) {
    const chip = el.chips[key], label = FILTERS.find(([k]) => k === key)[1]
    if (!chip) return
    if (popped?.anchor === chip) return closePop()
    const changed = () => { chip.firstChild.textContent = chipText(key, label); list() }
    const end = () => setTimeout(() => { if (el.chips[key] === chip && !has(key)) drawFilters() })
    if (key === 'memo') {
      let timer
      const input = h('input', { value: H.filter.memo, placeholder: t('history.memo_has'), 'aria-label': t('history.memo_has'), autocomplete: 'off', oninput: () => { clearTimeout(timer); timer = setTimeout(() => { H.filter.memo = input.value.trim(); changed() }, 200) },
        onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) { clearTimeout(timer); H.filter.memo = input.value.trim(); changed(); closePop() } } })
      pop(chip, h('div', { class: 'menu filter-text' }, input), { width: 260, end })
      return input.focus()
    }
    const all = choices[key](), rows = h('div', { class: 'opts' })
    const flip = (v, on) => { H.filter[key] = on ? [...H.filter[key], v] : H.filter[key].filter((x) => x !== v); changed() }
    const draw = (q = '') => {
      const low = q.trim().toLowerCase(), some = all.filter(([, name, item]) => (item ? matches(item, q) : name.toLowerCase().includes(low))).slice(0, 200)
      refill(rows, some.length ? some.map(([v, name, item]) => h('label', {}, h('input', { type: 'checkbox', checked: H.filter[key].includes(v), onchange: (e) => flip(v, e.target.checked) }), item && photo(item, 26), key === 'kinds' && kindIcon(v), h('span', { class: 'cut' }, name))) : h('p', { class: 'sub' }, t(all.length ? 'find.none' : empties[key])))
    }
    const find = all.length > 8 && h('input', { placeholder: t(`history.${label}`), 'aria-label': t(`history.${label}`), autocomplete: 'off', oninput: () => { draw(find.value); popped?.place() } })
    draw()
    const box = h('div', { class: 'menu pick filter', onkeydown: (e) => arrows(e, rows) }, find && h('div', { class: 'filter-find' }, find), rows)
    pop(chip, box, { width: 270, end })
    ;(find || rows.querySelector('input'))?.focus({ preventScroll: true })
  }
  function only(change) {
    H.period = periodOf('all'); H.filter = { ...NONE(), ...change }
    closePop()
    if (!el.filters?.isConnected) return
    drawFilters(); list()
  }
  const byTag = (word) => { shut(); only({ tags: [word] }) }

  // ---------- the list ----------
  async function list({ keep = false } = {}) {
    const mine = ++listing, limit = keep ? Math.max(PAGE, H.rows.length) : PAGE
    const asked = H.open
    let got
    try { got = await busy(() => call('tx.list', { filter: wire(), sort: H.sort, limit, offset: 0, has: H.open })) } catch (e) { return sayError(e) }
    if (mine !== listing || !el.list?.isConnected) return
    H.rows = got.rows; H.total = got.total
    if (H.open && asked === H.open && !got.has) shut()
    drawList(keep)
  }
  async function more() {
    if (el.loading || H.rows.length >= H.total) return
    el.loading = true
    const mine = listing
    try {
      const got = await call('tx.list', { filter: wire(), sort: H.sort, limit: PAGE, offset: H.rows.length })
      if (mine !== listing || !el.list?.isConnected) return
      const known = new Set(H.rows.map((r) => r.id)), fresh = got.rows.filter((r) => !known.has(r.id))
      H.total = fresh.length ? got.total : H.rows.length
      addRows(fresh)
      H.rows.push(...fresh)
      if (H.rows.length >= H.total) el.end.remove()
    } catch (e) { sayError(e) } finally { el.loading = false; if (mine === listing && el.end?.isConnected) { el.eye.unobserve(el.end); el.eye.observe(el.end) } }
  }
  const timeOf = (r) => (H.sort === 'updated' ? r.updated_at ?? r.at : r.at)
  const shortStamp = (at) => (new Date(at).getFullYear() === new Date().getFullYear() ? stamp(at).slice(5) : stamp(at))
  function addRows(rows) {
    let day = H.rows.length && rows !== H.rows ? ymd(timeOf(H.rows.at(-1))) : ''
    for (const r of rows) {
      const now = ymd(timeOf(r))
      if (now !== day) el.rows.append(h('p', { class: 'day num' }, now))
      day = now
      el.rows.append(row(r))
    }
  }
  function row(r) {
    const open = () => show(r.id)
    return h('div', { class: `h${H.open === r.id ? ' on' : ''}`, role: 'button', tabindex: '0', 'data-tx': r.id, 'data-id': r.id, 'aria-current': H.open === r.id ? 'true' : null, onclick: open, onkeydown: (e) => {
      if (e.target !== e.currentTarget) return
      if (e.key === 'Enter' || e.key === ' ') { e.preventDefault(); open() }
      if (e.key !== 'ArrowDown' && e.key !== 'ArrowUp') return
      e.preventDefault()
      const all = [...el.rows.querySelectorAll('.h')]
      all[all.indexOf(e.currentTarget) + (e.key === 'ArrowDown' ? 1 : -1)]?.focus()
    } }, kindIcon(r.kind, r.deleted), h('span', { class: 'who' },
      h('span', { class: 'l1' }, h('span', { class: 'cut' }, t(`kind.${r.kind}`)), r.deleted ? h('span', { class: 'pill' }, t('history.deleted')) : r.edited && h('span', { class: 'pill soon' }, t('history.edited_pill')), h('time', { class: 'num', title: stamp(timeOf(r)) }, shortStamp(timeOf(r)))),
      h('span', { class: `num sum-of${r.deleted ? ' gone' : ''}` }, `${t('sheet.items', { n: r.n })} / ${signed(r.total)}`),
      h('span', { class: 'sub cut' }, r.partner && h('span', { class: r.partner.gone ? 'gone' : '' }, r.partner.name), r.partner && ' · ', r.first, r.n > 1 && ` ${t('history.and_more', { n: r.n - 1 })}`),
      r.memo && h('span', { class: 'sub cut memo-line' }, memoView(r.memo.split('\n')[0], byTag))))
  }
  function drawList(keep) {
    const top = el.list.scrollTop, focus = document.activeElement?.closest?.('[data-tx]')?.dataset.tx
    el.eye?.disconnect()
    el.pair.classList.toggle('none', !H.rows.length)
    if (!H.rows.length) {
      refill(el.list, filtered() ? emptyView(t('history.none'), null, [btn(t('history.clear_filters'), () => only({}))], { art: false })
        : emptyView(t('history.empty_title'), t('history.empty_body'), [btn(t('kind.in'), () => go('sheet', { kind: 'in' }), { icon: 'in', cls: 'main' })]))
      return
    }
    el.rows = h('div', {})
    el.end = h('div', { class: 'list-end' }, spin())
    const sorts = [['at', 'sort_at'], ['updated', 'sort_updated']]
    refill(el.list, h('div', { class: 'sum' }, h('span', { class: 'num' }, t('history.count', { n: H.total })), btn([t(`history.${sorts.find(([k]) => k === H.sort)[1]}`), svg('down', 14)], (e) => menu(e.currentTarget, sorts.map(([k, name]) => ({ text: t(`history.${name}`), on: H.sort === k, run: () => { H.sort = k; list() } })), { right: true }), { cls: 'text small', id: 'sort-tx' })), el.rows, H.rows.length < H.total && el.end)
    addRows(H.rows)
    el.list.scrollTop = keep ? top : 0
    if (keep && focus) el.rows.querySelector(`[data-tx="${focus}"]`)?.focus({ preventScroll: true })
    el.eye = new IntersectionObserver((e) => { if (e.some((x) => x.isIntersecting)) more() }, { rootMargin: '200px' })
    if (H.rows.length < H.total) el.eye.observe(el.end)
  }
  const light = () => { for (const n of el.list.querySelectorAll('.h')) { const on = Number(n.dataset.tx) === H.open; n.classList.toggle('on', on); on ? n.setAttribute('aria-current', 'true') : n.removeAttribute('aria-current') } }

  // ---------- one record ----------
  const opened = () => { U.route.args = H.open == null ? { keep: true } : { tx: H.open, keep: true }; markPlace(placeOf()) }
  function shut() { opening++; H.open = null; H.tx = null; opened(); if (el.detail?.isConnected) { el.pair.classList.remove('open'); light(); drawNone() } }
  const drawNone = () => refill(el.detail, h('div', { class: 'empty' }, svg('history', 40, 1.3), h('p', {}, t('history.choose'))))
  async function show(id, version = null, { quiet = false } = {}) {
    const mine = ++opening
    H.open = id
    opened()
    if (!quiet) { light(); el.pair.classList.add('open') }
    const wait = !quiet && setTimeout(() => { if (mine === opening) refill(el.detail, h('div', { class: 'empty' }, spin())) }, 200)
    let tx
    try { tx = await call('tx.get', { id, ...(version ? { version } : {}) }) } catch (e) { if (mine === opening && el.detail.isConnected) { shut(); sayError(e) } return } finally { clearTimeout(wait) }
    if (mine !== opening || !el.detail.isConnected) return
    if (quiet && JSON.stringify(tx) === JSON.stringify(H.tx)) return
    H.tx = tx
    quiet ? drawAround(drawDetail) : drawDetail()
    if (!quiet) { el.detail.scrollTop = 0; if (Sheet.narrow()) byId('page').scrollTop = 0 }
  }
  function drawDetail() {
    const { tx } = H, old = tx.version !== tx.latest, gone = !!tx.deleted_at
    const version = tx.versions.length > 1 && btn([t('history.version', { n: tx.version }), svg('down', 13)], (e) => menu(e.currentTarget, tx.versions.map((v) => ({ text: `${t('history.version', { n: v.version })} · ${stamp(v.at)}`, on: v.version === tx.version, run: () => show(tx.id, v.version === tx.latest ? null : v.version) }))), { cls: 'small version', id: 'version' })
    const acts = [
      { text: t('history.pdf'), icon: 'download', run: () => keepFile(async () => call('export.pdf', { id: tx.id, pages: await paperPages(tx) })) },
      { text: t('history.excel'), icon: 'sheet', run: () => keepFile(() => call('export', { what: 'tx', id: tx.id })) },
      ...(gone ? [] : ['-', { text: t('history.edit'), icon: 'edit', run: () => go('sheet', { kind: tx.kind, tx: tx.id }) }, { text: t('history.delete'), icon: 'trash', risk: true, run: () => remove(tx) }]),
    ]
    refill(el.detail, btn(t('act.back'), shut, { icon: 'left', cls: 'text small back', id: 'tx-back' }), h('div', { class: 'sheet' },
      h('div', { class: `top ${gone ? 'off' : tx.kind}` }, h('h1', {}, t(`history.detail_${tx.kind}`)), gone && h('span', { class: 'pill' }, t('history.deleted')), version, h('span', { class: 'gap' }),
        !old && btn([t('act.more'), svg('down', 14)], (e) => menu(e.currentTarget, acts, { right: true }), { cls: 'main small', id: 'tx-more' })),
      gone && h('div', { class: 'note low' }, svg('trash', 17), h('span', {}, [t('item.deleted_at', { at: stamp(tx.deleted_at) }), tx.reason].filter(Boolean).join(' · '))),
      old && h('div', { class: 'note soon' }, svg('history', 17), h('span', { class: 'gap' }, t('history.old_version')), !gone && link(t('history.revert'), () => revert(tx), { id: 'revert' })),
      recordView(tx, { ontag: byTag, onitem: (id) => go('item', { id }) })))
  }
  /** Someone else changed or removed the record first. */
  async function stale(out) {
    await load()
    if (out.conflict === 'gone') { say(t('sheet.tx_gone'), { error: true, ms: 6000 }); return H.open && show(H.open) }
    say(t('conflict.title'), { error: true, ms: 6000 })
    if (H.open) show(H.open)
  }
  let working = false
  async function revert(tx) {
    if (working || !await confirmAsk(t('history.revert_title', { n: tx.version }), t('history.revert_body'), t('act.undo'), true)) return
    working = true
    try {
      let extra = {}, out
      for (;;) {
        out = await call('tx.revert', { id: tx.id, version: tx.version, current: tx.latest, ...extra })
        if (!out.ask) break
        const more = await Sheet.answer(out)
        if (!more) return
        extra = { ...extra, ...more }
      }
      if (out.conflict) return await stale(out)
      await load()
      show(tx.id)
      say(t('history.reverted', { n: tx.version }))
    } catch (e) { sayError(e) } finally { working = false }
  }
  function remove(tx) {
    const reason = h('textarea', { rows: 2, maxlength: 200, 'aria-label': t('history.reason'), placeholder: t('history.reason'), id: 'delete-reason' })
    const ok = btn(t('act.delete'), async () => {
      ok.disabled = true
      try {
        const out = await call('tx.delete', { id: tx.id, version: tx.latest, reason: reason.value.trim() })
        d.close()
        if (out.conflict) return await stale(out)
        shut()
        await load()
        say(t('history.deleted_done'))
      } catch (e) { sayError(e); ok.disabled = false }
    }, { cls: 'risk', id: 'delete-ok', disabled: true })
    const d = dialog({ title: t('history.delete_title'), focus: '#delete-check', body: h('div', { class: 'delete-tx' }, h('p', {}, t('history.delete_body')), reason, checkbox(t('history.delete_check'), false, (on) => { ok.disabled = !on }, { id: 'delete-check' })),
      foot: [btn(t('act.cancel'), () => d.leave()), ok] })
  }

  PAGES.history = {
    fixed: true,
    draw(root, args) {
      if (!args.keep) { H.period = periodOf('all'); H.filter = NONE(); H.sort = 'at' }
      if (args.item) { H.filter.items = [args.item]; if (!itemOf(args.item)) call('item.get', { id: args.item }).then(({ item }) => { H.names = { ...H.names, [item.id]: item.name }; if (el.filters?.isConnected && !popped) drawFilters() }).catch(console.error) }
      if (args.tag) H.filter.tags = [args.tag]
      Object.assign(H, { rows: [], total: 0, tx: null, open: args.tx ?? null })
      el.eye?.disconnect()
      el = { filters: h('div', { class: 'tools' }), list: h('div', { class: 'tx-list', id: 'tx-list' }), detail: h('div', { id: 'tx-detail' }) }
      refill(root, heading(t('history.title'), btn(t('act.excel'), () => keepFile(() => call('export', { what: 'history', filter: wire(), sort: H.sort })), { icon: 'download', id: 'history-excel' })), el.filters, el.pair = h('div', { class: 'pair' }, el.list, el.detail))
      drawFilters()
      drawNone()
      list()
      if (args.tx) show(args.tx)
    },
    refresh() {
      if (!popped) drawFilters()
      list({ keep: true })
      if (H.open) show(H.open, H.tx && H.tx.version !== H.tx.latest ? H.tx.version : null, { quiet: true })
    },
  }
})()
