// Low stock: what is running out, how much of each item to keep, and when to be told.
/** Fills `box` with `draw(row)` for the first rows, and more as its end comes into sight. */
function stockGrow(box, rows, draw, { step = 80, tail = () => h('div') } = {}) {
  let n = 0
  const end = tail()
  end.classList.add('st-end')
  const more = () => {
    const next = rows.slice(n, n + step).map(draw)
    n += next.length
    end.before(...next.flat())
    if (n >= rows.length) { eye.disconnect(); end.remove() }
  }
  const eye = new IntersectionObserver((seen) => { if (seen.some((s) => s.isIntersecting)) { more(); if (end.isConnected) { eye.unobserve(end); eye.observe(end) } } }, { rootMargin: '400px' })
  box.replaceChildren(end)
  more()
  if (end.parentNode) eye.observe(end)
  return { all() { while (n < rows.length) more() } }
}

(() => {
  const RULES = { low: 'low.rule_low', soon: 'low.rule_soon', over: 'low.rule_over' }
  let query = ''
  let openWindow = null

  // ---------- the page ----------
  const gapOf = (i) => minus(i.stock, i.safety)
  function groupOf(status) {
    const list = S.items.filter((i) => i.status === status && matches(i, query))
    return list.sort((a, b) => (status === 'over' ? gapOf(b) - gapOf(a) : gapOf(a) - gapOf(b)) || byName(a, b))
  }
  const fact = (value, label, cls = '') => h('span', {}, h('b', { class: cls }, value), h('span', { class: 'sub' }, label))
  function lowRow(item, status) {
    return h('div', { class: 'r low-r', 'data-low': item.id, 'data-id': item.id, onclick: () => go('item', { id: item.id }) },
      h('button', { class: 'low-open', type: 'button' }, thing(item, 40)),
      h('span', { class: 'hover' }, btn(t('kind.in'), (e) => { e.stopPropagation(); go('sheet', { kind: 'in', items: [item.id] }) }, { icon: 'in', cls: 'small', 'aria-label': `${item.name} ${t('kind.in')}` })),
      h('span', { class: 'trio' }, fact(amount(item.safety), t('field.safety'), 'c-adjust'), fact(amount(item.stock).replace('-', '−'), t('field.stock')),
        fact(signed(gapOf(item)), t(status === 'low' ? 'low.short' : 'low.spare'), `c-${status}`)))
  }
  function rulePop(anchor, status) {
    if (popped?.anchor === anchor) return closePop()
    pop(anchor, h('div', { class: 'menu low-rule', role: 'note' }, t(RULES[status])))
  }
  function group(status) {
    const list = groupOf(status)
    if (!list.length) return null
    const rows = h('div')
    stockGrow(rows, list, (i) => lowRow(i, status))
    return h('section', { class: 'grp' }, h('header', {}, h('span', { class: `dot ${status}` }), t('low.group', { name: t(`status.${status}`), n: list.length }),
      icoBtn('info', t('low.rule'), (e) => rulePop(e.currentTarget, status), { size: 16, id: `rule-${status}` })), rows)
  }
  function drawGroups(box) {
    const held = box.contains(document.activeElement) ? document.activeElement.closest('[data-low]')?.dataset.low : null
    const { low, soon, over } = S.counts
    if (!low && !soon && !over) return refill(box, emptyView(t('low.fine_title'), t('low.fine_body')))
    const groups = ['low', 'soon', 'over'].map(group).filter(Boolean)
    refill(box, !low && h('p', { class: 'note low-none' }, svg('check', 17), t('low.no_low')),
      groups.length ? groups : emptyView(null, t('find.none_for', { text: query.trim() }), [btn(t('find.clear'), () => { query = ''; const i = byId('find'); i.value = ''; i.dispatchEvent(new Event('input')); drawGroups(box) })], { art: false }))
    if (held) box.querySelector(`[data-low="${held}"] .low-open`)?.focus({ preventScroll: true })
  }
  const importSafety = () => openImport({ target: 'safety' })
  function lowTools(root) {
    const list = h('div', { class: 'low-list' })
    const all = { low: 'low', soon: 'soon', over: 'over' }
    const save = () => keepFile(() => call('export', { what: 'low', ...(query.trim() && { ids: Object.keys(all).flatMap((s) => groupOf(s).map((i) => i.id)) }) }))
    refill(root, heading(t('low.title')), h('div', { class: 'tools' }, finder({ value: query, oninput: (v) => { query = v; drawGroups(list) } }), h('span', { class: 'gap' }),
      h('span', { class: 'split' }, btn(t('low.set'), openSafety, { icon: 'level', cls: 'main', id: 'set-safety' }),
        btn('', (e) => menu(e.currentTarget, [{ text: t('import.title_safety'), icon: 'upload', run: importSafety }], { right: true }), { icon: 'down', cls: 'main', id: 'safety-more', 'aria-label': t('act.more') })),
      btn(t('low.alarm'), openAlarm, { icon: 'bell', id: 'set-alarm' }),
      btn('', (e) => menu(e.currentTarget, [{ text: t('act.excel'), icon: 'download', run: save }], { right: true }), { icon: 'more', cls: 'square', id: 'low-more', 'aria-label': t('act.more') })), list)
    drawGroups(list)
  }
  PAGES.low = {
    draw(root) {
      if (S.counts.safety) return lowTools(root)
      query = ''
      refill(root, heading(t('low.title')), emptyView(t('low.unset_title'), t('low.unset_body'), S.items.length ? [btn(t('low.set'), openSafety, { icon: 'level', cls: 'main', id: 'set-safety' }), btn(t('import.title_safety'), importSafety, { icon: 'upload' }), btn(t('low.alarm'), openAlarm, { icon: 'bell', id: 'set-alarm' })]
        : [btn(t('item.add'), () => go('item-form'), { icon: 'plus', cls: 'main' })]))
    },
    refresh(root) {
      openWindow?.sync()
      const list = root.querySelector('.low-list')
      if (list && S.counts.safety) drawGroups(list)
      else this.draw(root)
    },
  }

  // ---------- safety stock of every item ----------
  function openSafety() {
    // `seen`: the value when it was opened. `typed`: what a person wrote. `filled`: a suggestion put in an empty cell.
    const seen = new Map(S.items.map((i) => [i.id, i.safety])), typed = new Map(), filled = new Map(), tips = new Map(), wrong = new Map()
    let find = '', stocked = false, only = null, sort = 'name_up', shown = new Map(), note = null, asking = 0, saving = false, grown = null, ids = ''

    const textIn = (id) => typed.get(id) ?? plain(filled.get(id) ?? seen.get(id))
    const read = (id) => { const s = textIn(id).trim(); return s === '' ? { n: null } : { n: parseNum(s), bad: parseNum(s) == null } }
    const changed = () => S.items.filter((i) => (typed.has(i.id) || filled.has(i.id)) && (read(i.id).bad || read(i.id).n !== seen.get(i.id)))

    const list = h('div', { class: 'saf-list' }), bar = h('div', { class: 'saf-note', role: 'status' })
    const suggest = btn(t('safety.suggest'), ask, { icon: 'spark', cls: 'ai', id: 'suggest' })
    const save = btn(t('act.save'), () => store(false), { cls: 'main', id: 'safety-save' })
    const head = h('div', { class: 'saf hd' })
    const search = finder({ id: 'safety-find', oninput: (v) => { find = v; only = null; drawList() } })

    function whyText(tip) {
      if (tip.why === 'none' || tip.why === 'once') return t(`safety.why_${tip.why}`)
      return tip.why === 'model' && tip.text ? tip.text : t('safety.why_rules', { days: tip.days, out: amount(tip.out) })
    }
    function paint(id) {
      const row = shown.get(id), item = itemOf(id)
      if (!row || !item) return
      const { input, box, side, below } = row, { n, bad } = read(id), tip = tips.get(id), err = wrong.get(id) ?? (bad ? numFault(textIn(id), 'bad.safety') : null)
      if (input.value !== textIn(id)) input.value = textIn(id)
      input.classList.toggle('suggest', filled.has(id) && !typed.has(id))
      input.setAttribute('aria-invalid', String(!!err))
      box.classList.toggle('set', textIn(id).trim() !== '')
      refill(row.stock, stockOf(item.stock, 'num'))
      refill(side, tip?.n != null && tip.n !== n && btn(t('safety.use', { n: amount(tip.n) }), () => { typed.set(id, plain(tip.n)); wrong.delete(id); paint(id); input.focus() }, { cls: 'small ai' }))
      refill(below, err ? h('span', { class: 'err' }, t(err)) : tip && h('span', { class: 'sub' }, whyText(tip)))
      below.hidden = !err && !tip
    }
    function step(from, by) {
      grown?.all()
      const all = [...list.querySelectorAll('input')]
      const to = all[all.indexOf(from) + by]
      if (to) { to.focus(); to.select(); to.scrollIntoView({ block: 'nearest' }) }
    }
    function drawRow(item) {
      const id = item.id
      const input = h('input', { class: 'num', inputmode: 'decimal', autocomplete: 'off', 'data-safety': id, 'aria-label': `${item.name} ${t('field.safety')}`,
        oninput: () => { typed.set(id, input.value); wrong.delete(id); paint(id) },
        onkeydown: (e) => { if (e.isComposing) return; const by = { Enter: 1, ArrowDown: 1, ArrowUp: -1 }[e.key]; if (by) { e.preventDefault(); step(input, by) } } })
      const row = { input, stock: h('span', { class: 'now' }), side: h('span', { class: 'side' }), below: h('p', { class: 'why' }) }
      row.box = h('div', { class: 'saf', 'data-id': id }, h('span', { class: 'it' }, thing(item, 36)), row.stock, row.side, input, row.below)
      shown.set(id, row)
      paint(id)
      return row.box
    }
    function drawHead() {
      const by = (key, up, down) => { const on = sort === up || sort === down; return h('button', { type: 'button', onclick: () => { sort = sort === up ? down : up; drawHead(); drawList() } }, t(key), on && svg(sort === up ? 'up' : 'down', 13)) }
      refill(head, by('field.item', 'name_up', 'name_down'), h('span', { class: 'now' }, by('field.stock', 'qty_up', 'qty_down')), h('span', { class: 'last' }, t('field.safety')))
    }
    function drawList() {
      const at = document.activeElement?.closest?.('.saf-list') ? document.activeElement : null, held = at?.dataset.safety, caret = held && [at.selectionStart, at.selectionEnd]
      const rows = S.items.filter((i) => (only ? only.has(i.id) : matches(i, find) && (!stocked || i.stock > 0)))
        .sort((a, b) => (sort === 'name_up' ? byName(a, b) : sort === 'name_down' ? byName(b, a) : sort === 'qty_up' ? a.stock - b.stock || byName(a, b) : b.stock - a.stock || byName(a, b)))
      shown = new Map()
      ids = S.items.map((i) => i.id).join()
      grown = null
      if (!rows.length) return refill(list, emptyView(null, find.trim() ? t('find.none_for', { text: find.trim() }) : t(S.items.length ? 'find.none' : 'pick.no_items'), [], { art: false }))
      grown = stockGrow(list, rows, drawRow)
      if (held) { if (!shown.has(+held)) grown.all(); const i = shown.get(+held)?.input; i?.focus({ preventScroll: true }); i?.setSelectionRange(...caret) }
    }
    function drawBar() {
      suggest.disabled = !!asking
      refill(bar, asking ? h('p', { class: 'note' }, h('span', { class: 'c-pri' }, spin()), h('span', { class: 'gap' }, t('safety.asking')), link(t('act.stop'), () => { asking = 0; note = 'safety.about'; drawBar() }))
        : note && h('p', { class: `note${note === 'safety.by_rules' ? ' soon' : ''}` }, svg(note === 'safety.by_rules' ? 'risk' : 'info', 17), t(note)))
    }
    function take(rows) {
      for (const tip of rows) {
        if (!itemOf(tip.id)) continue
        tips.set(tip.id, tip)
        if (typed.has(tip.id) || seen.get(tip.id) != null) continue
        if (tip.n == null) filled.delete(tip.id)
        else filled.set(tip.id, tip.n)
      }
      for (const id of shown.keys()) paint(id)
    }
    let turn = 0
    async function ask() {
      if (asking) return
      const mine = asking = ++turn
      note = null
      drawBar()
      try {
        take((await call('safety.suggest', { ai: false })).rows)
        if (asking !== mine) return
        const got = await call('safety.suggest', { ai: true }).catch((e) => { console.error(e); return null })
        if (asking !== mine) return
        if (got?.by === 'model') take(got.rows)
        note = got?.by === 'model' ? 'safety.about' : 'safety.by_rules'
      } catch (e) { if (asking === mine) sayError(e) }
      if (asking === mine) { asking = 0; drawBar() }
    }
    function showWrong(id) {
      if (!shown.has(id)) { find = ''; stocked = false; only = null; search.querySelector('input').value = ''; box.querySelector('[type=checkbox]').checked = false; drawList(); grown?.all() }
      paint(id)
      shown.get(id)?.input.focus()
    }
    async function store(force) {
      if (saving) return
      const rows = changed()
      const bad = rows.find((i) => read(i.id).bad)
      if (bad) return showWrong(bad.id)
      if (!rows.length) return d.close()
      saving = save.disabled = true
      let again = false
      try {
        const out = await call('safety.save', { rows: rows.map((i) => ({ id: i.id, safety: read(i.id).n, seen: seen.get(i.id) })), ...(force && { force }) })
        if (out.errors && Object.keys(out.errors).length) {
          for (const [id, key] of Object.entries(out.errors)) wrong.set(+id, key)
          for (const id of shown.keys()) paint(id)
          showWrong(+Object.keys(out.errors)[0])
        } else if (out.changed?.length) {
          only = new Set(out.changed.map((c) => c.id))
          drawList()
          const names = out.changed.slice(0, 5).map((c) => `${c.name} ${c.now == null ? t('item.empty_value') : amount(c.now)}`).join(', ') + (out.changed.length > 5 ? ` ${t('history.and_more', { n: out.changed.length - 5 })}` : '')
          again = await choose({ title: t('conflict.title'), body: t('safety.changed', { names }), answers: [{ text: t('act.back'), value: false }, { text: t('conflict.mine'), value: true, cls: 'main' }] })
          if (again) for (const i of rows) if (!typed.has(i.id)) typed.set(i.id, textIn(i.id))
          else for (const c of out.changed) { if (!typed.has(c.id)) typed.set(c.id, textIn(c.id)); seen.set(c.id, c.now); paint(c.id) }
        } else {
          d.close()
          await load()
          say(t('safety.saved', { n: out.n }))
        }
      } catch (e) { sayError(e) } finally { saving = save.disabled = false }
      if (again) await store(true)
    }
    const box = h('div', { class: 'saf-box' }, h('div', { class: 'tools' }, search, checkbox(t('find.in_stock'), false, (on) => { stocked = on; only = null; drawList() }), h('span', { class: 'gap' }), suggest), bar, h('div', { class: 'saf-scroll', id: 'safety-scroll' }, head, list))
    drawHead()
    drawList()
    const d = dialog({ title: t('safety.title'), cls: 'max saf-dlg', body: box, foot: [btn(t('act.cancel'), () => d.leave()), save], focus: '#safety-find',
      keep: () => !changed().length || confirmAsk(t('safety.leave'), t('item.leave_body'), t('act.close'), true),
      onclose: () => { asking = 0; openWindow = null } })
    openWindow = { sync() {
      for (const i of S.items) if (!typed.has(i.id)) { seen.set(i.id, i.safety); if (i.safety != null) filled.delete(i.id) } else if (!seen.has(i.id)) seen.set(i.id, i.safety)
      if (ids !== S.items.map((i) => i.id).join()) drawList()
      else for (const id of shown.keys()) paint(id)
    } }
  }

  // ---------- when to be told ----------
  const OFFERED = ['09:00', '13:00', '17:00', '11:00', '15:00', '19:00']
  const MOST = 5
  function openAlarm() {
    let seen, on, times
    const start = () => { seen = S.alarm; on = seen.on; times = [...seen.times] }
    start()
    let busy = false
    const box = h('div', { class: 'alarm' }), err = h('p', { class: 'err', role: 'alert' })
    const save = btn(t('act.save'), store, { cls: 'main', id: 'alarm-save' })
    const toggle = h('button', { class: 'switch', type: 'button', role: 'switch', 'aria-label': t('alarm.on'), onclick: () => { on = !on; draw() } })
    const test = btn(t('alarm.test'), async () => {
      test.disabled = true
      try { say(t((await call('alarm.test')).sent ? 'alarm.sent' : 'alarm.nothing')) } catch (e) { sayError(e) } finally { test.disabled = false }
    }, { icon: 'bell', id: 'alarm-test' })
    function draw(focus) {
      refill(err)
      toggle.setAttribute('aria-checked', String(on))
      refill(box, h('div', { class: 'alarm-on' }, h('span', { class: 'gap' }, t('alarm.on')), toggle),
        h('div', { class: 'alarm-times', hidden: !on }, h('p', { class: 'sub' }, t('alarm.times')),
          times.map((v, n) => h('div', { class: 'alarm-time', 'data-id': n }, h('input', { type: 'time', value: v, 'aria-label': `${t('alarm.times')} ${n + 1}`, oninput: (e) => { times[n] = e.target.value; refill(err) }, onkeydown: (e) => { if (e.key === 'Enter' && !e.isComposing) store() } }),
            icoBtn('x', t('alarm.remove', { time: v }), () => { times.splice(n, 1); draw(Math.max(0, n - 1)) }, { size: 15 }))),
          times.length < MOST ? btn(t('alarm.add'), () => { times.push(OFFERED.find((v) => !times.includes(v))); draw(times.length - 1) }, { icon: 'plus', cls: 'small', id: 'alarm-add' }) : h('p', { class: 'sub' }, t('bad.times_many'))),
        err, h('p', { class: 'note' }, svg('info', 17), t('alarm.note')), h('div', {}, test))
      if (focus != null) (box.querySelectorAll('input')[focus] ?? box.querySelector('#alarm-add'))?.focus()
    }
    async function store() {
      if (busy) return
      busy = save.disabled = true
      try {
        const mine = { on, times: times.filter(Boolean), seen }
        if ((await call('alarm.save', mine)).conflict) {
          const answer = await askConflict()
          if (answer === 'theirs') { await load(); start(); draw() }
          if (answer !== 'mine') return
          await call('alarm.save', { ...mine, force: true })
        }
        d.close()
        await load()
        say(t('alarm.saved'))
      } catch (e) { refill(err, errorText(e)) } finally { busy = save.disabled = false }
    }
    draw()
    const d = dialog({ title: t('alarm.title'), body: box, foot: [btn(t('act.cancel'), () => d.leave()), save],
      keep: () => JSON.stringify([on, times]) === JSON.stringify([seen.on, seen.times]) || confirmAsk(t('safety.leave'), t('item.leave_body'), t('act.close'), true) })
  }
})()
