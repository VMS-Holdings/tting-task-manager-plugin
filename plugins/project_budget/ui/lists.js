// Budget changes, orders and spending: lists of low rows, and the side of one change and of one order.
const LIST = { done: false, picked: new Set(), rows: [], group: 'day', period: 'all', from: '', to: '', account: 0, fund: 0, vendor: '', year: null }

// ---------- rows ----------
/** A row opens with a click or Enter, and the arrows walk over the rows. */
const rowKeys = (open, more = {}) => ({ tabindex: 0, onclick: (e) => { if (!e.target.closest('input, label')) open() }, onkeydown: (e) => {
  const tr = e.currentTarget
  if (e.target !== tr) return
  if (e.key === 'Enter') { e.preventDefault(); open() }
  if (e.key === ' ') { e.preventDefault(); tr.querySelector('input[type=checkbox]')?.click() }
  if (e.key === 'ArrowDown' || e.key === 'ArrowUp') {
    e.preventDefault()
    let to = tr
    do to = e.key === 'ArrowDown' ? to.nextElementSibling : to.previousElementSibling; while (to && to.tabIndex < 0)
    to?.focus()
  }
}, ...more })
const cashCell = (v, cls = '', opt) => h('td', { class: 'num ' + cls, title: v ? money(v) : null }, cash(v, opt))
const twoTexts = (text, sub, ...more) => h('span', { class: 'pair' }, one(text, 'main'), sub && one(sub, 'hint'), more)
const cols = (list) => h('colgroup', {}, list.map(([width, cls]) => h('col', { class: cls, style: width ? `width:${width}` : null })))
const sideKey = (key) => ({ 'data-id': key, 'data-row': key, class: sideNow?.key === key ? 'leaf on' : 'leaf' })
const markRow = (key) => document.querySelectorAll('tr[data-row]').forEach((tr) => tr.classList.toggle('on', tr.dataset.row === key))
function openRowSide(key, side) {
  markRow(key)
  return openSide({ key, place: key, ...side, closed: () => markRow(null) })
}
const blank = (icon, title, body, ...actions) => h('div', { class: 'empty blank' }, svg(icon, 28), h('h2', {}, title), body && h('p', { class: 'hint' }, body), h('div', { class: 'row' }, actions))
const cellHere = (x) => cellName(x, { project: !U.project })

