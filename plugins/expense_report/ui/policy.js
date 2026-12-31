// The rules of the company: categories and their limits, what holds for all, what stops a report, and what is filled in by itself.
const { openCategory, openPolicy } = (() => {
  const PARTS = ['categories', 'common', 'block', 'auto', 'form', 'people']
  const TOKENS = ['submitter', 'from', 'to', 'month']
  const RULES = ['limit_kind', 'limit', 'from', 'to', 'no_deduct', 'need_others', 'need_memo', 'memo_hint', 'receipt']
  const folded = new Set(kept('folded', []))
  const typed = {}
  /** What was saved when the person began to type in a field of the page. */
  const began = {}
  const typing = (key, saved, text) => { if (!(key in typed)) began[key] = saved; typed[key] = text }
  const forget = (...keys) => { for (const k of keys) { delete typed[k]; delete began[k] } }
  /** 'mine' to save what was typed, 'now' to leave what somebody else saved meanwhile, null to go on typing. */
  const whichStays = (key, now, label, mine) => (key in began && !same(began[key], now) && !same(mine, now) ? askConflict('', [[label, now, mine]]) : 'mine')
  let note = {}

  const nameOf = (id) => personOf(id)?.name ?? ''
  const yes = (v) => t(v ? 'policy.on' : 'policy.off')
  const topOf = (c) => S.categories.find((p) => p.id === c.parent)
  const childrenOf = (id) => S.categories.filter((c) => (c.parent ?? null) === id)

  // ---------- saving ----------
  /** Saves with the `rev` it was opened with. When it changed meanwhile the person chooses. Gives the answer, 'now', or null when it failed. */
  async function saveOver(method, args, rows) {
    let out = await call(method, args)
    if (out?.conflict) {
      if (out.conflict.gone) throw new Error('error.gone')
      const chosen = await askConflict('', rows(out.conflict))
      if (!chosen) return null
      if (chosen === 'now') return 'now'
      out = await call(method, { ...args, force: true })
    }
    return out ?? {}
  }
  const wrongAt = (e, places) => { const key = /error\.[a-z_]+/.exec(String(e?.message ?? e))?.[0]; return places[key] ? { [places[key]]: t(key) } : null }
  const leaveAsk = () => confirmAsk(t('policy.leave_ask'), t('policy.leave_body'), t('policy.leave'), true)

  /** Rows that are put in order by dragging their handle, or with the arrow keys on it. `done(ids)` gets the new order. */
  function sortable(list, done) {
    const items = () => [...list.children].filter((x) => x.dataset.sort)
    const ids = () => items().map((x) => Number(x.dataset.sort))
    const move = (item, by) => {
      const all = items(), n = all.indexOf(item) + by
      if (n < 0 || n >= all.length) return
      const focus = document.activeElement
      by > 0 ? all[n].after(item) : all[n].before(item)
      focus?.focus()
      done(ids())
    }
    for (const item of items()) {
      const grip = item.querySelector('.grip')
      grip.addEventListener('keydown', (e) => { if (e.key === 'ArrowUp' || e.key === 'ArrowDown') { e.preventDefault(); move(item, e.key === 'ArrowUp' ? -1 : 1) } })
      grip.addEventListener('pointerdown', (e) => {
        if (e.button) return
        e.preventDefault()
        grip.focus()
        const start = ids().join()
        const first = items().find((x) => x !== item && item.compareDocumentPosition(x) & Node.DOCUMENT_POSITION_FOLLOWING) ?? null
        let from = e.clientY
        item.classList.add('dragged')
        const over = (m) => {
          if (!item.isConnected) return end()
          item.style.transform = `translateY(${m.clientY - from}px)`
          const all = items(), at = all.indexOf(item), box = item.getBoundingClientRect(), up = all[at - 1], down = all[at + 1]
          const shift = (act) => { const was = item.offsetTop; act(); from += item.offsetTop - was; item.style.transform = `translateY(${m.clientY - from}px)` }
          const middle = (x) => { const b = x.getBoundingClientRect(); return b.top + b.height / 2 }
          if (up && box.top < middle(up)) shift(() => up.before(item))
          else if (down && box.bottom > middle(down)) shift(() => down.after(item))
        }
        const end = () => {
          removeEventListener('pointermove', over)
          removeEventListener('pointerup', drop)
          removeEventListener('pointercancel', undo)
          removeEventListener('keydown', escape, true)
          item.classList.remove('dragged')
          item.style.transform = ''
        }
        const drop = () => { end(); if (item.isConnected && ids().join() !== start) done(ids()) }
        const undo = () => { end(); list.insertBefore(item, first) }
        const escape = (k) => { if (k.key === 'Escape') { k.stopPropagation(); undo() } }
        addEventListener('pointermove', over)
        addEventListener('pointerup', drop)
        addEventListener('pointercancel', undo)
        addEventListener('keydown', escape, true)
      })
    }
    return { move }
  }
  const grip = (name, id) => h('button', { class: 'grip', type: 'button', id, 'aria-label': t('policy.move', { name }), title: t('policy.move_hint') }, svg('grip', 14))
  const arrows = (item, mover, name, first, last, id) => h('span', { class: 'arrows' },
    icoBtn('up', t('policy.up', { name }), () => mover().move(item(), -1), { disabled: first, id: `${id}-up` }), icoBtn('down', t('policy.down', { name }), () => mover().move(item(), 1), { disabled: last, id: `${id}-down` }))

  // ---------- categories ----------
  /** What a category asks for, in a few words. */
  function summary(c) {
    return [c.limit_kind !== 'none' && t('limit.sum', { kind: t(`limit.${c.limit_kind}`), amount: money(c.limit) }), c.from && c.to && `${c.from}~${c.to}`, c.no_deduct && t('cat.no_deduct_short'), c.need_others && t('cat.others_short'), c.need_memo && t('cat.memo_short'),
      c.receipt !== 'common' && t(`cat.receipt_${c.receipt}`)].filter(Boolean)
  }
  async function turn(c, on) {
    try {
      const out = await saveOver('category.save', { id: c.id, rev: c.rev, on }, () => [[c.full, yes(!on), yes(on)]])
      if (out === 'now') say(t('said.nothing_changed'))
    } catch (e) { sayError(e) }
    await load()
  }
  const going = new Set()
  async function removeCategory(c) {
    if (going.has(c.id)) return
    going.add(c.id)
    try { await askRemove(c) } finally { going.delete(c.id) }
  }
  async function askRemove(c) {
    const own = childrenOf(c.id), uses = c.uses + own.reduce((n, x) => n + x.uses, 0)
    if (!(await confirmAsk(t('cat.delete_ask', { name: c.full }), [own.length && t('cat.delete_children', { n: own.length }), uses ? t('cat.delete_uses', { n: uses }) : t('cat.delete_unused')].filter(Boolean).join(' '), t('act.delete'), true))) return
    if (await run(() => call('category.delete', { id: c.id }).then(() => true))) say(t('cat.deleted', { name: c.full }))
  }
  function categoryRow(c, n, count, mover, item) {
    const own = childrenOf(c.id), parent = topOf(c), rules = summary(c)
    return h('div', { class: 'cat-row' + (c.on ? '' : ' off') },
      grip(c.full, `cat-grip-${c.id}`),
      toggle(c.on, t('cat.use', { name: c.full }), (on) => turn(c, on), { id: `cat-on-${c.id}`, disabled: parent && !parent.on, title: parent && !parent.on ? t('cat.parent_off') : null }),
      h('div', { class: 'cat-name' }, h('b', { class: 'cut', title: c.name }, c.name),
        own.length > 0 && h('button', { class: 'cat-fold', type: 'button', id: `cat-fold-${c.id}`, 'aria-expanded': String(!folded.has(c.id)), 'aria-label': t('cat.children_of', { name: c.name }), onclick: () => { folded.has(c.id) ? folded.delete(c.id) : folded.add(c.id); keep('folded', [...folded]); draw() } }, comma(own.length), svg(folded.has(c.id) ? 'down' : 'up', 13))),
      h('span', { class: 'cat-code num' + (c.code ? '' : ' hint'), title: t('col.code') }, c.code || c.code_used || t('act.none')),
      h('span', { class: 'cat-rules cut', title: rules.join(', ') }, rules.join(', ')),
      h('span', { class: 'cat-acts' },
        arrows(item, mover, c.name, n === 0, n === count - 1, `cat-${c.id}`),
        parent ? h('span', { class: 'cat-none' }) : icoBtn('plus', t('cat.add_child', { name: c.name }), () => categoryWindow(null, c), { id: `cat-add-${c.id}` }),
        icoBtn('gear', t('cat.settings', { name: c.full }), () => openCategory(c.id), { 'data-category': c.id, id: `cat-gear-${c.id}` }),
        icoBtn('trash', t('cat.delete', { name: c.full }), () => removeCategory(c), { id: `cat-delete-${c.id}` })))
  }
  function categoryList(parent) {
    const all = childrenOf(parent)
    const list = h('ul', { class: parent == null ? 'cats' : 'cats sub' })
    let mover
    all.forEach((c, n) => {
      const li = h('li', { 'data-sort': c.id })
      li.append(categoryRow(c, n, all.length, () => mover, () => li))
      if (childrenOf(c.id).length && !folded.has(c.id)) li.append(categoryList(c.id))
      list.append(li)
    })
    mover = sortable(list, (ids) => run(() => call('category.order', { parent, ids })))
    return list
  }
  function categories() {
    const checkCodes = S.settings.country === 'KR' && S.categories.some((c) => c.code) && !kept('codes_checked', false)
    return [
      head(t('policy.categories'), t('cat.hint'),
        btn([svg('plus', 15), t('act.add')], () => categoryWindow(null, null), 'fill', { id: 'category-add' }),
        fileButton(t('cat.csv_in'), '.csv,.txt', (files) => readCsv(files[0]), { id: 'category-csv-in' }),
        btn([svg('save', 15), t('cat.csv_out')], async () => { try { const { file } = await call('category.csv'); await saveFile(file) } catch (e) { sayError(e) } }, '', { id: 'category-csv-out' })),
      checkCodes && h('p', { class: 'p-note' }, h('span', {}, t('cat.check_codes')), link(t('cat.codes_checked'), () => { keep('codes_checked', true); draw() }, { id: 'codes-checked' })),
      S.categories.length ? [h('div', { class: 'cat-row cat-head', 'aria-hidden': 'true' }, h('span'), h('span'), h('span', {}, t('cat.name')), h('span', {}, t('col.code')), h('span', {}, t('cat.rules')), h('span')), categoryList(null)]
        : h('p', { class: 'p-empty' }, t('cat.none')),
    ]
  }

  const openCategory = (id) => { const c = categoryOf(id); return c ? categoryWindow(c, topOf(c)) : sayError(new Error('error.gone')) }
  /** The settings of a category. A new child begins with the rules of its parent. */
  function categoryWindow(c, parent) {
    const empty = { name: '', code: '', on: true, limit_kind: 'none', limit: null, from: '', to: '', no_deduct: false, need_others: false, need_memo: false, memo_hint: '', receipt: 'common' }
    let base, d, wrong = {}, saving = false
    const start = (from) => {
      base = from
      d = { name: from.name, code: from.code, limited: from.limit_kind !== 'none', limit_kind: from.limit_kind === 'none' ? 'each' : from.limit_kind, limit: from.limit == null ? '' : money(from.limit), timed: !!(from.from && from.to), from: from.from, to: from.to,
        no_deduct: from.no_deduct, need_others: from.need_others, need_memo: from.need_memo, memo_hint: from.memo_hint, receipt: from.receipt }
      first = JSON.stringify(d)
    }
    let first
    start(c ?? { ...empty, ...(parent && Object.fromEntries(RULES.map((k) => [k, parent[k]]))) })
    const own = c ? childrenOf(c.id) : []
    const read = () => ({ name: d.name.trim(), code: d.code.trim(), limit_kind: d.limited ? d.limit_kind : 'none', limit: d.limited ? readMoney(d.limit) : null, from: d.timed ? d.from : '', to: d.timed ? d.to : '', no_deduct: d.no_deduct, need_others: d.need_others, need_memo: d.need_memo, memo_hint: d.memo_hint.trim(), receipt: d.receipt })
    const labels = { name: 'cat.name', code: 'col.code', limit_kind: 'cat.limit_kind', limit: 'cat.limit', from: 'cat.from', to: 'cat.to', no_deduct: 'cat.no_deduct', need_others: 'cat.need_others', need_memo: 'cat.need_memo', memo_hint: 'cat.memo_hint', receipt: 'col.receipt', on: 'cat.on' }
    const show = (k, v) => (k === 'limit' ? money(v) : k === 'limit_kind' ? t(`limit.${v}`) : k === 'receipt' ? t(`receipt_rule.${v}`) : typeof v === 'boolean' ? yes(v) : v)
    function check(v) {
      if (!v.name) return { name: t('error.need_name') }
      if (d.limited && (v.limit == null || v.limit < 0)) return { limit: t('error.need_limit') }
      if (d.timed && (!v.from || !v.to || v.from === v.to)) return { from: t('error.need_hours') }
      return {}
    }
    const refuse = (at) => { wrong = at; w.draw(); byId(`c-${Object.keys(at)[0]}`)?.focus() }
    async function save(children) {
      if (saving) return
      const v = read()
      const bad = check(v)
      if (Object.keys(bad).length) return refuse(bad)
      const set = c ? Object.fromEntries(Object.entries(v).filter(([k, x]) => x !== base[k])) : { ...v, parent: parent?.id ?? null, on: true }
      if (c && !Object.keys(set).length && !children) return w.close()
      saving = true
      try {
        const out = await saveOver('category.save', { ...(c && { id: c.id, rev: base.rev }), ...set, ...(children && { ...Object.fromEntries(RULES.map((k) => [k, v[k]])), children: true }) },
          (x) => x.fields.filter((k) => labels[k]).map((k) => [t(labels[k]), show(k, x.now[k]), show(k, v[k] ?? base[k])]))
        saving = false
        if (!out) return
        await load()
        if (out === 'now') { const now = categoryOf(c.id); if (!now) return w.close(); start(now); wrong = {}; return w.draw() }
        if (parent && !c) folded.delete(parent.id)
        w.close()
        draw()
        say(t(children ? 'cat.saved_children' : 'said.saved', { n: own.length }))
      } catch (e) {
        saving = false
        const at = wrongAt(e, { 'error.need_name': 'name', 'error.same_name': 'name', 'error.need_limit': 'limit', 'error.need_hours': 'from' })
        at ? refuse(at) : sayError(e)
      }
    }
    const flag = (key, label, more, act) => field(label, h('div', { class: 'row' }, toggle(d[key], label, (v) => { d[key] = v; act?.(v); wrong = {}; w.draw() }, { id: `c-${key}` }), more))
    const text = (key, extra) => h('input', { type: 'text', id: `c-${key}`, value: d[key], 'aria-invalid': wrong[key] ? 'true' : null, oninput: (e) => { d[key] = e.target.value }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) { e.preventDefault(); save(false) } }, ...extra })
    const w = openWindow({ id: 'window-category', width: 480, leave: () => JSON.stringify(d) === first || leaveAsk(), draw: () => ({
      title: t(c ? 'cat.edit' : parent ? 'cat.new_child' : 'cat.new'),
      side: parent && [tag(parent.name), h('span', { class: 'gap' })],
      body: [h('p', { class: 'hint', style: 'margin-bottom:10px' }, t('cat.first')), h('div', { class: 'fields cat-fields' },
        field(t('cat.name'), text('name', { maxlength: 40, 'data-first': true }), { need: true, wrong: wrong.name }),
        field(t('col.code'), text('code', { maxlength: 20, placeholder: parent?.code_used ?? '' })),
        h('div', { class: 'apart' }),
        flag('limited', t('cat.limit'), d.limited && h('span', { class: 'hint' }, t('cat.limit_hint'))),
        d.limited && field(t('cat.limit_kind'), segment(d.limit_kind, ['each', 'day', 'month'].map((k) => [k, t(`limit.${k}`)]), (v) => { d.limit_kind = v; w.draw() }, t('cat.limit_kind'))),
        d.limited && field(t('cat.amount'), text('limit', { inputmode: 'decimal', class: 'num', style: 'text-align:right', placeholder: '0', onchange: (e) => { const n = readMoney(e.target.value); if (n != null) e.target.value = d.limit = money(n) } }), { need: true, wrong: wrong.limit }),
        flag('timed', t('cat.hours'), false, (on) => { if (on && !d.from && !d.to) { d.from = '09:00'; d.to = '18:00' } }),
        d.timed && field('', h('div', { class: 'row' }, h('input', { type: 'time', id: 'c-from', value: d.from, 'aria-label': t('cat.from'), 'aria-invalid': wrong.from ? 'true' : null, onchange: (e) => { d.from = e.target.value } }), '~', h('input', { type: 'time', id: 'c-to', value: d.to, 'aria-label': t('cat.to'), onchange: (e) => { d.to = e.target.value } })), { wrong: wrong.from }),
        flag('no_deduct', t('cat.no_deduct')), flag('need_others', t('cat.need_others')), flag('need_memo', t('cat.need_memo')),
        field(t('cat.memo_hint'), text('memo_hint', { maxlength: 100, placeholder: t('cat.memo_hint_example') })),
        field(t('col.receipt'), segment(d.receipt, ['common', 'need', 'none'].map((k) => [k, t(`receipt_rule.${k}`)]), (v) => { d.receipt = v; w.draw() }, t('col.receipt'))))],
      foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => w.ask(), 'bare'), own.length > 0 && btn(t('cat.apply_children'), () => save(true), 'line', { id: 'category-children' }), btn(t('act.apply'), () => save(false), 'fill', { id: 'category-save' })],
    }) })
    return w
  }

  async function readCsv(file) {
    const { rows, errors } = await call('category.csv_read', { name: file.name, ...(file.path ? { path: file.path } : { b64: file.b64 }) })
    const work = rows.filter((r) => r.what !== 'same')
    const w = openWindow({ id: 'window-category-csv', width: 720, draw: () => ({
      title: t('cat.csv_title'),
      side: [h('span', { class: 'hint cut' }, file.name), h('span', { class: 'gap' })],
      alerts: errors.length > 0 && h('div', { class: 'alert' }, h('span', { class: 'mark', 'aria-hidden': 'true' }, '!'), h('div', {}, t('cat.csv_wrong', { n: errors.length }), h('ul', { class: 'csv-errors' }, errors.map((e) => h('li', {}, t('cat.csv_line', { n: e.line, why: t(e.key) })))))),
      body: rows.length ? h('table', { class: 'csv-rows' }, h('thead', {}, h('tr', {}, h('th', { style: 'width:44px' }, t('table.no')), h('th', { style: 'width:92px' }, t('cat.csv_what')), h('th', {}, t('cat.name')), h('th', { style: 'width:80px' }, t('col.code')), h('th', {}, t('cat.rules')))),
        h('tbody', {}, rows.map((r) => { const rules = summary({ ...r, limit_kind: r.limit_kind ?? 'none', receipt: r.receipt ?? 'common' }).join(', '); return h('tr', { class: r.what === 'same' ? 'dim' : null }, h('td', { class: 'num hint' }, r.line), h('td', {}, tag(t(`cat.what_${r.what}`), { new: 'good', change: 'odd' }[r.what])), h('td', { title: r.name }, r.name), h('td', { class: 'num' }, r.code), h('td', { class: 'hint', title: rules }, rules)) })))
        : h('p', { class: 'p-empty' }, t('cat.csv_none')),
      foot: [h('span', { class: 'hint' }, t('cat.csv_hint')), h('span', { class: 'gap' }), btn(t('act.cancel'), () => w.close(), 'bare'), btn(t(errors.length ? 'cat.csv_rest' : 'cat.csv_save', { n: work.length }), async () => {
        const out = await run(() => call('category.csv_save', { rows }))
        if (!out) return
        w.close()
        say(t('cat.csv_done', { n: out.n }))
      }, 'fill', { id: 'csv-save', disabled: !work.length })],
    }) })
  }

  // ---------- the rules out of a text ----------
  function changeText(field, v) {
    if (v == null || v === '') return t('act.none')
    const [group, part] = field.split('.')
    if (typeof v === 'object') return v.on === false ? yes(false) : [v.amount != null && money(v.amount), v.days != null && t('policy.days_n', { n: v.days }), v.weekdays && t('policy.weekdays_short')].filter(Boolean).join(', ') || yes(!!v.on)
    if (field === 'limit' || part === 'amount') return money(Number(v))
    if (field === 'limit_kind') return t(`limit.${v}`)
    if (field === 'receipt') return t(`receipt_rule.${v}`)
    if (typeof v === 'boolean') return yes(v)
    if (part === 'days') return t('policy.days_n', { n: Number(v) })
    return ['max', 'receipt_min', 'guest_year'].includes(group) && typeof v === 'number' ? money(v) : String(v)
  }
  const CHANGE = { limit: 'cat.limit', limit_kind: 'cat.limit_kind', from: 'cat.from', to: 'cat.to', hours: 'cat.hours', no_deduct: 'cat.no_deduct', need_others: 'cat.need_others', need_memo: 'cat.need_memo', memo_hint: 'cat.memo_hint', receipt: 'col.receipt', code: 'col.code' }
  const changeLabel = (field) => { const [group, part] = field.split('.'); return CHANGE[field] ? t(CHANGE[field]) : typeof raw(`policy.${group}`) === 'string' ? t(`policy.${group}`) + (part === 'weekdays' ? ` (${t('policy.weekdays_short')})` : '') : field }
  function readPolicy() {
    let text = '', changes = null, off = new Set(), busy = false, wrong = '', turnNo = 0
    const read = async () => {
      if (busy || !text.trim()) return
      busy = true
      wrong = ''
      const mine = ++turnNo
      w.draw()
      try {
        const out = await call('policy.read', { text })
        if (mine !== turnNo) return
        changes = out.changes
        off = new Set()
      } catch (e) { if (mine === turnNo) wrong = errorText(e) }
      if (mine !== turnNo) return
      busy = false
      if (windows.includes(w)) w.draw()
    }
    // A limit says nothing without its kind, nor the first hour without the last.
    const together = (n) => { const c = changes[n], pair = { limit: 'limit_kind', limit_kind: 'limit', from: 'to', to: 'from' }[c.field]; return [n, changes.findIndex((x) => pair && x.category === c.category && x.field === pair)].filter((k) => k >= 0) }
    const apply = async () => {
      const chosen = changes.filter((_, n) => !off.has(n))
      const out = await run(() => call('policy.apply', { changes: chosen }))
      if (!out) return
      w.close()
      say(t('policy.applied', { n: out.n ?? chosen.length }))
    }
    const w = openWindow({ id: 'window-policy-read', width: 760, closed: () => { turnNo++ }, leave: () => (!text.trim() || leaveAsk()), draw: () => ({
      title: t('policy.read'),
      alerts: wrong && h('div', { class: 'alert', role: 'alert' }, h('span', { class: 'mark', 'aria-hidden': 'true' }, '!'), wrong),
      body: !changes ? [h('p', { class: 'hint', id: 'policy-text-hint', style: 'margin-bottom:8px' }, t('policy.read_hint')), h('textarea', { id: 'policy-text', class: 'policy-text', maxlength: 20000, 'data-first': true, 'aria-label': t('policy.read_label'), placeholder: t('policy.read_example'), readOnly: busy, value: text, oninput: (e) => { text = e.target.value; byId('policy-read-go').disabled = !text.trim() } })]
        : changes.length ? h('ul', { class: 'changes' }, changes.map((c, n) => h('li', { class: off.has(n) ? 'dim' : null },
          toggle(!off.has(n), t('policy.take', { name: `${c.name || t('policy.common')} ${changeLabel(c.field)}` }), (on) => { for (const k of together(n)) on ? off.delete(k) : off.add(k); w.draw() }, { id: `change-${n}` }),
          h('div', { class: 'change' }, h('div', { class: 'change-what' }, h('b', {}, c.category ? categoryOf(c.category)?.full ?? c.name : t('policy.common')), h('span', { class: 'hint' }, changeLabel(c.field)), h('span', { class: 'change-to' }, h('span', { class: 'hint num' }, changeText(c.field, c.now)), h('span', { 'aria-label': t('policy.becomes') }, '→'), h('b', { class: 'num' }, changeText(c.field, c.next)))),
            c.quote && h('q', {}, c.quote)))))
          : h('p', { class: 'p-empty' }, t('policy.read_same')),
      foot: changes ? [btn(t('table.back'), () => { changes = null; w.draw() }, 'bare', { id: 'policy-back' }), h('span', { class: 'gap' }), btn(t('policy.apply_n', { n: changes.length - off.size }), apply, 'fill', { id: 'policy-apply', disabled: changes.length === off.size })]
        : [h('span', { class: 'hint' }, busy ? t('policy.reading') : t('policy.read_safe')), h('span', { class: 'gap' }), wrong && btn(t('policy.by_hand'), () => { w.close(); openPolicy('categories') }, '', { id: 'policy-by-hand' }), btn(t('act.cancel'), () => { if (!busy) return w.ask(); turnNo++; busy = false; w.draw() }, 'bare'), btn([busy ? spin() : svg('spark', 15), t('policy.read_go')], read, 'ai', { id: 'policy-read-go', disabled: busy || !text.trim() })],
    }) })
  }

  // ---------- what holds for all ----------
  const pickPolicy = (key) => S.policy[key] ?? {}
  // A field is left by pressing something else: drawing before the finger is up would take that thing away from under it.
  let held = false
  addEventListener('pointerdown', () => { held = true }, true)
  for (const k of ['pointerup', 'pointercancel']) addEventListener(k, () => { held = false }, true)
  const released = () => (held ? new Promise((done) => addEventListener('pointerup', () => setTimeout(done), { once: true })) : Promise.resolve())
  let line = Promise.resolve()
  const savePolicy = (key, value) => (line = line.then(() => putPolicy(key, value)))
  async function putPolicy(key, value) {
    const show = (v) => changeText(key, v)
    try {
      // Changed under the hand of who was typing: an old `rev` makes the server say what it is now.
      const rev = key in began && !same(began[key], S.policy[key]) ? 0 : S.policy.rev
      const out = await saveOver('policy.save', { rev, [key]: value }, (x) => [[t(`policy.${key}`), show(x.now[key] ?? x.now), show(value)]])
      if (!out) return draw()
      forget(key)
      note = {}
      await load()
      if (out !== 'now') say(t('said.saved'))
    } catch (e) {
      const at = wrongAt(e, { 'error.need_limit': key, 'error.need_days': key, 'error.need_amount': key, 'error.bad_amount': key })
      if (at) { note = at; draw() } else { sayError(e); draw() }
    }
  }
  /** One rule: a switch, and a number that must be there before it can be on. */
  function ruleRow(key, unit) {
    const v = pickPolicy(key), asked = key in typed
    const shown = asked ? typed[key] : unit === 'days' ? v.days ?? '' : v.amount == null ? '' : money(v.amount)
    const need = t(unit === 'days' ? 'error.need_days' : 'error.need_limit')
    const readIt = (text) => { if (unit !== 'days') { const n = readMoney(text); return n != null && n >= 0 ? n : null } const n = Number(String(text).normalize('NFKC').trim()); return String(text).trim() && Number.isInteger(n) && n >= 1 && n <= 365 ? n : null }
    const value = (n) => ({ ...v, on: true, [unit]: n })
    const commit = (text) => {
      if (!(key in typed)) return
      const n = readIt(text)
      if (n == null) { typing(key, v, text); note = { [key]: need }; return draw() }
      if (v.on && n === v[unit]) { forget(key); note = {}; return draw() }
      savePolicy(key, value(n))
    }
    const flip = (on) => {
      note = {}
      if (!on) { forget(key); return v.on ? savePolicy(key, { ...v, on: false }) : draw() }
      if (!unit) return savePolicy(key, { ...v, on: true })
      if (v[unit] != null) return savePolicy(key, value(v[unit]))
      typing(key, v, '')
      draw()
      byId(`p-${key}`).focus()
    }
    return h('div', { class: 'p-rule' }, h('div', { class: 'p-what' }, h('b', { id: `l-${key}` }, t(`policy.${key}`)), h('p', { class: 'hint' }, t(`policy.${key}_hint`))),
      h('div', { class: 'p-value' }, unit && (v.on || asked) && h('div', { class: 'p-number' },
        h('input', { type: 'text', inputmode: 'numeric', id: `p-${key}`, class: 'num', value: shown, 'aria-labelledby': `l-${key}`, 'aria-invalid': note[key] ? 'true' : null, oninput: (e) => typing(key, v, e.target.value), onblur: async (e) => { if (drawing || !(key in typed) || (typed[key] === '' && !v.on)) return; const text = e.target.value; await released(); commit(text) }, onkeydown: (e) => {
          if (e.key === 'Enter' && asked) { e.preventDefault(); e.target.blur() }
          if (e.key === 'Escape') { forget(key); note = {}; draw() }
        } }), h('span', { class: 'hint' }, unit === 'days' ? t('policy.days') : baseCurrency())),
      toggle(v.on || asked, t(`policy.${key}`), flip, { id: `on-${key}` })),
      unit === 'days' && v.on && h('label', { class: 'p-week' }, h('input', { type: 'checkbox', id: `week-${key}`, checked: v.weekdays, onchange: (e) => savePolicy(key, { ...v, weekdays: e.target.checked }) }), t('policy.weekdays')),
      note[key] && h('p', { class: 'wrong', role: 'alert' }, note[key]))
  }
  async function saveBooks(set) {
    if (await run(() => call('settings.save', set).then(() => true))) { forget('vat_rate'); draw(); say(t('said.saved')) }
  }
  function common() {
    const s = S.settings
    return [head(t('policy.common'), t('policy.common_hint')),
      h('div', { class: 'p-box' }, ruleRow('max', 'amount'), ruleRow('receipt_min', 'amount'), ruleRow('real_receipt'), ruleRow('guest_year', 'amount')),
      h('h3', { class: 'p-sub' }, t('books.title')),
      h('div', { class: 'p-box' },
        h('div', { class: 'p-rule' }, h('div', { class: 'p-what' }, h('b', { id: 'l-base' }, t('books.currency')), h('p', { class: 'hint' }, t(s.base_locked ? 'error.base_locked' : 'books.currency_hint'))),
          h('div', { class: 'p-value' }, select(s.base_currency, s.currencies.map((c) => [c.code, c.code]), (v) => saveBooks({ base_currency: v }), { id: 'base-currency', 'aria-labelledby': 'l-base', disabled: s.base_locked }))),
        h('div', { class: 'p-rule' }, h('div', { class: 'p-what' }, h('b', { id: 'l-vat' }, t('books.vat')), h('p', { class: 'hint' }, t('books.vat_hint'))),
          h('div', { class: 'p-value' }, h('div', { class: 'p-number' }, h('input', { type: 'text', inputmode: 'decimal', id: 'vat-rate', class: 'num', value: typed.vat_rate ?? s.vat_rate, 'aria-labelledby': 'l-vat', 'aria-invalid': note.vat_rate ? 'true' : null, oninput: (e) => typing('vat_rate', s.vat_rate, e.target.value), onkeydown: (e) => { if (e.key === 'Enter') e.target.blur() }, onblur: async (e) => {
            if (drawing || !('vat_rate' in typed)) return
            const written = e.target.value
            await released()
            const text = written.normalize('NFKC').replace(',', '.').replace('%', '').trim(), n = Number(text)
            if (!text || !Number.isInteger(n) || n < 0 || n > 50) { note = { vat_rate: t('error.bad_vat_rate') }; return draw() }
            note = {}
            const stays = n === S.settings.vat_rate ? 'now' : await whichStays('vat_rate', S.settings.vat_rate, t('books.vat'), n)
            if (!stays) return byId('vat-rate')?.focus()
            if (stays === 'now') { forget('vat_rate'); return draw() }
            saveBooks({ vat_rate: n })
          } }), h('span', { class: 'hint' }, '%'))), note.vat_rate && h('p', { class: 'wrong', role: 'alert' }, note.vat_rate)))]
  }
  const block = () => [head(t('policy.block'), t('policy.block_hint')), h('div', { class: 'p-box' }, ruleRow('block_no_category'), ruleRow('block_violation'), ruleRow('expiry', 'days'), ruleRow('expiry_returned', 'days'), ruleRow('block_new_after_return'))]

  // ---------- what is filled in by itself ----------
  function auto() {
    return [head(t('policy.auto'), t('auto.hint'), btn([svg('plus', 15), t('act.add')], () => autoWindow(), 'fill', { id: 'auto-add' })),
      S.rules.length ? h('ul', { class: 'p-list' }, S.rules.map((r) => h('li', { class: 'p-item' }, h('div', { class: 'p-main' }, h('b', { class: 'cut' }, r.shop), h('span', { class: 'hint cut' }, [categoryOf(r.category)?.full, r.memo].filter(Boolean).join(', ') || t('act.none'))),
        icoBtn('pen', t('auto.edit', { name: r.shop }), () => autoWindow(r), { id: `auto-edit-${r.id}` }),
        icoBtn('trash', t('auto.delete', { name: r.shop }), async () => {
          if (!(await run(() => call('rule.delete', { id: r.id }).then(() => true)))) return
          say(t('auto.deleted', { name: r.shop }), { act: [t('act.undo'), () => run(() => call('rule.save', { shop: r.shop, category: r.category, memo: r.memo }))] })
        }, { id: `auto-delete-${r.id}` })))) : h('div', { class: 'p-empty' }, h('b', {}, t('auto.none')), h('p', { class: 'hint' }, t('auto.none_hint')))]
  }
  function autoWindow(rule) {
    const d = { shop: rule?.shop ?? '', category: String(rule?.category ?? ''), memo: rule?.memo ?? '', existing: false }
    const first = JSON.stringify(d)
    let wrong = {}, there = null, timer, turnNo = 0
    const look = () => {
      clearTimeout(timer)
      const mine = ++turnNo
      timer = setTimeout(async () => {
        if (!d.shop.trim()) return
        try { const { existing } = await call('expense.preview', { shop: d.shop.trim(), category: d.category ? Number(d.category) : null, memo: d.memo }); if (mine === turnNo && windows.includes(w)) { there = existing ?? null; w.draw() } } catch (e) { console.warn(e) }
      }, 300)
    }
    const save = async () => {
      wrong = !d.shop.trim() ? { shop: t('error.need_shop') } : !d.category && !d.memo.trim() ? { category: t('auto.need_one') } : {}
      if (Object.keys(wrong).length) { w.draw(); return byId(`a-${Object.keys(wrong)[0]}`).focus() }
      const set = await overChanges(rule, S.rules.find((r) => r.id === rule?.id), { shop: d.shop.trim(), category: d.category ? Number(d.category) : null, memo: d.memo.trim() }, { shop: t('col.shop'), category: t('col.category'), memo: t('col.memo') }, (k, v) => (k === 'category' ? categoryOf(v)?.full : v))
      if (!set) return
      if (set === 'now') return w.close()
      const out = await run(() => call('rule.save', { ...(rule && { id: rule.id }), ...set, ...(d.existing && { existing: true }) }))
      if (!out) return
      w.close()
      say(out.filled ? t('auto.filled', { n: out.filled }) : t('said.saved'))
    }
    const w = openWindow({ id: 'window-auto', width: 480, closed: () => clearTimeout(timer), leave: () => JSON.stringify(d) === first || leaveAsk(), draw: () => ({
      title: t(rule ? 'auto.edit_title' : 'auto.new'),
      body: h('div', { class: 'fields' },
        field(t('col.shop'), h('input', { type: 'text', id: 'a-shop', maxlength: 100, value: d.shop, 'data-first': true, 'aria-invalid': wrong.shop ? 'true' : null, oninput: (e) => { d.shop = e.target.value; look() } }), { need: true, wrong: wrong.shop }),
        field(t('col.category'), select(d.category, [['', t('act.none')], ...S.categories.filter((c) => c.on || String(c.id) === d.category).map((c) => [String(c.id), c.full])], (v) => { d.category = v; look() }, { id: 'a-category' }), { wrong: wrong.category }),
        field(t('col.memo'), h('input', { type: 'text', id: 'a-memo', maxlength: 200, value: d.memo, oninput: (e) => { d.memo = e.target.value } })),
        there !== 0 && h('label', { class: 'p-check' }, h('input', { type: 'checkbox', id: 'a-existing', checked: d.existing, onchange: (e) => { d.existing = e.target.checked } }), t(there == null ? 'auto.existing' : 'auto.existing_n', { n: there })),
        h('p', { class: 'hint' }, t('auto.existing_hint'))),
      foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => w.ask(), 'bare'), btn(t('act.save'), save, 'fill', { id: 'auto-save' })],
    }) })
    if (rule) look()
  }

  // ---------- the report's own fields and its title ----------
  const outward = (form) => TOKENS.reduce((s, k) => s.replaceAll(`{${k}}`, `{${t(`fields.token_${k}`)}}`), form)
  const inward = (text) => TOKENS.reduce((s, k) => s.replaceAll(`{${t(`fields.token_${k}`)}}`, `{${k}}`), text)
  function titleSample(form) {
    const month = S.today.slice(0, 7)
    const values = { submitter: me()?.name ?? '', from: `${month}-01`, to: S.today, month }
    return [...TOKENS.reduce((s, k) => s.replaceAll(`{${k}}`, values[k]), form)].slice(0, 100).join('')
  }
  function form() {
    const now = typed.title ?? outward(S.settings.title_form)
    const sample = h('p', { class: 'hint', id: 'title-sample' }, t('fields.title_sample', { title: titleSample(inward(now)) }))
    const saveIt = btn(t('act.save'), async () => { const text = inward(byId('title-form').value).trim(); if (!text) { note = { title: t('error.need_title') }; return draw() } note = {}; const stays = await whichStays('title', S.settings.title_form, t('fields.title'), text); if (!stays) return; if (stays === 'now') { forget('title'); return draw() } if (await run(() => call('settings.save', { title_form: text }).then(() => true))) { forget('title'); draw(); say(t('said.saved')) } }, 'line', { id: 'title-save', disabled: now === outward(S.settings.title_form) })
    const changed = () => { typing('title', S.settings.title_form, input.value); sample.textContent = t('fields.title_sample', { title: titleSample(inward(input.value)) }); saveIt.disabled = input.value === outward(S.settings.title_form) }
    const input = h('input', { type: 'text', id: 'title-form', maxlength: 200, value: now, 'aria-label': t('fields.title'), 'aria-invalid': note.title ? 'true' : null, oninput: changed, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) saveIt.click() } })
    const rows = S.fields, list = h('ul', { class: 'p-list' })
    let mover
    rows.forEach((f, n) => {
      const li = h('li', { class: 'p-item', 'data-sort': f.kind === 'long' ? null : f.id })
      const movable = rows.filter((x) => x.kind !== 'long')
      li.append(f.kind === 'long' ? h('span', { class: 'grip-none' }) : grip(f.label, `field-grip-${f.id}`), h('div', { class: 'p-main' }, h('span', { class: 'row' }, h('b', { class: 'cut' }, f.label), f.required && tag(t('fields.required'), 'bad')), h('span', { class: 'hint cut' }, [t(`fields.kind_${f.kind}`), f.kind === 'choice' && f.options.join(', '), f.hint, f.initial && t('fields.initial_is', { value: f.initial })].filter(Boolean).join(' · '))),
        ...[f.kind !== 'long' && arrows(() => li, () => mover, f.label, n === 0, n === movable.length - 1, `field-${f.id}`),
          icoBtn('pen', t('fields.edit', { name: f.label }), () => fieldWindow(f), { id: `field-edit-${f.id}` }),
          icoBtn('trash', t('fields.delete', { name: f.label }), async () => { if (await confirmAsk(t('fields.delete_ask', { name: f.label }), t('fields.delete_body'), t('act.delete'), true)) run(() => call('field.delete', { id: f.id })) }, { id: `field-delete-${f.id}` })].filter(Boolean))
      list.append(li)
    })
    mover = sortable({ get children() { return [...list.children].filter((x) => x.dataset.sort) }, insertBefore: (a, b) => list.insertBefore(a, b ?? list.querySelector('li:not([data-sort])')) }, (ids) => run(() => call('field.order', { ids: [...ids, ...rows.filter((f) => f.kind === 'long').map((f) => f.id)] })))
    return [head(t('policy.form'), null),
      h('h3', { class: 'p-sub' }, t('fields.title')),
      h('p', { class: 'hint' }, t('fields.title_hint')),
      h('div', { class: 'title-form' }, input, saveIt),
      note.title && h('p', { class: 'wrong', role: 'alert' }, note.title),
      h('div', { class: 'tokens' }, TOKENS.map((k) => h('button', { class: 'pill', type: 'button', id: `token-${k}`, onclick: () => { const text = `{${t(`fields.token_${k}`)}}`, at = input.selectionStart ?? input.value.length; input.setRangeText(text, at, input.selectionEnd ?? at, 'end'); changed(); input.focus() } }, svg('plus', 12), t(`fields.token_${k}`)))),
      sample,
      h('div', { class: 'p-subhead' }, h('h3', { class: 'p-sub' }, t('fields.list')), btn([svg('plus', 15), t('fields.add')], () => fieldWindow(), 'line', { id: 'field-add' })),
      h('p', { class: 'hint' }, t('fields.hint')),
      rows.length ? list : h('p', { class: 'p-empty' }, t('fields.none'))]
  }
  function fieldWindow(f) {
    const d = { label: f?.label ?? '', kind: f?.kind ?? 'text', required: f?.required ?? false, hint: f?.hint ?? '', options: (f?.options ?? []).join('\n'), initial: f?.initial ?? '' }
    const first = JSON.stringify(d), other = S.fields.some((x) => x.kind === 'long' && x.id !== f?.id)
    let wrong = {}
    const choices = () => [['', t('act.none')], ...options().map((x) => [x, x])].map(([value, text]) => h('option', { value }, text))
    const options = () => [...new Set(d.options.split('\n').map((x) => x.trim()).filter(Boolean))]
    const save = async () => {
      wrong = !d.label.trim() ? { label: t('error.need_name') } : d.kind === 'choice' && !options().length ? { options: t('error.need_options') } : {}
      if (Object.keys(wrong).length) { w.draw(); return byId(`d-${Object.keys(wrong)[0]}`).focus() }
      try {
        const mine = { label: d.label.trim(), kind: d.kind, required: d.required, hint: d.hint.trim(), options: d.kind === 'choice' ? options() : [], initial: d.required ? '' : d.kind === 'choice' && !options().includes(d.initial) ? '' : d.initial.trim() }
        const set = await overChanges(f, S.fields.find((x) => x.id === f?.id), mine, { label: t('fields.label'), kind: t('fields.kind'), required: t('fields.required'), hint: t('fields.hint_label'), options: t('fields.options'), initial: t('fields.initial') }, (k, v) => (k === 'kind' ? t(`fields.kind_${v}`) : k === 'options' ? v.join(', ') : typeof v === 'boolean' ? yes(v) : v))
        if (!set) return
        if (set === 'now') return w.close()
        await call('field.save', { ...(f && { id: f.id }), ...set })
        await load()
        w.close()
        say(t('said.saved'))
      } catch (e) { const at = wrongAt(e, { 'error.need_name': 'label', 'error.same_name': 'label', 'error.need_options': 'options', 'error.bad_date': 'initial', 'error.one_long': 'kind', 'error.required_initial': 'initial' }); if (at) { wrong = at; w.draw() } else sayError(e) }
    }
    const set = (key) => (e) => { d[key] = e.target.value }
    const w = openWindow({ id: 'window-field', width: 480, leave: () => JSON.stringify(d) === first || leaveAsk(), draw: () => ({
      title: t(f ? 'fields.edit_title' : 'fields.new'),
      body: h('div', { class: 'fields' },
        field(t('fields.label'), h('input', { type: 'text', id: 'd-label', maxlength: 40, value: d.label, 'data-first': true, 'aria-invalid': wrong.label ? 'true' : null, oninput: set('label') }), { need: true, wrong: wrong.label }),
        field(t('fields.kind'), select(d.kind, ['text', 'choice', 'date', ...(other ? [] : ['long'])].map((k) => [k, t(`fields.kind_${k}`)]), (v) => { if ((v === 'date') !== (d.kind === 'date')) d.initial = ''; d.kind = v; w.draw() }, { id: 'd-kind' }), { wrong: wrong.kind }),
        d.kind === 'choice' && field(t('fields.options'), h('textarea', { id: 'd-options', maxlength: 2000, placeholder: t('fields.options_hint'), 'aria-invalid': wrong.options ? 'true' : null, value: d.options, oninput: (e) => { d.options = e.target.value; const pick = byId('d-initial'); if (pick) { pick.replaceChildren(...choices()); pick.value = options().includes(d.initial) ? d.initial : '' } } }), { need: true, wrong: wrong.options }),
        field(t('fields.hint_label'), h('input', { type: 'text', id: 'd-hint', maxlength: 100, value: d.hint, oninput: set('hint') })),
        field(t('fields.required'), h('div', { class: 'row' }, toggle(d.required, t('fields.required'), (v) => { d.required = v; w.draw() }, { id: 'd-required' }), d.required && h('span', { class: 'hint' }, t('error.required_initial')))),
        !d.required && field(t('fields.initial'), d.kind === 'choice' ? select(d.initial, [['', t('act.none')], ...options().map((x) => [x, x])], (v) => { d.initial = v }, { id: 'd-initial' })
          : d.kind === 'long' ? h('textarea', { id: 'd-initial', maxlength: 1000, value: d.initial, oninput: set('initial') }) : d.kind === 'date' ? dated({ id: 'd-initial', value: d.initial, oninput: set('initial') }) : h('input', { type: 'text', id: 'd-initial', maxlength: 200, value: d.initial, oninput: set('initial') }), { wrong: wrong.initial })),
      foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => w.ask(), 'bare'), btn(t('act.save'), save, 'fill', { id: 'field-save' })],
    }) })
  }

  // ---------- people and cards ----------
  function people() {
    const mine = me(), others = S.people.filter((p) => !p.me && !p.hidden)
    const saveMe = async () => {
      const name = byId('my-name').value.trim(), team = byId('my-team').value.trim()
      if (!name) { note = { me: t('error.need_name') }; return draw() }
      note = {}
      const now = me(), was = { name: began.me ?? now.name, team: began.team ?? now.team }
      const mine = await overChanges(was, now, { name, team }, { name: t('people.name'), team: t('people.team') })
      if (!mine) return
      if (mine === 'now' || (await savePerson({ id: now.id, rev: now.rev, ...mine, inside: true }))) { forget('me', 'team'); draw() }
    }
    const typingMe = (key, saved) => (e) => { typing(key, saved, e.target.value); byId('me-save').disabled = false }
    return [head(t('policy.people'), null),
      h('h3', { class: 'p-sub' }, t('people.me')),
      h('div', { class: 'me-form' }, h('input', { type: 'text', id: 'my-name', maxlength: 40, value: typed.me ?? mine?.name ?? '', 'aria-label': t('people.my_name'), 'aria-invalid': note.me ? 'true' : null, oninput: typingMe('me', mine?.name), onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) saveMe() } }),
        h('input', { type: 'text', id: 'my-team', maxlength: 40, value: typed.team ?? mine?.team ?? '', 'aria-label': t('people.team'), placeholder: t('people.team'), oninput: typingMe('team', mine?.team) }), btn(t('act.save'), saveMe, 'line', { id: 'me-save', disabled: !('me' in typed || 'team' in typed) })),
      note.me && h('p', { class: 'wrong', role: 'alert' }, note.me),
      h('div', { class: 'p-subhead' }, h('h3', { class: 'p-sub' }, t('people.list')), btn([svg('plus', 15), t('people.add')], () => personWindow(), 'line', { id: 'person-add' })),
      others.length ? h('ul', { class: 'p-list' }, others.map((p) => h('li', { class: 'p-item' }, h('div', { class: 'p-main one' }, h('b', { class: 'cut' }, p.name), tag(t(p.inside ? 'people.inside' : 'people.outside'), p.inside ? '' : 'odd'), h('span', { class: 'hint cut' }, p.team)),
        icoBtn('pen', t('people.edit', { name: p.name }), () => personWindow(p), { id: `person-edit-${p.id}` }),
        icoBtn('trash', t('people.delete', { name: p.name }), async () => { if (await confirmAsk(t('people.delete_ask', { name: p.name }), t(p.uses ? 'people.delete_used' : 'people.delete_body'), t('act.delete'), true)) run(() => call('person.delete', { id: p.id })) }, { id: `person-delete-${p.id}` }))))
        : h('p', { class: 'p-empty' }, t('people.none')),
      h('div', { class: 'p-subhead' }, h('h3', { class: 'p-sub' }, t('wallet.list')), btn([svg('plus', 15), t('wallet.add')], () => walletWindow(), 'line', { id: 'wallet-add' })),
      h('p', { class: 'hint' }, t('wallet.hint')),
      S.cards.length ? h('ul', { class: 'p-list' }, S.cards.map((c) => h('li', { class: 'p-item' }, methodArt(c.kind), h('div', { class: 'p-main one' }, h('b', { class: 'cut' }, `${c.name} ${c.last4}`.trim()), h('span', { class: 'hint cut' }, [t(`method.${c.kind}`), nameOf(c.person)].filter(Boolean).join(', '))),
        icoBtn('pen', t('wallet.edit', { name: `${c.name} ${c.last4}` }), () => walletWindow(c), { id: `wallet-edit-${c.last4}` }),
        icoBtn('trash', t('wallet.delete', { name: `${c.name} ${c.last4}` }), async () => {
          if (!(await run(() => call('wallet.delete', { last4: c.last4 }).then(() => true)))) return
          say(t('wallet.deleted', { name: `${c.name} ${c.last4}` }), { act: [t('act.undo'), () => run(() => call('wallet.save', { last4: c.last4, name: c.name, kind: c.kind, person: c.person }))] })
        }, { id: `wallet-delete-${c.last4}` })))) : h('p', { class: 'p-empty' }, t('wallet.none'))]
  }
  async function savePerson(p) {
    const done = await run(() => call('person.save', p))
    if (done) say(t('said.saved'))
    return done
  }
  function personWindow(p) {
    const d = { name: p?.name ?? '', team: p?.team ?? '', inside: p?.inside ?? true }, first = JSON.stringify(d)
    let wrong = ''
    const save = async () => {
      wrong = d.name.trim() ? '' : t('error.need_name')
      if (wrong) { w.draw(); return byId('n-name').focus() }
      const set = await overChanges(p, personOf(p?.id), { name: d.name.trim(), team: d.team.trim(), inside: d.inside }, { name: t('people.name'), team: t('people.team'), inside: t('people.side') }, (k, v) => (k === 'inside' ? t(v ? 'people.inside' : 'people.outside') : v))
      if (!set) return
      if (set === 'now' || (await savePerson({ ...(p && { id: p.id, rev: p.rev }), ...set }))) w.close()
    }
    const enter = (e) => { if (e.key === 'Enter' && !e.isComposing && e.keyCode !== 229) save() }
    const w = openWindow({ id: 'window-person', width: 420, leave: () => JSON.stringify(d) === first || leaveAsk(), draw: () => ({
      title: t(p ? 'people.edit_title' : 'people.add'),
      body: h('div', { class: 'fields' }, field(t('people.name'), h('input', { type: 'text', id: 'n-name', maxlength: 40, value: d.name, 'data-first': true, 'aria-invalid': wrong ? 'true' : null, oninput: (e) => { d.name = e.target.value }, onkeydown: enter }), { need: true, wrong }),
        field(t('people.team'), h('input', { type: 'text', id: 'n-team', maxlength: 40, value: d.team, oninput: (e) => { d.team = e.target.value }, onkeydown: enter })),
        field(t('people.side'), segment(d.inside ? 'in' : 'out', [['in', t('people.inside')], ['out', t('people.outside')]], (v) => { d.inside = v === 'in'; w.draw() }, t('people.side')))),
      foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => w.ask(), 'bare'), btn(t('act.save'), save, 'fill', { id: 'person-save' })],
    }) })
  }
  function walletWindow(c) {
    const d = { last4: c?.last4 ?? '', name: c?.name ?? '', kind: c?.kind ?? 'personal_corp', person: String(c?.person ?? me()?.id ?? '') }, first = JSON.stringify(d)
    let wrong = ''
    const save = async () => {
      wrong = !/^\d{4}$/.test(d.last4) ? t('wallet.need_digits') : !c && S.cards.some((x) => x.last4 === d.last4) ? t('wallet.same') : ''
      if (wrong) { w.draw(); return byId('w-last4').focus() }
      const set = await overChanges(c, S.cards.find((x) => x.last4 === c?.last4), { name: d.name.trim(), kind: d.kind, person: d.person ? Number(d.person) : null }, { name: t('wallet.name'), kind: t('col.card_kind'), person: t('col.person') }, (k, v) => (k === 'kind' ? t(`method.${v}`) : k === 'person' ? nameOf(v) : v))
      if (!set) return
      if (set === 'now') return w.close()
      if (await run(() => call('wallet.save', { last4: d.last4, ...set }).then(() => true))) { w.close(); say(t('said.saved')) }
    }
    const w = openWindow({ id: 'window-wallet', width: 440, leave: () => JSON.stringify(d) === first || leaveAsk(), draw: () => ({
      title: t(c ? 'wallet.edit_title' : 'wallet.add'),
      body: h('div', { class: 'fields' }, field(t('wallet.last4'), h('input', { type: 'text', inputmode: 'numeric', id: 'w-last4', class: 'num', maxlength: 4, readOnly: !!c, value: d.last4, 'data-first': c ? null : true, 'aria-invalid': wrong ? 'true' : null, oninput: (e) => { d.last4 = e.target.value.normalize('NFKC').trim() } }), { need: true, wrong }),
        field(t('wallet.name'), h('input', { type: 'text', id: 'w-name', maxlength: 40, value: d.name, 'data-first': c ? true : null, oninput: (e) => { d.name = e.target.value } })),
        field(t('col.card_kind'), select(d.kind, ['personal_corp', 'corp', 'personal_card', 'other_card'].map((k) => [k, t(`method.${k}`)]), (v) => { d.kind = v }, { id: 'w-kind' })),
        field(t('col.person'), select(d.person, [['', t('act.none')], ...S.people.filter((p) => p.inside && !p.hidden).map((p) => [String(p.id), p.name])], (v) => { d.person = v }, { id: 'w-person' }))),
      foot: [h('span', { class: 'gap' }), btn(t('act.cancel'), () => w.ask(), 'bare'), btn(t('act.save'), save, 'fill', { id: 'wallet-save' })],
    }) })
  }

  // ---------- the tab ----------
  const head = (title, hint, ...acts) => h('header', { class: 'p-head' }, h('div', {}, h('h2', {}, title), hint && h('p', { class: 'hint' }, hint)), acts.length > 0 && h('div', { class: 'p-acts' }, acts))
  const DRAW = { categories, common, block, auto, form, people }
  const openPolicy = (part) => { U.policy = PARTS.includes(part) ? part : 'categories'; note = {}; open('policy') }
  SCREENS.policy = {
    draw(root) {
      const now = U.policy ?? 'categories'
      const limited = S.categories.find((c) => c.limit_kind !== 'none')
      root.append(h('div', { class: 'policy' },
        h('nav', { class: 'p-nav', 'aria-label': t('tab.policy') }, h('div', { class: 'p-tabs' }, PARTS.map((k) => h('button', { type: 'button', id: `policy-${k}`, 'aria-current': now === k ? 'page' : null, onclick: () => { forget(...Object.keys(typed)); openPolicy(k) } }, t(`policy.${k}`)))),
          h('div', { class: 'p-more' }, btn([svg('spark', 15), h('span', {}, t('policy.read'))], readPolicy, 'ai', { id: 'policy-read' }), btn(t('policy.usage'), () => openUsage(me()?.id, limited?.id ?? null, S.today), '', { id: 'policy-usage' }))),
        h('div', { class: 'p-page', 'data-scroll': `policy-${now}` }, h('div', { class: 'p-in' }, DRAW[now]()))))
      const chosen = byId(`policy-${now}`), strip = chosen.parentElement
      strip.scrollLeft = chosen.offsetLeft - strip.offsetLeft - 20
    },
    leave() { forget(...Object.keys(typed)); note = {} },
  }
  return { openCategory, openPolicy }
})()