// ---------- budget changes ----------
screen('changes', {
  load: (s) => call('changes', { project: s.project, year: s.year }),
  draw({ rows }) {
    const add = (cls) => btn([svg('plus', 13), t('changes.add')], () => openAdd({ kind: 'change', way: 'write' }), cls, { id: 'change-add' })
    if (!rows.length) return [blank('swap', t('changes.empty'), t('changes.empty_body'), add('act'))]
    const wait = rows.filter((c) => c.status === 'wait'), sum = wait.reduce((n, c) => n + c.up + c.down, 0)
    const many = !U.project
    return [
      h('div', { class: 'tools tall' }, h('span', { class: 'hint' }, t('report.waiting'), ' ', h('b', { class: 'num strong' }, wait.length ? signed(sum) : '–')), h('span', { class: 'gap' }), add('small')),
      h('div', { class: 'sheet' }, h('table', { class: 'list' },
        cols([['108px'], [''], many && ['15%', 'c-lo'], ['116px', 'c-mid'], ['116px', 'c-mid'], ['122px'], ['110px']].filter(Boolean)),
        h('thead', {}, h('tr', {}, h('th', {}, t('field.status')), h('th', { class: 'l' }, t('field.title')), many && h('th', { class: 'l c-lo' }, t('field.project')), h('th', { class: 'c-mid' }, t('changes.up')), h('th', { class: 'c-mid' }, t('changes.down')), h('th', { class: 'lift' }, t('money.total')), h('th', {}, t('changes.approved_on')))),
        h('tbody', {}, rows.map((c) => h('tr', { 'data-change': c.id, ...sideKey(`change-${c.id}`), ...rowKeys(() => openChange(c.id)) },
          h('td', {}, tag(t(`changes.${c.status}`), c.status)), h('td', {}, twoTexts(c.title || t('changes.untitled'), c.reason)), many && h('td', { class: 'hint c-lo' }, one(projectOf(c.project)?.name ?? '')),
          cashCell(c.up, 'c-mid', { sign: true }), cashCell(c.down, 'c-mid'), cashCell(c.up + c.down, 'lift', { sign: true }), h('td', { class: 'num hint' }, c.approved_on ? shortDay(c.approved_on) : '')))))),
    ]
  },
})
const openChange = (id) => openRowSide(`change-${id}`, { load: () => call('change', { id }), draw: changeSide })
function changeSide(c) {
  const wait = c.status === 'wait'
  const step = (label, before, after, cls = '') => h('div', { class: 'step' }, h('span', { class: 'hint' }, label), h('span', { class: 'num' }, cash(before)), h('span', { class: 'num ' + cls }, cash(after)))
  return {
    path: [projectOf(c.project)?.name, t(`changes.${c.kind}`)].filter(Boolean).join(' · '), title: c.title || t('changes.untitled'),
    body: [
      h('div', { class: 'facts' }, tag(t(`changes.${c.status}`), c.status), c.approved_on && h('span', {}, day(c.approved_on)), c.approve_note && h('span', { class: 'hint' }, c.approve_note)),
      c.reason && h('p', { class: 'hint reason' }, c.reason),
      wait && shortNote(c.shorts),
      h('div', { class: 'step heads' }, h('span', {}), h('span', { class: 'num' }, t('changes.before')), h('span', { class: 'num lift' }, t('changes.after'))),
      c.lines.map((l) => h('div', { class: 'moved' },
        h('div', { class: 'who' }, one([pathOf(l.account).at(-1), fundOf(l.fund)?.name].filter(Boolean).join(' · ')), h('b', { class: 'num' }, cash(l.amount, { sign: true }))),
        step(t('money.budget'), l.budget_before, l.budget_after, 'lift'), l.side === 'out' && step(t('money.left'), l.left_before, l.left_after, 'lift'))),
      h('div', { class: 'sum' }, h('span', {}, t('changes.up_down')), h('span', { class: 'num' }, [c.up && signed(c.up), c.down && money(c.down)].filter(Boolean).join(' / ') || '–')),
      !wait && h('p', { class: 'hint', style: 'margin-top:8px' }, t('changes.locked')),
    ],
    foot: wait ? [btn(t('do.delete'), () => removeOne('change', c), 'quiet'), btn(t('do.edit'), () => openAdd({ kind: 'change', way: 'write', row: c })), h('span', { class: 'gap' }), btn(t('changes.approve'), () => openApprove(c), 'act', { id: 'approve' })]
      : [h('span', { class: 'gap' }), btn(t('changes.unapprove'), () => commit('change.unapprove', { id: c.id, rev: c.rev }, { said: t('changes.undone') }), '', { id: 'unapprove' })],
  }
}
const shortNote = (shorts) => shorts?.length > 0 && h('div', { class: 'note stack' }, h('b', {}, t('changes.will_short')), shorts.map((x) => h('div', { class: 'who' }, one(x.name), h('span', { class: 'num' }, money(x.left)))))
function openApprove(c) {
  const v = { day: c.hint_on && c.hint_on <= S.today ? c.hint_on : S.today, note: c.approve_note || '' }
  const short = c.shorts?.length > 0
  let busy = false
  async function approve() {
    if (busy) return
    if (!v.day) return say(t('error.day'), { error: true })
    if (v.day > S.today) return say(t('error.future'), { error: true })
    busy = true
    const r = await commit('change.approve', { id: c.id, rev: c.rev, day: v.day, note: v.note, over_ok: short }, { said: t('changes.done'), onNow: () => { say(t('changes.changed'), { error: true, ms: 6000 }); w.close() } })
    busy = false
    if (r && !r.stop) w.close()
  }
  const w = openDialog({ title: () => t('changes.approve_title'), width: 460, still: async () => !!await call('change', { id: c.id }), enter: approve, draw: (_, close) => ({
    body: [
      h('div', { class: 'who big' }, one(c.title || t('changes.untitled')), h('b', { class: 'num' }, cash(c.up + c.down, { sign: true }))),
      shortNote(c.shorts),
      h('div', { class: 'fields' },
        field(t('changes.approved_on'), h('input', { class: 'in', type: 'date', id: 'approve-day', max: S.today, value: v.day, oninput: (e) => { v.day = e.target.value } }), 'w2'),
        field(t('changes.note'), h('input', { class: 'in', id: 'approve-note', maxlength: 500, placeholder: t('changes.note_hint'), value: v.note, oninput: (e) => { v.note = e.target.value } }), 'w4')),
    ],
    foot: [h('span', { class: 'gap' }), btn(t('do.cancel'), close, 'quiet'), btn(t(short ? 'changes.approve_short' : 'changes.approve'), approve, short ? 'warn' : 'act', { id: 'approve-ok' })],
  }) })
}
/** Gone at once; the toast can undo it. */
async function removeOne(kind, row) {
  const r = await commit('delete', { kind, ids: [row.id] }, { said: (d) => t('said.deleted', { n: d.n }) })
  return r && !r.stop
}

// ---------- orders ----------
const orderTag = (o) => tag(t({ open: 'orders.open', paid: 'orders.paid_all', closed: 'orders.closed', canceled: 'orders.canceled' }[o.shown]), o.shown === 'paid' ? 'ok' : '')
const orderName = (o) => o.what || o.vendor || o.no || t('add.order')
screen('orders', {
  choice: () => [[LIST, ['done']]],
  load: (s) => call('orders', { project: s.project, year: s.year, done: LIST.done }),
  draw({ rows, open_sum, n_open, n_done }) {
    const add = (cls) => btn([svg('plus', 13), t('orders.add')], () => openAdd({ kind: 'order', way: 'write' }), cls, { id: 'order-add' })
    if (!n_open && !n_done) return [blank('cart', t('orders.empty'), t('orders.empty_body'), add('act'))]
    const done = LIST.done
    return [
      h('div', { class: 'tools tall' }, seg(t('field.status'), [[false, `${t('orders.open')} ${comma(n_open)}`, 'orders-open'], [true, `${t('orders.done')} ${comma(n_done)}`, 'orders-done']], done, (v) => { LIST.done = v; readAgain() }),
        h('span', { class: 'gap' }), h('span', { class: 'hint' }, t('money.open'), ' ', h('b', { class: 'num strong' }, money(open_sum))), add('small')),
      rows.length ? h('div', { class: 'sheet' }, h('table', { class: 'list' },
        cols([['76px'], [''], ['27%', 'c-lo'], ['116px'], ['116px', 'c-mid'], ['120px'], [done ? '96px' : '11%', done ? '' : 'c-rate']]),
        h('thead', {}, h('tr', {}, h('th', {}, t('field.day')), h('th', { class: 'l' }, t('field.content')), h('th', { class: 'l c-lo' }, t('field.cell')), h('th', {}, t('orders.amount')), h('th', { class: 'c-mid' }, t('orders.paid')), h('th', { class: 'lift' }, t('orders.left')), h('th', { class: done ? 'l' : 'c-rate' }, done ? t('field.status') : h('span', { class: 'sr' }, t('money.rate'))))),
        h('tbody', {}, rows.map((o) => h('tr', { 'data-order': o.id, ...sideKey(`order-${o.id}`), ...rowKeys(() => openOrder(o.id)) },
          h('td', { class: 'hint', title: day(o.day) }, shortDay(o.day)), h('td', {}, twoTexts(orderName(o), o.what ? o.vendor : null)), h('td', { class: 'hint c-lo' }, one(cellHere(o))),
          cashCell(o.amount), cashCell(o.paid, 'c-mid'), cashCell(o.left, 'lift'), h('td', { class: done ? '' : 'c-rate' }, done ? orderTag(o) : meter(o.amount, o.paid, o.left, true)))))))
        : blank('cart', t(done ? 'orders.empty_done' : 'orders.empty'), done ? null : t('orders.empty_body'), !done && btn(t('orders.add'), () => openAdd({ kind: 'order', way: 'write' }), 'act')),
    ]
  },
})
const openOrder = (id) => openRowSide(`order-${id}`, { load: () => call('order', { id }), draw: orderSide })
function orderSide(o) {
  const open = o.status === 'open', over = o.paid - o.amount
  const turnTo = (to, said) => commit('order.state', { id: o.id, rev: o.rev, to }, { said: t(said) })
  const close = async () => { if (!o.left || await confirmAsk(t('orders.close_title'), t('orders.close_body', { amount: money(o.left) }), t('orders.close'))) await turnTo('closed', 'orders.closed_said') }
  const remove = () => o.pays ? say(t('orders.has_pays'), { ms: 8000, act: open ? [t('orders.close'), close] : null }) : removeOne('order', o)
  const more = icoBtn('dots', t('do.more'), () => openPop(more, [{ label: t('do.edit'), value: 'edit' }, open && !o.pays && { label: t('orders.cancel'), value: 'cancel' }, { label: t('do.delete'), value: 'delete', danger: true }].filter(Boolean),
    (v) => ({ edit: () => openAdd({ kind: 'order', way: 'write', row: o }), cancel: () => turnTo('canceled', 'orders.canceled_said'), delete: remove })[v]()), { id: 'order-more' })
  return {
    path: cellName(o), title: orderName(o),
    body: [
      h('div', { class: 'facts' }, orderTag(o), h('span', {}, day(o.day)), o.vendor && h('span', { class: 'hint' }, o.vendor), o.no && h('span', { class: 'hint' }, `${t('field.order_no')} ${o.no}`)),
      h('div', { style: 'margin:4px 0 6px' }, meter(o.amount, o.paid, o.left)),
      over > 0 && h('div', { class: 'note soft', style: 'margin:8px 0 0' }, svg('warn', 15), t('orders.over', { amount: money(over) })),
      h('div', { class: 'sum', style: 'border:0;margin:0' }, h('span', {}, t('orders.amount')), h('span', { class: 'num' }, money(o.amount))),
      h('div', { class: 'sum' }, h('span', { class: 'keyed' }, h('span', { class: 'key spent' }), t('orders.pays')), h('span', { class: 'num' }, o.paid ? `− ${money(o.paid)}` : '–')),
      o.list.length ? o.list.map((s) => h('button', { class: 'entry', type: 'button', 'data-id': `spend-${s.id}`, onclick: () => openAdd({ kind: 'spend', way: 'write', row: s }) }, h('time', {}, shortDay(s.day)), h('span', { class: 'pair' }, one(s.what || s.vendor || s.no), s.refund && tag(t('spends.refund')), one(s.no, 'hint')), h('span', { class: 'num' }, cash(s.refund ? -s.amount : s.amount)))) : h('p', { class: 'hint' }, t('orders.no_pays')),
      h('div', { class: 'sum total' }, h('span', {}, t('orders.left')), h('span', { class: 'num' }, cash(o.left))),
    ],
    foot: [more, h('span', { class: 'gap' }), open
      ? [btn(t('orders.close'), close, '', { id: 'order-close' }), btn(t('orders.pay'), () => openAdd({ kind: 'spend', way: 'write', row: { project: o.project, account: o.account, fund: o.fund, vendor: o.vendor, what: o.what, order: o.id, order_what: o.what, amount: o.left } }), 'act', { id: 'pay' })]
      : btn(t('orders.reopen'), () => turnTo('open', 'orders.reopened'), 'act', { id: 'order-open' })],
  }
}

// ---------- spending ----------
const isFiltered = () => LIST.period !== 'all' || !!LIST.account || !!LIST.fund || !!LIST.vendor
function filterBy(more) { Object.assign(LIST, more); readAgain() }
const clearFilter = () => filterBy({ period: 'all', from: '', to: '', account: 0, fund: 0, vendor: '' })
function spendRange() {
  if (LIST.period === 'month') {
    const [y, m] = S.today.split('-').map(Number)
    return { from: `${S.today.slice(0, 8)}01`, to: `${S.today.slice(0, 8)}${new Date(Date.UTC(y, m, 0)).getUTCDate()}` }
  }
  return LIST.period === 'custom' ? { from: LIST.from, to: LIST.to } : { from: '', to: '' }
}
screen('spends', {
  choice: () => [[LIST, ['year', 'group', 'period', 'from', 'to', 'account', 'fund', 'vendor']]],
  async load(s) {
    if (LIST.year !== s.year) Object.assign(LIST, { year: s.year, period: 'all', from: '', to: '' })
    if (LIST.account && !accountOf(LIST.account)) LIST.account = 0
    if (LIST.fund && !fundOf(LIST.fund)) LIST.fund = 0
    const d = await call('spends', { project: s.project, year: s.year, ...spendRange(), account: LIST.account, fund: LIST.fund, vendor: LIST.vendor, group: LIST.group })
    LIST.rows = d.groups.flatMap((g) => g.rows)
    const here = new Set(LIST.rows.map((r) => r.id))
    LIST.picked = new Set([...LIST.picked].filter((id) => here.has(id)))
    return d
  },
  draw(d) {
    if (!d.n && !isFiltered()) return [blank('file', t('spends.empty'), t('spends.empty_body'), btn(t('add.paste'), () => openAdd({ kind: 'spend', way: 'paste' }), 'act'), btn(t('spends.add'), () => openAdd({ kind: 'spend', way: 'write' }), '', { id: 'spend-add' }))]
    const shown = LIST.rows.length
    return [
      spendTools(d), spendPeriod(),
      d.n ? h('div', { class: 'sheet' }, h('table', { class: 'list' },
        cols([['44px'], ['88px', 'c-no'], ['64px'], [''], ['28%', 'c-lo'], ['132px']]),
        h('thead', {}, h('tr', {}, h('th', {}, pickAll()), h('th', { class: 'l c-no' }, t('field.no')), h('th', { class: 'l' }, t('field.day')), h('th', { class: 'l' }, t('field.what')), h('th', { class: 'l c-lo' }, t('field.cell')), h('th', { class: 'lift' }, t('field.amount')))),
        d.groups.map((g) => h('tbody', {}, LIST.group !== 'day' && h('tr', { class: 'grp' }, h('td', {}, h('span', { class: 'pair' }, one(g.name || t('field.no_vendor'), 'main'), h('span', { class: 'hint' }, t('spends.picked', { n: g.n })))), h('td', { class: 'c-no' }), h('td'), h('td'), h('td', { class: 'c-lo' }), cashCell(g.sum, 'lift')), g.rows.map(spendRow))),
        ), d.more && h('p', { class: 'hint more' }, t('spends.more', { n: d.n - shown })))
        : blank('find', t('spends.empty_filter'), null, btn(t('spends.clear_filter'), clearFilter)),
    ]
  },
})
const pickAll = () => h('input', { type: 'checkbox', id: 'pick-all', 'aria-label': t('spends.select_all'), checked: LIST.rows.length > 0 && LIST.picked.size === LIST.rows.length, onchange: (e) => { LIST.picked = new Set(e.target.checked ? LIST.rows.map((r) => r.id) : []); showPicked() } })
const spendRow = (s) => h('tr', { 'data-id': `spend-${s.id}`, 'data-spend': s.id, class: 'leaf' + (LIST.picked.has(s.id) ? ' on' : ''), ...rowKeys(() => openAdd({ kind: 'spend', way: 'write', row: s })) },
  h('td', {}, h('input', { type: 'checkbox', 'aria-label': t('spends.select', { name: s.what || s.vendor || s.no }), checked: LIST.picked.has(s.id), onchange: (e) => { LIST.picked[e.target.checked ? 'add' : 'delete'](s.id); showPicked() } })),
  h('td', { class: 'hint c-no' }, one(s.no)), h('td', { class: 'hint', title: day(s.day) }, shortDay(s.day)),
  h('td', {}, twoTexts(s.what || s.vendor || s.no, s.what ? s.vendor : null, s.refund && tag(t('spends.refund')), s.order && h('span', { class: 'linked', role: 'img', 'aria-label': t('spends.linked'), title: `${t('spends.linked')}: ${s.order_what || ''}` }, svg('link', 13)))),
  h('td', { class: 'hint c-lo' }, one(cellHere(s))), cashCell(s.refund ? -s.amount : s.amount, 'lift'))
/** Only the marks and the tools change, so the list stays where it was scrolled. */
function showPicked() {
  for (const tr of document.querySelectorAll('tr[data-spend]')) {
    const on = LIST.picked.has(Number(tr.dataset.spend))
    tr.classList.toggle('on', on)
    tr.querySelector('input').checked = on
  }
  byId('pick-all').checked = LIST.picked.size === LIST.rows.length
  byId('spend-tools').replaceWith(spendTools(LIST.last))
}
const filterBtn = (id, label, text, on, items, onpick, search = null) => {
  const el = h('button', { type: 'button', class: 'btn small filter' + (on ? ' set' : ''), id, 'aria-label': `${label}: ${text}`, 'aria-haspopup': 'listbox', onclick: () => openPop(el, items(), onpick, { search }) }, one(text), svg('down', 12))
  return el
}
function spendTools(d) {
  LIST.last = d
  const n = LIST.picked.size
  if (n) {
    const ids = [...LIST.picked]
    const move = (more) => commit('spends.move', { ids, ...more }, { said: (r) => [(r.n > 0 || !r.skipped) && t('spends.moved', { n: r.n }), r.skipped > 0 && t('spends.skipped', { n: r.skipped })].filter(Boolean).join(' ') })
    return h('div', { class: 'tools tall wrap picking', id: 'spend-tools' }, h('b', { class: 'strong' }, t('spends.selected', { n })), h('b', { class: 'num strong' }, money(LIST.rows.reduce((sum, r) => sum + (LIST.picked.has(r.id) ? (r.refund ? -r.amount : r.amount) : 0), 0))), h('span', { class: 'gap' }),
      filterBtn('move-account', t('spends.move_account'), t('spends.move_account'), false, () => accountItems(null), (account) => move({ account }), t('field.search_account')),
      filterBtn('move-fund', t('spends.move_fund'), t('spends.move_fund'), false, () => fundItems(null), (fund) => move({ fund })),
      btn([svg('trash', 14), t('do.delete')], () => commit('delete', { kind: 'spend', ids }, { said: (r) => t('said.deleted', { n: r.n }) }), 'small', { id: 'spend-delete' }),
      btn(t('do.clear'), () => { LIST.picked.clear(); showPicked() }, 'small quiet'))
  }
  const periods = [['all', t('spends.all_time')], ['month', t('spends.this_month')], ['custom', t('spends.custom')]]
  const vendor = LIST.vendor === '-' ? t('field.no_vendor') : LIST.vendor
  return h('div', { class: 'tools tall wrap', id: 'spend-tools' },
    seg(t('spends.group'), [['day', t('spends.by_day'), 'group-day'], ['account', t('spends.by_account'), 'group-account'], ['vendor', t('spends.by_vendor'), 'group-vendor']], LIST.group, (group) => filterBy({ group })),
    filterBtn('by-period', t('spends.period'), periods.find(([k]) => k === LIST.period)[1], LIST.period !== 'all', () => periods.map(([value, label]) => ({ value, label, on: value === LIST.period })), (period) => filterBy({ period })),
    filterBtn('of-account', t('field.account'), accountOf(LIST.account)?.name ?? t('spends.any_account'), LIST.account, () => [{ label: t('spends.any_account'), value: 0, on: !LIST.account }, ...accountItems(LIST.account, { any: true })], (account) => filterBy({ account }), t('field.search_account')),
    filterBtn('of-fund', t('field.fund'), fundOf(LIST.fund)?.name ?? t('spends.any_fund'), LIST.fund, () => [{ label: t('spends.any_fund'), value: 0, on: !LIST.fund }, ...fundItems(LIST.fund)], (fund) => filterBy({ fund })),
    filterBtn('of-vendor', t('field.vendor'), vendor || t('spends.any_vendor'), LIST.vendor, () => [{ label: t('spends.any_vendor'), value: '', on: !LIST.vendor }, { label: t('field.no_vendor'), value: '-', on: LIST.vendor === '-' }, ...d.vendors.map((v) => ({ label: v, value: v, on: v === LIST.vendor }))], (v) => filterBy({ vendor: v }), d.vendors.length > 8 ? t('do.find') : null),
    isFiltered() && h('button', { class: 'icon', type: 'button', id: 'filter-clear', 'aria-label': t('spends.clear_filter'), title: t('spends.clear_filter'), onclick: clearFilter }, svg('x', 14)),
    h('span', { class: 'gap' }), h('span', { class: 'hint' }, t('spends.picked', { n: d.n }), ' ', h('b', { class: 'num strong' }, money(d.sum))),
    btn([svg('plus', 13), t('spends.add')], () => openAdd({ kind: 'spend', way: 'write' }), 'small', { id: 'spend-add' }))
}
const spendPeriod = () => {
  if (LIST.period !== 'custom') return null
  const at = (key, id) => h('label', { class: 'hint' }, t(`spends.${key}`), h('input', { type: 'date', class: 'in', id, value: LIST[key], onchange: (e) => filterBy({ [key]: e.target.value }) }))
  return h('div', { class: 'tools dates' }, at('from', 'day-from'), at('to', 'day-to'))
}
